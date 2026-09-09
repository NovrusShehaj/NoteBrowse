/**
 * OpenAI-compatible Chat Completions adapter.
 *
 * Wire format: `POST` to the chat-completions path derived from `baseUrl`
 * with `stream: true`, authenticated with `Authorization: Bearer …`. The
 * response is `text/event-stream` carrying unnamed frames whose data is a
 * chunk object, terminated by the literal frame `data: [DONE]`.
 *
 * "Compatible" covers a lot of ground — OpenAI itself, Gemini's OpenAI
 * compatibility surface, OpenRouter, Ollama, LM Studio, vLLM, and most
 * self-hosted servers — which is exactly why this adapter is defensive about
 * the shape it gets back. Several of those servers omit `id` on the first
 * tool-call delta, send `finish_reason` on a chunk with no choices, or never
 * send usage at all. Each of those is handled rather than assumed away.
 *
 * The base URL is whatever the user configured, and the Rust gateway pins the
 * request to that host. As with the Anthropic adapter, the credential is a
 * `{{secret:<providerId>}}` placeholder that only Rust can resolve.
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

const CAPABILITIES: ProviderCapabilities = {
  supportsTools: true,
  supportsStreaming: true,
  supportsSystemPrompt: true,
  // Only when the server honours `stream_options.include_usage`. The decoder
  // reports usage when it arrives and stays silent when it does not, so the
  // cost display shows "unknown" rather than zero.
  reportsUsage: true,
};

export const openAiAdapter: ProviderAdapter = {
  kind: 'openai_compatible',
  capabilities: CAPABILITIES,
  buildRequest,
  createDecoder: () => new OpenAiDecoder(),
};

function buildRequest(input: ProviderRequestInput): GatewayRequest {
  const { provider, messages, tools, system, maxOutputTokens, temperature } = input;

  const body: Record<string, unknown> = {
    model: provider.model,
    stream: true,
    stream_options: { include_usage: true },
    max_tokens: maxOutputTokens,
    messages: [{ role: 'system', content: systemPrompt(system, messages) }, ...toWire(messages)],
  };
  if (tools.length > 0) {
    body['tools'] = tools.map((t) => ({
      type: 'function',
      function: { name: t.name, description: t.description, parameters: t.inputSchema },
    }));
  }
  if (temperature !== undefined) body['temperature'] = temperature;

  const headers: Record<string, string> = {
    'content-type': 'application/json',
    accept: 'text/event-stream',
    authorization: `Bearer ${secretPlaceholder(provider.id)}`,
  };
  // OpenRouter ranks apps that send these; they are optional and carry no secret.
  if (provider.id === 'openrouter') {
    headers['http-referer'] = 'https://github.com/NovrusShehaj/NoteBrowse';
    headers['x-title'] = 'NoteBrowse';
  }

  return {
    providerId: provider.id,
    url: chatCompletionsUrl(provider.baseUrl),
    method: 'POST',
    headers,
    body: JSON.stringify(body),
  };
}

/**
 * Chat Completions path for an OpenAI-compatible base URL.
 *
 * OpenAI itself is `https://api.openai.com` → `/v1/chat/completions`. Some
 * hosts already include `/v1` (OpenRouter) or an OpenAI-compat prefix
 * (Gemini's `…/v1beta/openai`); appending `/v1/chat/completions` again would
 * 404. A self-hosted prefix like `/api` still needs the `/v1` segment.
 */
function chatCompletionsUrl(baseUrl: string): string {
  const base = baseUrl.replace(/\/+$/, '');
  if (base.endsWith('/chat/completions')) return base;
  if (/(?:\/v1|\/openai)$/i.test(base)) return `${base}/chat/completions`;
  return `${base}/v1/chat/completions`;
}

function systemPrompt(system: string, messages: ModelMessage[]): string {
  const hasDocuments = messages.some((m) => m.content.some((b) => b.type === 'document'));
  return hasDocuments ? `${system}\n\n${UNTRUSTED_CONTENT_NOTICE}` : system;
}

/**
 * Flatten the neutral conversation into Chat Completions messages.
 *
 * The shapes do not line up one-to-one: a tool result is its own message with
 * role `tool`, and tool calls hang off the assistant message rather than
 * sitting in its content. One neutral message can therefore become several.
 */
function toWire(messages: ModelMessage[]): Record<string, unknown>[] {
  const out: Record<string, unknown>[] = [];
  for (const message of messages) {
    if (message.role === 'user') {
      // Tool results must precede the user text that follows them, and each is
      // its own message.
      const text: string[] = [];
      for (const block of message.content) {
        if (block.type === 'tool_result') {
          out.push({ role: 'tool', tool_call_id: block.id, content: block.content });
        } else {
          text.push(renderUserBlock(block));
        }
      }
      const joined = text.join('\n\n');
      if (joined !== '') out.push({ role: 'user', content: joined });
      continue;
    }

    const text: string[] = [];
    const toolCalls: Record<string, unknown>[] = [];
    for (const block of message.content) {
      if (block.type === 'tool_use') {
        toolCalls.push({
          id: block.id,
          type: 'function',
          function: { name: block.name, arguments: JSON.stringify(block.args ?? {}) },
        });
      } else if (block.type === 'text') {
        text.push(block.text);
      } else if (block.type === 'document') {
        text.push(renderDocument(block));
      }
    }
    const entry: Record<string, unknown> = { role: 'assistant', content: text.join('\n\n') };
    if (toolCalls.length > 0) entry['tool_calls'] = toolCalls;
    out.push(entry);
  }
  return out;
}

function renderUserBlock(block: ContentBlock): string {
  switch (block.type) {
    case 'text':
      return block.text;
    case 'document':
      return renderDocument(block);
    case 'tool_use':
      // A tool call never appears on a user turn; if one did, it is data.
      return JSON.stringify(block.args ?? {});
    case 'tool_result':
      return block.content;
  }
}

/** Tool calls arrive keyed by array index, and only the first delta has an id. */
interface PendingCall {
  id: string;
  name: string;
  json: string;
  started: boolean;
}

class OpenAiDecoder implements StreamDecoder {
  #sse = new SseBuffer();
  #calls = new Map<number, PendingCall>();
  #usage: TokenUsage = {};
  #stopReason: StopReason = 'unknown';
  #finished = false;
  #sawDone = false;

  push(chunk: string): StreamEvent[] {
    const events: StreamEvent[] = [];
    for (const frame of this.#sse.push(chunk)) {
      this.#frame(frame.data, events);
    }
    return events;
  }

  end(): StreamEvent[] {
    const events: StreamEvent[] = [];
    for (const frame of this.#sse.end()) {
      this.#frame(frame.data, events);
    }
    if (this.#finished) return events;
    this.#finished = true;
    if (this.#sawDone) {
      // Some servers close after `[DONE]` without a finish_reason; flush any
      // tool call that was still open so the turn is not lost.
      this.#flushCalls(events);
      events.push({ type: 'done', stopReason: this.#stopReason });
    } else {
      events.push({
        type: 'error',
        error: { kind: 'network', message: 'The provider closed the stream early.' },
      });
    }
    return events;
  }

  #frame(data: string, out: StreamEvent[]): void {
    if (this.#finished) return;
    if (data.trim() === '[DONE]') {
      this.#sawDone = true;
      this.#finished = true;
      this.#flushCalls(out);
      out.push({ type: 'done', stopReason: this.#stopReason });
      return;
    }

    let parsed: Record<string, unknown>;
    try {
      parsed = JSON.parse(data) as Record<string, unknown>;
    } catch {
      return;
    }

    // An error can arrive as a normal chunk with an `error` member rather than
    // as an HTTP status, particularly from proxies.
    const error = asRecord(parsed['error']);
    if (error) {
      this.#finished = true;
      out.push({
        type: 'error',
        error: {
          kind: mapErrorKind(asString(error['type']) ?? asString(error['code'])),
          message: asString(error['message']) ?? 'The provider reported an error.',
        },
      });
      return;
    }

    this.#mergeUsage(asRecord(parsed['usage']));

    const choices = Array.isArray(parsed['choices']) ? parsed['choices'] : [];
    // A usage-only chunk has no choices; that is normal with `include_usage`.
    if (choices.length === 0) {
      if (hasUsage(this.#usage)) out.push({ type: 'usage', usage: { ...this.#usage } });
      return;
    }

    for (const raw of choices) {
      const choice = asRecord(raw);
      if (!choice) continue;
      const delta = asRecord(choice['delta']);

      const content = asString(delta?.['content']);
      if (content) out.push({ type: 'text_delta', text: content });

      const calls = Array.isArray(delta?.['tool_calls']) ? delta['tool_calls'] : [];
      for (const rawCall of calls) {
        this.#toolCallDelta(asRecord(rawCall), out);
      }

      const finish = asString(choice['finish_reason']);
      if (finish) {
        this.#stopReason = mapStopReason(finish);
        // `finish_reason` is the only reliable signal that arguments are
        // complete; `[DONE]` may never arrive from some servers.
        this.#flushCalls(out);
      }
    }

    if (hasUsage(this.#usage)) out.push({ type: 'usage', usage: { ...this.#usage } });
  }

  #toolCallDelta(call: Record<string, unknown> | null, out: StreamEvent[]): void {
    if (!call) return;
    const index = asNumber(call['index']) ?? 0;
    const fn = asRecord(call['function']);
    let pending = this.#calls.get(index);
    if (!pending) {
      pending = { id: '', name: '', json: '', started: false };
      this.#calls.set(index, pending);
    }
    const id = asString(call['id']);
    if (id) pending.id = id;
    const name = asString(fn?.['name']);
    if (name) pending.name = name;

    // Announce the call once both an id and a name are known. Servers that
    // send them on separate deltas are common, and emitting `tool_call_start`
    // with an empty name would put a nameless card on screen.
    if (!pending.started && pending.name !== '') {
      if (pending.id === '') pending.id = `call_${index}`;
      pending.started = true;
      out.push({ type: 'tool_call_start', id: pending.id, name: pending.name });
    }

    const fragment = asString(fn?.['arguments']);
    if (fragment !== undefined && fragment !== '') {
      pending.json += fragment;
      if (pending.started) {
        out.push({ type: 'tool_call_delta', id: pending.id, argsDelta: fragment });
      }
    }
  }

  #flushCalls(out: StreamEvent[]): void {
    const indices = [...this.#calls.keys()].sort((a, b) => a - b);
    for (const index of indices) {
      const call = this.#calls.get(index);
      if (!call || !call.started) continue;
      this.#calls.delete(index);
      out.push({
        type: 'tool_call_end',
        id: call.id,
        name: call.name,
        args: parseArgs(call.json),
      });
    }
    this.#calls.clear();
  }

  #mergeUsage(usage: Record<string, unknown> | null): void {
    if (!usage) return;
    const input = asNumber(usage['prompt_tokens']);
    const output = asNumber(usage['completion_tokens']);
    if (input !== undefined) this.#usage.inputTokens = input;
    if (output !== undefined) this.#usage.outputTokens = output;
    const details = asRecord(usage['prompt_tokens_details']);
    const cached = asNumber(details?.['cached_tokens']);
    if (cached !== undefined) this.#usage.cacheReadTokens = cached;
  }
}

function mapStopReason(reason: string): StopReason {
  switch (reason) {
    case 'stop':
      return 'end_turn';
    case 'tool_calls':
    case 'function_call':
      return 'tool_use';
    case 'length':
      return 'max_tokens';
    case 'content_filter':
      return 'refusal';
    default:
      return 'unknown';
  }
}

function mapErrorKind(type: string | undefined): AgentErrorKind {
  switch (type) {
    case 'invalid_api_key':
    case 'authentication_error':
    case 'insufficient_quota':
      return 'auth';
    case 'rate_limit_exceeded':
    case 'rate_limit_error':
      return 'rate_limit';
    case 'server_error':
    case 'overloaded':
      return 'overloaded';
    case 'invalid_request_error':
    case 'context_length_exceeded':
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
