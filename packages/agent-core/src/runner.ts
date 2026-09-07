/**
 * The agent loop.
 *
 * One turn is: build a request, stream it through the host gateway, feed the
 * bytes to the adapter's decoder, and — if the model asked for tools — run the
 * ones it is allowed to run and go round again. The loop stops when the model
 * finishes, when the step budget is spent, when the user cancels, or when
 * something goes wrong.
 *
 * What the loop deliberately cannot do:
 *
 * - **Grant anything.** Every tool call goes through {@link PermissionClient},
 *   which asks Rust. A refusal is returned to the model as a tool result, so
 *   it can adapt, and the loop continues — a denied tool is a fact about the
 *   world, not an error to retry around.
 * - **Write anything.** `propose_*` tools accumulate a change set; applying it
 *   is a separate user action.
 * - **Be talked out of the above.** Model output reaches this file as
 *   `StreamEvent`s and nothing else. There is no event that changes the mode,
 *   the grants, the tool set, or the provider.
 */
import { adapterFor } from './adapters/index.js';
import {
  assertNever,
  type AgentError,
  type StopReason,
  type StreamEvent,
  type TokenUsage,
} from './events.js';
import type { AgentHost, GatewayChunk } from './host.js';
import type { ContentBlock, ModelMessage } from './messages.js';
import type { PermissionClient } from './permission.js';
import type { AgentTool, ToolRegistry } from './tools.js';
import type { PermissionMode, Provider } from '@notebrowse/shared-types';

/** How many provider round trips one user message may cause. */
export const DEFAULT_MAX_STEPS = 12;

/** What the runner reports as it goes. Everything the UI needs is here. */
export type RunnerEvent =
  | { type: 'turn_start'; step: number }
  | { type: 'text'; text: string }
  | { type: 'tool_start'; callId: string; toolName: string; title: string; args: unknown }
  | {
      type: 'tool_end';
      callId: string;
      toolName: string;
      status: 'ok' | 'error' | 'denied';
      result: string;
      display?: unknown;
    }
  | { type: 'usage'; usage: TokenUsage }
  | { type: 'proposal'; changeSetId: string }
  | { type: 'done'; stopReason: StopReason }
  | { type: 'error'; error: AgentError };

export interface RunOptions {
  vaultId: string;
  provider: Provider;
  mode: PermissionMode;
  system: string;
  /** The conversation so far, including the new user message. Mutated in place. */
  messages: ModelMessage[];
  tools: ToolRegistry<AgentHost>;
  permissions: PermissionClient;
  maxOutputTokens?: number;
  maxSteps?: number;
  temperature?: number;
  signal: AbortSignal;
  onEvent: (event: RunnerEvent) => void;
}

interface CollectedCall {
  id: string;
  name: string;
  args: unknown;
}

export class SessionRunner {
  readonly #host: AgentHost;

  constructor(host: AgentHost) {
    this.#host = host;
  }

  /**
   * Run until the model stops asking for tools.
   *
   * Returns the final stop reason. Never throws for an ordinary failure — a
   * provider error, a denied tool, a cancelled turn all arrive as events, so
   * the transcript records what happened instead of an empty bubble.
   */
  async run(options: RunOptions): Promise<StopReason> {
    const maxSteps = options.maxSteps ?? DEFAULT_MAX_STEPS;
    const usage: TokenUsage = {};

    for (let step = 1; step <= maxSteps; step += 1) {
      if (options.signal.aborted) {
        options.onEvent({ type: 'done', stopReason: 'cancelled' });
        return 'cancelled';
      }
      options.onEvent({ type: 'turn_start', step });

      const turn = await this.#oneTurn(options, usage);
      if (turn.kind === 'error') {
        options.onEvent({ type: 'error', error: turn.error });
        return 'unknown';
      }
      if (turn.kind === 'cancelled') {
        options.onEvent({ type: 'done', stopReason: 'cancelled' });
        return 'cancelled';
      }

      // Record what the model said, tool calls included, before running any of
      // them: the provider requires the assistant turn to precede its results.
      const assistantBlocks: ContentBlock[] = [];
      if (turn.text !== '') assistantBlocks.push({ type: 'text', text: turn.text });
      for (const call of turn.calls) {
        assistantBlocks.push({ type: 'tool_use', id: call.id, name: call.name, args: call.args });
      }
      if (assistantBlocks.length > 0) {
        options.messages.push({ role: 'assistant', content: assistantBlocks });
      }

      if (turn.calls.length === 0) {
        options.onEvent({ type: 'done', stopReason: turn.stopReason });
        return turn.stopReason;
      }

      const results: ContentBlock[] = [];
      for (const call of turn.calls) {
        results.push(await this.#runCall(call, options));
      }
      options.messages.push({ role: 'user', content: results });
    }

    // Out of steps. Reported rather than silently stopping, because a loop that
    // ran twelve tools and then said nothing looks like a bug to the user.
    options.onEvent({
      type: 'error',
      error: {
        kind: 'protocol',
        message: `The assistant used all ${maxSteps} steps for this message without finishing. Ask it to continue if you want more.`,
      },
    });
    return 'max_tokens';
  }

  /** One provider round trip. */
  async #oneTurn(
    options: RunOptions,
    usage: TokenUsage,
  ): Promise<
    | { kind: 'ok'; text: string; calls: CollectedCall[]; stopReason: StopReason }
    | { kind: 'error'; error: AgentError }
    | { kind: 'cancelled' }
  > {
    const adapter = adapterFor(options.provider.kind);
    const request = adapter.buildRequest({
      provider: options.provider,
      system: options.system,
      messages: options.messages,
      tools: options.tools.schemas(),
      maxOutputTokens: options.maxOutputTokens ?? 8192,
      ...(options.temperature !== undefined ? { temperature: options.temperature } : {}),
    });

    const decoder = adapter.createDecoder();

    let text = '';
    const calls: CollectedCall[] = [];
    let stopReason: StopReason = 'unknown';
    let error: AgentError | null = null;
    let status: number | undefined;

    const consume = (events: StreamEvent[]): void => {
      for (const event of events) {
        switch (event.type) {
          case 'text_delta':
            text += event.text;
            options.onEvent({ type: 'text', text: event.text });
            break;
          case 'tool_call_start':
          case 'tool_call_delta':
            // Arguments are not parseable until the call ends, so nothing acts
            // on these; they exist so a tool card can appear while it streams.
            break;
          case 'tool_call_end':
            calls.push({ id: event.id, name: event.name, args: event.args });
            break;
          case 'usage':
            Object.assign(usage, event.usage);
            options.onEvent({ type: 'usage', usage: { ...usage } });
            break;
          case 'done':
            stopReason = event.stopReason;
            break;
          case 'error':
            error = event.error;
            break;
          default:
            assertNever(event, 'stream event');
        }
      }
    };

    try {
      await this.#host.netStream(
        request,
        (chunk: GatewayChunk) => {
          if (chunk.status !== undefined) status = chunk.status;
          if (chunk.text !== '') consume(decoder.push(chunk.text));
          if (chunk.error !== undefined) {
            error = { kind: 'network', message: chunk.error };
          }
        },
        options.signal,
      );
    } catch (cause) {
      if (options.signal.aborted) return { kind: 'cancelled' };
      return {
        kind: 'error',
        error: { kind: 'network', message: describe(cause) },
      };
    }

    consume(decoder.end());
    if (options.signal.aborted) return { kind: 'cancelled' };

    // An HTTP error body is not SSE, so the decoder will have found nothing.
    // Report the status rather than "the provider closed the stream early",
    // which would send the user looking at their network.
    if (status !== undefined && status >= 400) {
      return { kind: 'error', error: fromStatus(status, error) };
    }
    if (error !== null) return { kind: 'error', error };

    return { kind: 'ok', text, calls, stopReason };
  }

  /**
   * Authorise, then run, one tool call.
   *
   * Every path in the exit table below produces a `tool_result` block. Leaving
   * one out would leave the conversation with a `tool_use` the provider has no
   * answer for, which most providers reject outright.
   */
  async #runCall(call: CollectedCall, options: RunOptions): Promise<ContentBlock> {
    const tool: AgentTool<never, AgentHost> | undefined = options.tools.get(call.name);
    if (!tool) {
      return toolResult(call.id, `There is no tool called ${call.name}.`, true);
    }

    let args: never;
    try {
      args = tool.parse(call.args) as never;
    } catch (cause) {
      return toolResult(call.id, `Those arguments are not valid: ${describe(cause)}`, true);
    }

    const title = tool.describe(args);
    options.onEvent({
      type: 'tool_start',
      callId: call.id,
      toolName: tool.name,
      title,
      args: call.args,
    });

    // The capability comes off the registration, never off `call.args`.
    const outcome = await options.permissions.request({
      vaultId: options.vaultId,
      mode: options.mode,
      capability: tool.capability,
      toolName: tool.name,
      title,
      paths: tool.paths(args),
    });

    if (!outcome.granted) {
      const message = outcome.reason ?? 'That is not permitted.';
      options.onEvent({
        type: 'tool_end',
        callId: call.id,
        toolName: tool.name,
        status: 'denied',
        result: message,
      });
      // Told to the model plainly. It can then explain or take another route,
      // which is more useful than a silent failure — and it still cannot act.
      return toolResult(call.id, `Permission refused: ${message}`, true);
    }

    try {
      const result = await tool.run(args, {
        host: this.#host,
        vaultId: options.vaultId,
        signal: options.signal,
      });
      options.onEvent({
        type: 'tool_end',
        callId: call.id,
        toolName: tool.name,
        status: result.isError ? 'error' : 'ok',
        result: result.content,
        ...(result.display !== undefined ? { display: result.display } : {}),
      });
      return toolResult(call.id, result.content, result.isError);
    } catch (cause) {
      const message = describe(cause);
      options.onEvent({
        type: 'tool_end',
        callId: call.id,
        toolName: tool.name,
        status: 'error',
        result: message,
      });
      return toolResult(call.id, `The tool failed: ${message}`, true);
    }
  }
}

function toolResult(id: string, content: string, isError: boolean): ContentBlock {
  return { type: 'tool_result', id, content, isError };
}

function fromStatus(status: number, existing: AgentError | null): AgentError {
  // A provider that sent a real error frame gets to describe its own failure.
  // A `network` error at this point is the decoder saying "that was not a
  // stream", which is true of every HTTP error body and tells the user
  // nothing — the status is the useful fact, so it wins.
  if (existing && existing.kind !== 'network') return { ...existing, status };
  if (status === 401 || status === 403) {
    return { kind: 'auth', status, message: 'The provider rejected the API key.' };
  }
  if (status === 429) {
    return { kind: 'rate_limit', status, message: 'The provider is rate limiting this key.' };
  }
  if (status >= 500) {
    return { kind: 'overloaded', status, message: 'The provider is having trouble right now.' };
  }
  return {
    kind: 'invalid_request',
    status,
    message: `The provider refused the request (${status}).`,
  };
}

function describe(cause: unknown): string {
  if (cause instanceof Error) return cause.message;
  return String(cause);
}
