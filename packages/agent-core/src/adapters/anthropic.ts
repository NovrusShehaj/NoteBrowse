/**
 * Anthropic Messages API adapter.
 *
 * Wire format: `POST {baseUrl}/v1/messages` with `stream: true`, authenticated
 * with `x-api-key` and versioned with `anthropic-version: 2023-06-01`. The
 * response is `text/event-stream` carrying named events — `message_start`,
 * `content_block_start`, `content_block_delta`, `content_block_stop`,
 * `message_delta`, `message_stop`, plus `ping` and `error`.
 *
 * This is raw HTTP rather than `@anthropic-ai/sdk` on purpose. The SDK needs a
 * key and a direct socket, and the webview has neither: the credential stays in
 * the OS keychain and the request leaves through the Rust gateway, which is
 * also what keeps the application CSP's `connect-src` closed. The adapter emits
 * a `{{secret:anthropic}}` placeholder and never learns what replaces it.
 */
import type { AgentErrorKind, StopReason, StreamEvent, TokenUsage } from '../events.js';
import type { ContentBlock, ModelMessage } from '../messages.js';
import { UNTRUSTED_CONTENT_NOTICE, renderDocument } from '../messages.js';
import type {
  GatewayRequest,
  ProviderAdapter,
  ProviderCapabilities,
  ProviderRequestInput,
  StreamDecoder,
} from '../provider.js';
import { SseBuffer, secretPlaceholder } from '../provider.js';

/** The version header the Messages API requires. */
const API_VERSION = '2023-06-01';

const CAPABILITIES: ProviderCapabilities = {
  supportsTools: true,
  supportsStreaming: true,
  supportsSystemPrompt: true,
  reportsUsage: true,
};

export const anthropicAdapter: ProviderAdapter = {
  kind: 'anthropic',
  capabilities: CAPABILITIES,
  buildRequest,
  createDecoder: () => new AnthropicDecoder(),
};

function buildRequest(input: ProviderRequestInput): GatewayRequest {
  const { provider, messages, tools, system, maxOutputTokens, temperature } = input;

  const body: Record<string, unknown> = {
    model: provider.model,
    max_tokens: maxOutputTokens,
    stream: true,
    system: systemPrompt(system, messages),
    messages: messages.map(toWireMessage),
  };
  if (tools.length > 0) {
    body['tools'] = tools.map((t) => ({
      name: t.name,
      description: t.description,
      input_schema: t.inputSchema,
    }));
  }
  if (temperature !== undefined) body['temperature'] = temperature;

  return {
    providerId: provider.id,
    url: `${provider.baseUrl.replace(/\/+$/, '')}/v1/messages`,
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      accept: 'text/event-stream',
      'anthropic-version': API_VERSION,
      // Resolved in Rust, from the keychain, when the request is sent.
      'x-api-key': secretPlaceholder(provider.id),
    },
    body: JSON.stringify(body),
  };
}

/**
 * The system prompt, with the untrusted-content notice appended when the
 * conversation actually carries vault text.
 *
 * Note content never reaches this function: documents live in user messages,
 * and all that crosses over is the fact that at least one exists.
 */
function systemPrompt(system: string, messages: ModelMessage[]): string {
  const hasDocuments = messages.some((m) => m.content.some((b) => b.type === 'document'));
  return hasDocuments ? `${system}\n\n${UNTRUSTED_CONTENT_NOTICE}` : system;
}

function toWireMessage(message: ModelMessage): Record<string, unknown> {
  return { role: message.role, content: message.content.map(toWireBlock) };
}

function toWireBlock(block: ContentBlock): Record<string, unknown> {
  switch (block.type) {
    case 'text':
      return { type: 'text', text: block.text };
    // A document becomes a *text* block carrying `<document>` markup. It is
    // deliberately not an Anthropic `document` block: those are for files the
    // API parses, and vault content is quoted material, not an attachment.
    case 'document':
      return { type: 'text', text: renderDocument(block) };
    case 'tool_use':
      return { type: 'tool_use', id: block.id, name: block.name, input: block.args };
    case 'tool_result':
      return {
        type: 'tool_result',
        tool_use_id: block.id,
        content: block.content,
        is_error: block.isError,
      };
  }
}

/** Content blocks are addressed by index, so the decoder tracks them by index. */
interface PendingCall {
  id: string;
  name: string;
  json: string;
}

class AnthropicDecoder implements StreamDecoder {
  #sse = new SseBuffer();
  #calls = new Map<number, PendingCall>();
  #usage: TokenUsage = {};
  #stopReason: StopReason = 'unknown';
  #finished = false;

  push(chunk: string): StreamEvent[] {
    const events: StreamEvent[] = [];
    for (const frame of this.#sse.push(chunk)) {
      this.#frame(frame.event, frame.data, events);
    }
    return events;
  }

  end(): StreamEvent[] {
    const events: StreamEvent[] = [];
    for (const frame of this.#sse.end()) {
      this.#frame(frame.event, frame.data, events);
    }
    // A stream that ended without `message_stop` was cut short. Say so rather
    // than reporting a clean finish the model never gave us.
    if (!this.#finished) {
      this.#finished = true;
      events.push({
        type: 'error',
        error: { kind: 'network', message: 'The provider closed the stream early.' },
      });
    }
    return events;
  }

  #frame(name: string, data: string, out: StreamEvent[]): void {
    if (this.#finished) return;
    let parsed: Record<string, unknown>;
    try {
      parsed = JSON.parse(data) as Record<string, unknown>;
    } catch {
      // `ping` frames and keep-alives are not JSON; anything else that fails
      // to parse is not worth killing the stream over.
      return;
    }
    // The `type` inside the payload is authoritative; the SSE event name
    // mirrors it, and a provider that omits one still sends the other.
    const type = typeof parsed['type'] === 'string' ? (parsed['type'] as string) : name;

    switch (type) {
      case 'message_start': {
        const message = asRecord(parsed['message']);
        this.#mergeUsage(asRecord(message?.['usage']));
        if (hasUsage(this.#usage)) out.push({ type: 'usage', usage: { ...this.#usage } });
        return;
      }
      case 'content_block_start': {
        const index = asNumber(parsed['index']) ?? 0;
        const block = asRecord(parsed['content_block']);
        if (block?.['type'] === 'tool_use') {
          const id = asString(block['id']) ?? `call_${index}`;
          const toolName = asString(block['name']) ?? '';
          this.#calls.set(index, { id, name: toolName, json: '' });
          out.push({ type: 'tool_call_start', id, name: toolName });
        }
        return;
      }
      case 'content_block_delta': {
        const index = asNumber(parsed['index']) ?? 0;
        const delta = asRecord(parsed['delta']);
        if (!delta) return;
        if (delta['type'] === 'text_delta') {
          const text = asString(delta['text']);
          if (text) out.push({ type: 'text_delta', text });
        } else if (delta['type'] === 'input_json_delta') {
          const fragment = asString(delta['partial_json']) ?? '';
          const call = this.#calls.get(index);
          if (call) {
            call.json += fragment;
            out.push({ type: 'tool_call_delta', id: call.id, argsDelta: fragment });
          }
        }
        // `thinking_delta` is intentionally dropped: NoteBrowse does not show
        // reasoning, and the normalized union has no event for it.
        return;
      }
      case 'content_block_stop': {
        const index = asNumber(parsed['index']) ?? 0;
        const call = this.#calls.get(index);
        if (!call) return;
        this.#calls.delete(index);
        out.push({
          type: 'tool_call_end',
          id: call.id,
          name: call.name,
          // An empty argument stream means `{}`, which is what a no-argument
          // tool call looks like on the wire.
          args: parseArgs(call.json),
        });
        return;
      }
      case 'message_delta': {
        const delta = asRecord(parsed['delta']);
        const reason = asString(delta?.['stop_reason']);
        if (reason) this.#stopReason = mapStopReason(reason);
        this.#mergeUsage(asRecord(parsed['usage']));
        if (hasUsage(this.#usage)) out.push({ type: 'usage', usage: { ...this.#usage } });
        return;
      }
      case 'message_stop': {
        this.#finished = true;
        out.push({ type: 'done', stopReason: this.#stopReason });
        return;
      }
      case 'error': {
        this.#finished = true;
        const error = asRecord(parsed['error']);
        out.push({
          type: 'error',
          error: {
            kind: mapErrorKind(asString(error?.['type'])),
            message: asString(error?.['message']) ?? 'The provider reported an error.',
          },
        });
        return;
      }
      default:
        return;
    }
  }

  #mergeUsage(usage: Record<string, unknown> | null): void {
    if (!usage) return;
    const input = asNumber(usage['input_tokens']);
    const output = asNumber(usage['output_tokens']);
    const cacheRead = asNumber(usage['cache_read_input_tokens']);
    const cacheWrite = asNumber(usage['cache_creation_input_tokens']);
    if (input !== undefined) this.#usage.inputTokens = input;
    if (output !== undefined) this.#usage.outputTokens = output;
    if (cacheRead !== undefined) this.#usage.cacheReadTokens = cacheRead;
    if (cacheWrite !== undefined) this.#usage.cacheWriteTokens = cacheWrite;
  }
}

function mapStopReason(reason: string): StopReason {
  switch (reason) {
    case 'end_turn':
    case 'stop_sequence':
      return 'end_turn';
    case 'tool_use':
      return 'tool_use';
    case 'max_tokens':
      return 'max_tokens';
    case 'refusal':
      return 'refusal';
    default:
      return 'unknown';
  }
}

function mapErrorKind(type: string | undefined): AgentErrorKind {
  switch (type) {
    case 'authentication_error':
    case 'permission_error':
      return 'auth';
    case 'rate_limit_error':
      return 'rate_limit';
    case 'overloaded_error':
    case 'api_error':
      return 'overloaded';
    case 'invalid_request_error':
    case 'request_too_large':
      return 'invalid_request';
    default:
      return 'unknown';
  }
}

function parseArgs(json: string): unknown {
  const trimmed = json.trim();
  if (trimmed === '') return {};
  try {
    return JSON.parse(trimmed);
  } catch {
    // Reported as-is rather than dropped: the tool's own `parse` will refuse
    // it, which produces a tool error the model can see and correct.
    return { __unparsed: trimmed };
  }
}

function hasUsage(usage: TokenUsage): boolean {
  return Object.values(usage).some((v) => v !== undefined);
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

function asString(value: unknown): string | undefined {
  return typeof value === 'string' ? value : undefined;
}

function asNumber(value: unknown): number | undefined {
  return typeof value === 'number' && Number.isFinite(value) ? value : undefined;
}
