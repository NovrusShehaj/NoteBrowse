/**
 * The normalized event stream every provider is flattened into.
 *
 * Adapters differ wildly in wire format — Anthropic sends typed SSE events with
 * indexed content blocks, OpenAI sends deltas on an array of choices — but the
 * agent loop should not know that. Each adapter produces this union and nothing
 * else, so a new provider is a new decoder rather than a new branch in the
 * runner.
 */

/** Where the model stopped, normalized across providers. */
export type StopReason =
  /** The model finished its turn. */
  | 'end_turn'
  /** The model wants one or more tools run before continuing. */
  | 'tool_use'
  /** The output token budget ran out mid-answer. */
  | 'max_tokens'
  /** The user cancelled. */
  | 'cancelled'
  /** The provider refused to answer. */
  | 'refusal'
  /** The provider ended the stream without saying why. */
  | 'unknown';

/**
 * Token counts as reported by the provider.
 *
 * Every field is optional because `reportsUsage` is a capability, not a
 * guarantee: cost display must degrade to "unknown" rather than to zero.
 */
export interface TokenUsage {
  inputTokens?: number;
  outputTokens?: number;
  cacheReadTokens?: number;
  cacheWriteTokens?: number;
}

/** Whether retrying the same request could plausibly succeed. */
export type AgentErrorKind =
  | 'auth'
  | 'rate_limit'
  | 'overloaded'
  | 'invalid_request'
  | 'network'
  | 'protocol'
  | 'cancelled'
  | 'unknown';

export interface AgentError {
  kind: AgentErrorKind;
  message: string;
  /** HTTP status, when the failure came back as a response. */
  status?: number;
  /** Seconds the provider asked us to wait, from `retry-after`. */
  retryAfterSeconds?: number;
}

/**
 * One normalized step of a provider response.
 *
 * The tool-call trio is deliberately split: providers stream arguments as a
 * partial JSON string, so `tool_call_end` is the only point at which arguments
 * are parseable. Nothing may act on a call before it ends.
 */
export type StreamEvent =
  /** A fragment of assistant-visible prose. */
  | { type: 'text_delta'; text: string }
  /** A tool call has begun. `args` are not known yet. */
  | { type: 'tool_call_start'; id: string; name: string }
  /** A fragment of the call's argument JSON, as sent. Not yet parseable. */
  | { type: 'tool_call_delta'; id: string; argsDelta: string }
  /** The call is complete. `args` is the parsed JSON, still unvalidated. */
  | { type: 'tool_call_end'; id: string; name: string; args: unknown }
  /** Token counts. May arrive more than once; later values replace earlier. */
  | { type: 'usage'; usage: TokenUsage }
  /** The stream ended normally. */
  | { type: 'done'; stopReason: StopReason }
  /** The stream ended badly. Always terminal. */
  | { type: 'error'; error: AgentError };

/** Narrows to the discriminant so `switch` statements can be exhaustive. */
export type StreamEventType = StreamEvent['type'];

/**
 * Compile-time exhaustiveness check.
 *
 * Call this in the `default` arm of any `switch` over {@link StreamEvent}:
 * adding a variant then fails typechecking at every consumer instead of
 * silently falling through one of them.
 */
export function assertNever(value: never, context = 'value'): never {
  throw new Error(`Unhandled ${context}: ${JSON.stringify(value)}`);
}
