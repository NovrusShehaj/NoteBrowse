/**
 * The provider adapter contract.
 *
 * An adapter is a pure translator: request in, {@link GatewayRequest} out;
 * bytes in, {@link StreamEvent}s out. It performs no I/O, holds no state
 * between requests beyond a decoder it hands back, and — the part that matters
 * — never sees an API key. Header values carry a `{{secret:<providerId>}}`
 * placeholder that only the Rust gateway can resolve.
 *
 * That split is what keeps the webview out of the secret's blast radius: an
 * adapter can be wrong, or malicious, and still cannot exfiltrate a key,
 * because it never holds one and cannot choose the host it is sent to.
 */
import type { Provider, ProviderKind } from '@notebrowse/shared-types';

import type { StreamEvent } from './events.js';
import type { ModelMessage } from './messages.js';
import type { ToolSchema } from './tools.js';

/**
 * The placeholder an adapter puts where a credential belongs.
 *
 * Substituted in Rust, at the moment the request is sent, from the keychain
 * entry for that provider. If an adapter puts this in a *body* rather than a
 * header, the gateway refuses the request.
 */
export function secretPlaceholder(providerId: string): string {
  return `{{secret:${providerId}}}`;
}

/** Matches any secret placeholder, for tests and for the gateway's own checks. */
export const SECRET_PLACEHOLDER_RE = /\{\{secret:([A-Za-z0-9._-]{1,64})\}\}/g;

/**
 * What an adapter hands to the host gateway.
 *
 * `url` is checked against the provider's pinned host in Rust; nothing here
 * can widen it.
 */
export interface GatewayRequest {
  providerId: string;
  url: string;
  method: 'POST';
  /** Values may contain exactly one {@link secretPlaceholder}. */
  headers: Record<string, string>;
  body: string;
}

/**
 * What a provider can actually do.
 *
 * Read by the UI to decide what to offer, and by the runner to decide whether
 * a tool loop is possible at all. Never assumed.
 */
export interface ProviderCapabilities {
  supportsTools: boolean;
  supportsStreaming: boolean;
  supportsSystemPrompt: boolean;
  reportsUsage: boolean;
  /** Omitted when the adapter cannot know it for the configured model. */
  maxContextTokens?: number;
}

/** Everything needed to build one provider call. */
export interface ProviderRequestInput {
  provider: Provider;
  /** NoteBrowse's own instructions. Never contains vault content. */
  system: string;
  messages: ModelMessage[];
  /** Empty when the model should answer without tools. */
  tools: ToolSchema[];
  maxOutputTokens: number;
  temperature?: number;
}

/**
 * Turns transport chunks into events.
 *
 * `push` is called with each decoded string chunk as it arrives and returns the
 * events that chunk completed — often none, since SSE frames straddle chunk
 * boundaries. `end` is called once when the transport closes and returns
 * whatever the decoder was still holding, including a terminal `done` or
 * `error` if the provider never sent one.
 */
export interface StreamDecoder {
  push(chunk: string): StreamEvent[];
  end(): StreamEvent[];
}

export interface ProviderAdapter {
  /** Which {@link ProviderKind} this adapter serves. */
  readonly kind: ProviderKind;
  readonly capabilities: ProviderCapabilities;
  buildRequest(input: ProviderRequestInput): GatewayRequest;
  /** A fresh decoder per request; decoders are stateful and single-use. */
  createDecoder(): StreamDecoder;
}

/**
 * Incremental SSE frame parser shared by the adapters.
 *
 * Both MVP providers speak `text/event-stream`, and getting the buffering
 * wrong is the classic way to lose the last token of a response, so it lives
 * here with one set of tests rather than once per adapter.
 */
export class SseBuffer {
  #buffer = '';

  /** Feed a chunk; get back the complete frames it finished. */
  push(chunk: string): SseFrame[] {
    this.#buffer += chunk.replace(/\r\n/g, '\n').replace(/\r/g, '\n');
    const frames: SseFrame[] = [];
    let cut = this.#buffer.indexOf('\n\n');
    while (cut !== -1) {
      const raw = this.#buffer.slice(0, cut);
      this.#buffer = this.#buffer.slice(cut + 2);
      const frame = parseFrame(raw);
      if (frame) frames.push(frame);
      cut = this.#buffer.indexOf('\n\n');
    }
    return frames;
  }

  /** Flush a trailing frame that arrived without its blank-line terminator. */
  end(): SseFrame[] {
    const rest = this.#buffer;
    this.#buffer = '';
    const frame = rest.trim() === '' ? null : parseFrame(rest);
    return frame ? [frame] : [];
  }
}

export interface SseFrame {
  /** The `event:` field, or `'message'` when the provider omits it. */
  event: string;
  /** The `data:` field. Multiple data lines are joined with LF, per the spec. */
  data: string;
}

function parseFrame(raw: string): SseFrame | null {
  let event = 'message';
  const data: string[] = [];
  for (const line of raw.split('\n')) {
    if (line === '' || line.startsWith(':')) continue;
    const colon = line.indexOf(':');
    const field = colon === -1 ? line : line.slice(0, colon);
    let value = colon === -1 ? '' : line.slice(colon + 1);
    if (value.startsWith(' ')) value = value.slice(1);
    if (field === 'event') event = value;
    else if (field === 'data') data.push(value);
  }
  if (data.length === 0) return null;
  return { event, data: data.join('\n') };
}
