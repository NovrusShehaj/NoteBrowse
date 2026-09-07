/**
 * The session model: what is on screen, and what gets persisted.
 *
 * Sessions live in app data, not in the vault, so a vault copied to another
 * machine carries no conversation history and no provider configuration with
 * it. Nothing in a session is trusted on load: the permission mode is read
 * from settings at run time, and stored grants are dropped rather than
 * restored, so reopening yesterday's session does not restore yesterday's
 * approvals.
 */
import type { ChangeSet, PermissionMode, SessionGrants } from '@notebrowse/shared-types';

import type { StopReason, TokenUsage } from './events.js';

/** One entry in the transcript. */
export type TranscriptItem =
  | { kind: 'user'; id: string; atMs: number; text: string; attachments: Attachment[] }
  | {
      kind: 'assistant';
      id: string;
      atMs: number;
      text: string;
      /** False while the response is still streaming. */
      complete: boolean;
      stopReason?: StopReason;
      usage?: TokenUsage;
    }
  | {
      kind: 'tool';
      id: string;
      atMs: number;
      toolName: string;
      title: string;
      args: unknown;
      status: ToolStatus;
      /** Rendered result, truncated for display. */
      result?: string;
      /** Present when the tool produced a proposal. */
      changeSetId?: string;
    }
  | {
      kind: 'permission';
      id: string;
      atMs: number;
      toolName: string;
      reason: string;
      paths: string[];
      answer: PermissionCardState;
    }
  | { kind: 'error'; id: string; atMs: number; message: string };

export type ToolStatus = 'running' | 'ok' | 'error' | 'denied' | 'cancelled';

/**
 * What became of a permission card, as recorded in the transcript.
 *
 * `'pending'` while the card is on screen. There is no `'always'`: a grant is
 * session-scoped by construction, and making one permanent is a settings
 * change the user makes deliberately, not a button on a prompt.
 *
 * Distinct from `PermissionAnswer` in `permission.ts`, which is the live
 * answer coming back from the UI; this is the durable record of it.
 */
export type PermissionCardState = 'pending' | 'once' | 'session_folder' | 'denied';

/** Something the user attached to a message. */
export type Attachment =
  | { kind: 'note'; path: string }
  | { kind: 'folder'; path: string }
  | { kind: 'selection'; path: string; startLine: number; endLine: number }
  /** `@vault` — resolved to top-k chunks at send time, not stored expanded. */
  | { kind: 'vault_search'; query: string };

/** A proposal awaiting review, with what happened to it. */
export interface ProposalRecord {
  changeSet: ChangeSet;
  status: 'proposed' | 'applied' | 'undone' | 'rejected' | 'conflicted';
  atMs: number;
}

export interface Session {
  id: string;
  vaultId: string;
  title: string;
  createdMs: number;
  updatedMs: number;
  providerId: string;
  model: string;
  transcript: TranscriptItem[];
  proposals: ProposalRecord[];
  /** Cumulative, for the cost display. Absent counts stay absent. */
  usage: TokenUsage;
}

/** The parts of a session that are *not* persisted. */
export interface SessionRuntime {
  /** Read from settings on every run; never restored from a stored session. */
  mode: PermissionMode;
  /** Session-scoped and deliberately not serialized. */
  grants: SessionGrants;
  running: boolean;
}

export function newSession(vaultId: string, providerId: string, model: string): Session {
  const now = Date.now();
  return {
    id: `s_${now.toString(36)}_${Math.random().toString(36).slice(2, 10)}`,
    vaultId,
    title: 'New session',
    createdMs: now,
    updatedMs: now,
    providerId,
    model,
    transcript: [],
    proposals: [],
    usage: {},
  };
}

export function freshRuntime(mode: PermissionMode): SessionRuntime {
  return { mode, grants: { folders: [], files: [], shellEnabled: false }, running: false };
}

/**
 * Strip everything session-scoped before writing to disk.
 *
 * Grants and the permission mode are not part of {@link Session}, so this is
 * mostly a statement of intent — but it is the function persistence calls, and
 * a test asserts that what comes out of it contains neither.
 */
export function forPersistence(session: Session): Session {
  return { ...session, transcript: session.transcript.map(redactPending) };
}

function redactPending(item: TranscriptItem): TranscriptItem {
  // A permission card that was never answered is stored as unanswered, not as
  // approved, so a crash mid-prompt cannot be reloaded as consent.
  if (item.kind === 'permission' && item.answer === 'pending') {
    return { ...item, answer: 'denied' };
  }
  return item;
}
