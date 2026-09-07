/**
 * `@notebrowse/agent-core` — the agent loop, provider adapters, and tool
 * registry, with no React and no direct filesystem access.
 *
 * Everything privileged happens behind the {@link AgentHost} this package is
 * given; it never talks to a provider directly and never sees an API key.
 */
export const AGENT_CORE_VERSION = '0.1.0';

export * from './events.js';
export * from './messages.js';
export * from './provider.js';
export * from './tools.js';
export * from './changeset.js';
export * from './host.js';
export * from './session.js';
export * from './permission.js';
export * from './runner.js';
export * from './tools/schemas/index.js';
export * from './tools/vault-tools.js';
export * from './adapters/index.js';
