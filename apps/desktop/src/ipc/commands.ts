/**
 * Typed wrappers for every host command.
 *
 * This module is the *only* place in the UI that calls `invoke`. Two reasons:
 * a single place to translate host errors into {@link NbError}, and a single
 * place to read when auditing what the webview is able to ask the host to do.
 * The webview has no filesystem, shell, or HTTP plugin of its own — the list
 * below is the entire reach of the UI.
 */
import { Channel, invoke } from '@tauri-apps/api/core';
import type {
  AuditEntry,
  ExportedNote,
  AppInfo,
  ApplyResult,
  ChangeSet,
  Decision,
  PermissionMode,
  SessionGrants,
  ToolCapability,
  ValidatedPlan,
  NetChunk,
  NetRequest,
  NetProbeResult,
  Provider,
  Backlink,
  FileRow,
  IndexState as IndexStateDto,
  OutgoingLink,
  OutlineHeading,
  QuickOpenHit,
  SearchHit,
  TagCount,
  UnresolvedLink,
  AppSettings,
  DirListing,
  Draft,
  FileVersion,
  NewNoteKind,
  PreviewFrameConfig,
  RecentVault,
  RenamePreview,
  RenameResult,
  StyleRequest,
  TextFile,
  TrashOutcome,
  TrustGrant,
  TrustLevel,
  TrustScope,
  TrustState as TrustStateDto,
  VaultInfo,
  WorkspaceConfig,
} from '@notebrowse/shared-types';

import { toNbError } from './error';

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw toNbError(error);
  }
}

// --- application -----------------------------------------------------------

export const appInfo = (): Promise<AppInfo> => call('app_info');

export const getSettings = (): Promise<AppSettings> => call('app_get_settings');

export const setSettings = (settings: AppSettings): Promise<AppSettings> =>
  call('app_set_settings', { settings });

export const pickFolder = (create = false): Promise<string | null> =>
  call('app_pick_folder', { create });

export const recentVaults = (): Promise<RecentVault[]> => call('app_recent_vaults');

export const forgetVault = (vaultId: string): Promise<void> =>
  call('app_forget_vault', { vaultId });

export const loadSession = (vaultId: string): Promise<unknown> =>
  call('app_load_session', { vaultId });

export const saveSession = (vaultId: string, session: unknown): Promise<void> =>
  call('app_save_session', { vaultId, session });

export const saveDraft = (
  vaultId: string,
  path: string,
  content: string,
  baseHash: string | null,
): Promise<void> => call('app_save_draft', { vaultId, path, content, baseHash });

export const listDrafts = (vaultId: string): Promise<Draft[]> =>
  call('app_list_drafts', { vaultId });

export const clearDraft = (vaultId: string, path: string): Promise<void> =>
  call('app_clear_draft', { vaultId, path });

export const loadAgentSession = (vaultId: string): Promise<unknown> =>
  call('app_load_agent_session', { vaultId });

export const saveAgentSession = (vaultId: string, session: unknown): Promise<void> =>
  call('app_save_agent_session', { vaultId, session });

export const logToHost = (level: 'info' | 'warn' | 'error' | 'debug', message: string): void => {
  void call('app_log', { level, message }).catch(() => {
    /* logging must never break the UI */
  });
};

// --- vault -----------------------------------------------------------------

export const openVault = (path: string, initialize: boolean): Promise<VaultInfo> =>
  call('vault_open', { path, initialize });

export const closeVault = (vaultId: string): Promise<void> => call('vault_close', { vaultId });

export const vaultInfo = (vaultId: string): Promise<VaultInfo> => call('vault_info', { vaultId });

export const setWorkspace = (vaultId: string, workspace: WorkspaceConfig): Promise<VaultInfo> =>
  call('vault_set_workspace', { vaultId, workspace });

export const listDir = (vaultId: string, path: string, showIgnored: boolean): Promise<DirListing> =>
  call('vault_list_dir', { vaultId, path, showIgnored });

export const readText = (vaultId: string, path: string): Promise<TextFile> =>
  call('vault_read_text', { vaultId, path });

export const statFile = (vaultId: string, path: string): Promise<FileVersion> =>
  call('vault_stat', { vaultId, path });

export interface WriteOptions {
  /** The version the editor loaded. Omit only when overwriting deliberately. */
  expected: FileVersion | null;
  lineEnding?: 'lf' | 'crlf';
  bom?: boolean;
}

export const writeText = (
  vaultId: string,
  path: string,
  content: string,
  options: WriteOptions,
): Promise<FileVersion> =>
  call('vault_write_text', {
    vaultId,
    path,
    content,
    expected: options.expected,
    lineEnding: options.lineEnding ?? 'lf',
    bom: options.bom ?? false,
  });

/**
 * Native Save As, constrained to the vault. Resolves to the new vault-relative
 * path, or null if the dialog was cancelled. Paths outside the vault fail.
 */
export const saveAs = (
  vaultId: string,
  fromPath: string,
  content: string,
): Promise<string | null> => call('vault_save_as', { vaultId, fromPath, content });

/** Write a dropped file under `attachments/`. Returns the vault-relative path. */
export const importAttachment = (
  vaultId: string,
  filename: string,
  contents: number[],
): Promise<string> => call('vault_import_attachment', { vaultId, filename, contents });

export const hasAgentsMd = (vaultId: string): Promise<boolean> =>
  call('vault_has_agents_md', { vaultId });

export const writeAgentsMd = (vaultId: string, overwrite = false): Promise<string> =>
  call('vault_write_agents_md', { vaultId, overwrite });

export const createNote = (
  vaultId: string,
  dir: string,
  kind: NewNoteKind,
  title?: string,
): Promise<string> => call('vault_create_note', { vaultId, dir, kind, title: title ?? null });

export const createFolder = (vaultId: string, path: string): Promise<string> =>
  call('vault_create_folder', { vaultId, path });

export const renamePath = (
  vaultId: string,
  from: string,
  to: string,
  updateLinks = false,
): Promise<RenameResult> => call('vault_rename', { vaultId, from, to, updateLinks });

/** How many notes link to this one, asked before a rename so links can be kept. */
export const renamePreview = (vaultId: string, path: string): Promise<RenamePreview> =>
  call('vault_rename_preview', { vaultId, path });

export const deletePath = (vaultId: string, path: string): Promise<TrashOutcome> =>
  call('vault_delete', { vaultId, path });

export const restoreFromTrash = (vaultId: string, token: string): Promise<string> =>
  call('vault_restore_from_trash', { vaultId, token });

/** Hand the preview the buffer the user is looking at, or clear it with `null`. */
export const setDraftForPreview = (
  vaultId: string,
  path: string,
  content: string | null,
): Promise<void> => call('vault_set_draft', { vaultId, path, content });

// --- preview and trust -----------------------------------------------------

export const previewConfig = (vaultId: string, path: string): Promise<PreviewFrameConfig> =>
  call('preview_config', { vaultId, path });

export const openExternal = (url: string): Promise<void> => call('preview_open_external', { url });

export const trustState = (vaultId: string, path: string): Promise<TrustStateDto> =>
  call('trust_state', { vaultId, path });

export const trustGrant = (
  vaultId: string,
  scope: TrustScope,
  level: TrustLevel,
  allowedDomains: string[] = [],
): Promise<TrustStateDto> => call('trust_grant', { vaultId, scope, level, allowedDomains });

export const trustRevoke = (vaultId: string, scope: TrustScope): Promise<TrustGrant[]> =>
  call('trust_revoke', { vaultId, scope });

export const trustRevokeAll = (vaultId: string): Promise<TrustGrant[]> =>
  call('trust_revoke_all', { vaultId });

export const toggleTask = (
  vaultId: string,
  path: string,
  line: number,
  checked: boolean,
): Promise<void> => call('note_toggle_task', { vaultId, path, line, checked });

// --- folder styles ---------------------------------------------------------

export const styleRequest = (vaultId: string, path: string): Promise<StyleRequest> =>
  call('style_request', { vaultId, path });

export const readStyleImport = (
  vaultId: string,
  baseDir: string,
  specifier: string,
): Promise<string> => call('style_read_import', { vaultId, baseDir, specifier });

export const putCompiledStyle = (hash: string, css: string): Promise<void> =>
  call('style_put_compiled', { hash, css });

export const clearStyleCache = (): Promise<void> => call('style_clear_cache');

// --- index -----------------------------------------------------------------

export const indexState = (vaultId: string): Promise<IndexStateDto> =>
  call('index_state', { vaultId });

export const rescanIndex = (vaultId: string): Promise<void> => call('index_rescan', { vaultId });

export const search = (vaultId: string, query: string, limit?: number): Promise<SearchHit[]> =>
  call('index_search', { vaultId, query, limit: limit ?? null });

export const quickOpen = (
  vaultId: string,
  query: string,
  limit?: number,
): Promise<QuickOpenHit[]> => call('index_quick_open', { vaultId, query, limit: limit ?? null });

export const backlinks = (vaultId: string, path: string): Promise<Backlink[]> =>
  call('index_backlinks', { vaultId, path });

export const outgoingLinks = (vaultId: string, path: string): Promise<OutgoingLink[]> =>
  call('index_outgoing_links', { vaultId, path });

export const unresolvedLinks = (vaultId: string, limit?: number): Promise<UnresolvedLink[]> =>
  call('index_unresolved_links', { vaultId, limit: limit ?? null });

export const tags = (vaultId: string): Promise<TagCount[]> => call('index_tags', { vaultId });

export const filesWithTag = (vaultId: string, tag: string): Promise<FileRow[]> =>
  call('index_files_with_tag', { vaultId, tag });

export const outline = (vaultId: string, path: string): Promise<OutlineHeading[]> =>
  call('index_outline', { vaultId, path });

export const suggestNotes = (
  vaultId: string,
  query: string,
  limit?: number,
): Promise<QuickOpenHit[]> => call('index_suggest_notes', { vaultId, query, limit: limit ?? null });

export const recentNotes = (vaultId: string, limit?: number): Promise<FileRow[]> =>
  call('index_recent_notes', { vaultId, limit: limit ?? null });

// --- providers and secrets -------------------------------------------------
//
// There is no `getSecret`. The three commands below can say whether a key
// exists, set one, and delete one; reading a key happens only inside the Rust
// network gateway, when a request header is assembled.

export const listProviders = (): Promise<Provider[]> => call('providers_list');

export const upsertProvider = (provider: Provider): Promise<Provider[]> =>
  call('providers_upsert', { provider });

export const removeProvider = (providerId: string): Promise<Provider[]> =>
  call('providers_remove', { providerId });

export const setSecret = (providerId: string, secret: string): Promise<void> =>
  call('secrets_set', { providerId, secret });

export const hasSecret = (providerId: string): Promise<boolean> =>
  call('secrets_has', { providerId });

export const deleteSecret = (providerId: string): Promise<void> =>
  call('secrets_delete', { providerId });

// --- provider network ------------------------------------------------------

/**
 * Send one provider request through the host gateway.
 *
 * The request carries a `{{secret:<providerId>}}` placeholder where the
 * credential belongs; Rust substitutes it after checking the URL against the
 * provider's pinned host. Nothing here ever holds a key, and the application
 * CSP keeps `connect-src` closed, so this is the only route to a provider.
 */
export const netRequestStream = (
  requestId: string,
  request: NetRequest,
  onChunk: (chunk: NetChunk) => void,
): Promise<void> => {
  const channel = new Channel<NetChunk>();
  channel.onmessage = onChunk;
  return call('net_request_stream', { requestId, request, channel });
};

/** Stop an in-flight request. Resolves false if it had already finished. */
export const netCancel = (requestId: string): Promise<boolean> => call('net_cancel', { requestId });

// --- agent ------------------------------------------------------------------
//
// Authorisation is decided in Rust. These wrappers carry a question and bring
// back an answer; nothing here can turn a refusal into a run.

export interface AuthorizeArgs {
  vaultId: string;
  mode: PermissionMode;
  capability: ToolCapability;
  toolName: string;
  paths: string[];
  grants: SessionGrants;
  isBinaryWrite: boolean;
}

export const agentAuthorize = (request: AuthorizeArgs): Promise<Decision> =>
  call('agent_authorize', { request });

export const agentValidateChangeSet = (
  vaultId: string,
  changeSet: ChangeSet,
): Promise<ValidatedPlan> => call('agent_validate_change_set', { vaultId, changeSet });

/**
 * Apply a reviewed proposal.
 *
 * `approved` says the user answered a permission card for this exact change
 * set. The host re-authorises regardless, and `approved` can only satisfy an
 * `ask` — a policy `deny` is refused whatever this argument says.
 */
export const agentApplyChangeSet = (
  vaultId: string,
  changeSet: ChangeSet,
  mode: PermissionMode,
  grants: SessionGrants,
  approved: boolean,
): Promise<ApplyResult> =>
  call('agent_apply_change_set', { vaultId, changeSet, mode, grants, approved });

export const agentUndoChangeSet = (vaultId: string, changeSetId: string): Promise<void> =>
  call('agent_undo_change_set', { vaultId, changeSetId });

export const agentAuditTail = (vaultId: string, limit?: number): Promise<AuditEntry[]> =>
  call('agent_audit_tail', { vaultId, limit: limit ?? null });

/** Append one line to the audit log from the UI side (permission answers). */
export const agentAudit = (
  vaultId: string,
  tool: string,
  paths: string[],
  outcome: string,
  detail?: string,
): Promise<void> =>
  call('agent_audit_append', { vaultId, tool, paths, outcome, detail: detail ?? null });

// --- export -----------------------------------------------------------------

/** Render a note to standalone HTML. Writes nothing. */
export const exportNoteHtml = (vaultId: string, path: string): Promise<ExportedNote> =>
  call('export_note_html', { vaultId, path });

/**
 * Render a note and save it wherever the user chooses.
 *
 * Resolves to the chosen path, or null when the dialog was cancelled. The
 * destination comes from the operating system's save dialog, opened by the
 * host — the webview never names a path outside the vault.
 */
export const exportNoteToFile = (vaultId: string, path: string): Promise<string | null> =>
  call('export_note_to_file', { vaultId, path });

export const finishClose = (): Promise<void> => call('app_finish_close');

export const netProbe = (request: NetRequest): Promise<NetProbeResult> =>
  call('net_probe', { request });
