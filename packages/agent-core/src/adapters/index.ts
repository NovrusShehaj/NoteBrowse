/**
 * The provider adapters NoteBrowse ships.
 *
 * Adding one means adding a `ProviderKind` in Rust and an entry here; nothing
 * else in the loop changes, because every adapter produces the same
 * `StreamEvent` union.
 */
import type { ProviderKind } from '@notebrowse/shared-types';

import type { ProviderAdapter } from '../provider.js';

import { anthropicAdapter } from './anthropic.js';
import { openAiAdapter } from './openai.js';

export { anthropicAdapter } from './anthropic.js';
export { openAiAdapter } from './openai.js';

const ADAPTERS: Record<ProviderKind, ProviderAdapter> = {
  anthropic: anthropicAdapter,
  openai_compatible: openAiAdapter,
};

/** The adapter for a provider kind. Exhaustive by construction. */
export function adapterFor(kind: ProviderKind): ProviderAdapter {
  return ADAPTERS[kind];
}
