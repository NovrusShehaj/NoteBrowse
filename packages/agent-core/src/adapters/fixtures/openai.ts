/**
 * Captured OpenAI-compatible Chat Completions stream shapes.
 *
 * The variations here are not hypothetical: `id` on the first tool-call delta
 * only, `finish_reason` on a chunk with an empty delta, a usage-only trailing
 * chunk, and servers that stop after `[DONE]` without a `finish_reason` are all
 * things real OpenAI-compatible servers do.
 */

const chunk = (body: string): string => `data: ${body}\n\n`;

export const TEXT_ONLY =
  chunk(
    '{"id":"c1","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"role":"assistant","content":""},"finish_reason":null}]}',
  ) +
  chunk(
    '{"id":"c1","choices":[{"index":0,"delta":{"content":"Your roadmap "},"finish_reason":null}]}',
  ) +
  chunk(
    '{"id":"c1","choices":[{"index":0,"delta":{"content":"has three items."},"finish_reason":null}]}',
  ) +
  chunk('{"id":"c1","choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}') +
  chunk('{"id":"c1","choices":[],"usage":{"prompt_tokens":412,"completion_tokens":9}}') +
  'data: [DONE]\n\n';

/** Arguments split across deltas; only the first carries `id` and `name`. */
export const TOOL_CALL =
  chunk(
    '{"id":"c2","choices":[{"index":0,"delta":{"role":"assistant","content":"Let me read it."},"finish_reason":null}]}',
  ) +
  chunk(
    '{"id":"c2","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_abc","type":"function","function":{"name":"read_note","arguments":""}}]},"finish_reason":null}]}',
  ) +
  chunk(
    '{"id":"c2","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\\"path\\":"}}]},"finish_reason":null}]}',
  ) +
  chunk(
    '{"id":"c2","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\\"Projects/Roadmap.md\\"}"}}]},"finish_reason":null}]}',
  ) +
  chunk('{"id":"c2","choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}') +
  'data: [DONE]\n\n';

/** Two calls in one turn, distinguished only by `index`. */
export const PARALLEL_TOOL_CALLS =
  chunk(
    '{"id":"c3","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_a","type":"function","function":{"name":"read_note","arguments":"{\\"path\\":\\"a.md\\"}"}},{"index":1,"id":"call_b","type":"function","function":{"name":"read_note","arguments":"{\\"path\\":\\"b.md\\"}"}}]},"finish_reason":null}]}',
  ) +
  chunk('{"id":"c3","choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}') +
  'data: [DONE]\n\n';

/** A server that never sends usage — the common case for local models. */
export const NO_USAGE =
  chunk(
    '{"id":"c4","choices":[{"index":0,"delta":{"content":"Local answer."},"finish_reason":null}]}',
  ) +
  chunk('{"id":"c4","choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}') +
  'data: [DONE]\n\n';

/** An error delivered as a 200 chunk, which proxies do. */
export const ERROR_CHUNK = chunk(
  '{"error":{"message":"Incorrect API key provided","type":"invalid_api_key","code":"invalid_api_key"}}',
);

/** Output cap reached. */
export const MAX_TOKENS =
  chunk(
    '{"id":"c5","choices":[{"index":0,"delta":{"content":"It begins"},"finish_reason":null}]}',
  ) +
  chunk('{"id":"c5","choices":[{"index":0,"delta":{},"finish_reason":"length"}]}') +
  'data: [DONE]\n\n';

/**
 * A tool call that ends at `[DONE]` with no `finish_reason` — some servers
 * simply stop. The arguments are complete; only the terminator is missing.
 */
export const DONE_WITHOUT_FINISH_REASON =
  chunk(
    '{"id":"c6","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_q","type":"function","function":{"name":"search_vault","arguments":"{\\"query\\":\\"tags\\"}"}}]},"finish_reason":null}]}',
  ) + 'data: [DONE]\n\n';

/** The connection dropped mid-answer. */
export const TRUNCATED = chunk(
  '{"id":"c7","choices":[{"index":0,"delta":{"content":"Half a th"},"finish_reason":null}]}',
);
