/**
 * The privileged surface `agent-core` is handed.
 *
 * This package performs no I/O. Everything that touches the network, the
 * keychain, the vault, or the policy engine arrives through this interface,
 * which the desktop app implements over Tauri commands and the tests implement
 * with plain objects. Two consequences worth stating:
 *
 * - The agent loop is fully unit-testable without a host process.
 * - The reach of the agent is exactly this interface. There is no ambient
 *   `fetch`, no `invoke`, and no filesystem access anywhere in this package,
 *   so auditing what an agent can do means reading one file.
 *
 * Note what is *absent*: there is no `getSecret`, no `setPermissionMode`, and
 * no `applyWithoutAsking`. Secrets stay in Rust; the mode comes from user
 * settings; applying always goes through {@link AgentHost.authorize} first.
 */
import type {
  Backlink,
  ChangeSet,
  Decision,
  DirListing,
  FileVersion,
  OutgoingLink,
  PermissionMode,
  Provider,
  SearchHit,
  SessionGrants,
  StyleCascade,
  TextFile,
  ToolCapability,
} from '@notebrowse/shared-types';

import type { GatewayRequest } from './provider.js';

/** What the runner asks the policy engine about, before running a tool. */
export interface AuthorizeInput {
  vaultId: string;
  mode: PermissionMode;
  capability: ToolCapability;
  /** Looked up from the registry, not from model output. */
  toolName: string;
  paths: string[];
  grants: SessionGrants;
}

/** A stream chunk from the provider gateway. */
export interface GatewayChunk {
  /** Decoded response body text. Empty on the terminal chunk. */
  text: string;
  /** Set once, on the first chunk. */
  status?: number;
  /** Set on the terminal chunk when the transport failed. */
  error?: string;
  done: boolean;
}

/**
 * The result of a change-set validation: what would happen, with diffs, before
 * anything is written.
 */
export interface ValidatedPlan {
  changeSetId: string;
  ops: unknown[];
  conflicts: string[];
}

export interface AgentHost {
  // --- provider network (Rust gateway) -------------------------------------

  /**
   * Send one request and stream the response back.
   *
   * The host verifies the URL's host against the provider's pinned allowlist
   * and substitutes `{{secret:<providerId>}}` header values from the keychain.
   * The returned promise settles when the stream ends; `signal` cancels it.
   */
  netStream(
    request: GatewayRequest,
    onChunk: (chunk: GatewayChunk) => void,
    signal: AbortSignal,
  ): Promise<void>;

  /** Configured providers, with `hasKey` but never a key. */
  listProviders(): Promise<Provider[]>;

  // --- policy ---------------------------------------------------------------

  /** Decided in Rust from user settings. The only authorisation in the loop. */
  authorize(input: AuthorizeInput): Promise<Decision>;

  /** Append one line to the agent audit log. */
  audit(entry: {
    vaultId: string;
    tool: string;
    paths: string[];
    outcome: string;
    detail?: string;
  }): Promise<void>;

  // --- vault reads ----------------------------------------------------------

  readText(vaultId: string, path: string): Promise<TextFile>;
  listDir(vaultId: string, path: string, showIgnored: boolean): Promise<DirListing>;
  search(vaultId: string, query: string, limit?: number): Promise<SearchHit[]>;
  backlinks(vaultId: string, path: string): Promise<Backlink[]>;
  outgoingLinks(vaultId: string, path: string): Promise<OutgoingLink[]>;
  styleCascade(vaultId: string, path: string): Promise<StyleCascade>;
  stat(vaultId: string, path: string): Promise<FileVersion>;

  // --- change sets ----------------------------------------------------------

  /** Re-reads the vault and reports what the proposal would do. Writes nothing. */
  validateChangeSet(vaultId: string, changeSet: ChangeSet): Promise<ValidatedPlan>;
  /** Snapshots, writes atomically, rolls back on failure. */
  applyChangeSet(vaultId: string, changeSet: ChangeSet): Promise<unknown>;
  undoChangeSet(vaultId: string, changeSetId: string): Promise<void>;

  // --- editor context -------------------------------------------------------

  /** The note the user is looking at, or null. Never guessed by the model. */
  openNoteContext(vaultId: string): Promise<OpenNoteContext | null>;
}

export interface OpenNoteContext {
  path: string;
  mode: 'edit' | 'preview' | 'split';
  /** 1-based inclusive line range of the current selection, when there is one. */
  selection?: { startLine: number; endLine: number; text: string };
}
