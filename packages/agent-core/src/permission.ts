/**
 * The permission client.
 *
 * **This class does not decide anything.** It asks the Rust policy engine, and
 * when the answer is `ask` it shows the user a card and forwards whatever they
 * choose. There is deliberately no branch here that turns a `deny` into a run,
 * no local copy of the mode matrix, and no cached "the user already said yes to
 * something like this".
 *
 * The reason for the discipline: this code runs in the webview, which is the
 * part of NoteBrowse an attacker reaches first — through a note, through a
 * folder stylesheet, through model output. Anything decided here would be
 * decided in the blast radius. So the only power this file has is the power to
 * be wrong about what to display, and the host asks again before it writes.
 */
import type {
  Decision,
  PermissionMode,
  SessionGrants,
  ToolCapability,
} from '@notebrowse/shared-types';

import type { AgentHost } from './host.js';

/** What the user chose on a permission card. */
export type PermissionAnswer =
  /** Allow this one call. */
  | { kind: 'once' }
  /** Allow this call and anything under `folder` for the rest of the session. */
  | { kind: 'session_folder'; folder: string }
  /** Refuse. */
  | { kind: 'deny' };

/** What the UI needs in order to draw the card. */
export interface PermissionPrompt {
  toolName: string;
  title: string;
  /** The engine's own words. Displayed verbatim; never rewritten to persuade. */
  reason: string;
  paths: string[];
  capability: ToolCapability;
  /** Folder that "allow for this session" would grant, when one makes sense. */
  suggestedFolder: string | null;
}

/** The UI's side of the conversation. */
export type PermissionPresenter = (prompt: PermissionPrompt) => Promise<PermissionAnswer>;

/** The outcome of asking. `granted` is the only thing callers may act on. */
export interface PermissionOutcome {
  granted: boolean;
  /** Present when refused: the text to show in the transcript. */
  reason?: string;
  /** True when the refusal came from settings and a prompt would not help. */
  fromPolicy: boolean;
}

export interface PermissionRequest {
  vaultId: string;
  mode: PermissionMode;
  capability: ToolCapability;
  toolName: string;
  title: string;
  paths: string[];
}

export class PermissionClient {
  readonly #host: AgentHost;
  readonly #present: PermissionPresenter;
  #grants: SessionGrants;

  constructor(host: AgentHost, present: PermissionPresenter, grants?: SessionGrants) {
    this.#host = host;
    this.#present = present;
    this.#grants = grants ?? { folders: [], files: [], shellEnabled: false };
  }

  /** The grants accumulated this session. Read-only to callers. */
  get grants(): SessionGrants {
    return { ...this.#grants, folders: [...this.#grants.folders], files: [...this.#grants.files] };
  }

  /** Drop every grant. Called when a session ends or the vault closes. */
  reset(): void {
    this.#grants = { folders: [], files: [], shellEnabled: false };
  }

  /**
   * Ask whether a call may proceed.
   *
   * Exactly three outcomes, and the mapping is fixed:
   * `allow` → run; `deny` → refuse without prompting, because the user would
   * be answering a question the policy has already settled; `ask` → show the
   * card and do what the user says.
   */
  async request(request: PermissionRequest): Promise<PermissionOutcome> {
    const decision: Decision = await this.#host.authorize({
      vaultId: request.vaultId,
      mode: request.mode,
      capability: request.capability,
      toolName: request.toolName,
      paths: request.paths,
      grants: this.#grants,
    });

    switch (decision.decision) {
      case 'allow':
        return { granted: true, fromPolicy: false };

      // Not prompted. A deny is a settings decision, and offering a button
      // that appears to overrule it would be a lie about who is in control.
      case 'deny':
        await this.#audit(request, 'deny', decision.reason);
        return { granted: false, reason: decision.reason, fromPolicy: true };

      case 'ask': {
        const answer = await this.#present({
          toolName: request.toolName,
          title: request.title,
          reason: decision.reason,
          paths: request.paths,
          capability: request.capability,
          suggestedFolder: suggestFolder(request.paths),
        });
        return await this.#applyAnswer(request, answer);
      }

      default:
        // An unrecognised decision is refused, not assumed benign.
        return {
          granted: false,
          reason: 'The host returned an authorisation answer NoteBrowse does not understand.',
          fromPolicy: true,
        };
    }
  }

  async #applyAnswer(
    request: PermissionRequest,
    answer: PermissionAnswer,
  ): Promise<PermissionOutcome> {
    switch (answer.kind) {
      case 'deny':
        await this.#audit(request, 'deny', 'the user declined');
        return { granted: false, reason: 'You declined this change.', fromPolicy: false };

      case 'once':
        await this.#audit(request, 'allow', 'the user allowed it once');
        return { granted: true, fromPolicy: false };

      case 'session_folder': {
        // Recorded so later calls inside the same folder do not re-prompt —
        // and recorded *only* in memory, so it is gone when the session is.
        if (!this.#grants.folders.includes(answer.folder)) {
          this.#grants = { ...this.#grants, folders: [...this.#grants.folders, answer.folder] };
        }
        await this.#audit(request, 'allow', `the user allowed ${answer.folder} for this session`);
        return { granted: true, fromPolicy: false };
      }

      default:
        return { granted: false, reason: 'You declined this change.', fromPolicy: false };
    }
  }

  async #audit(request: PermissionRequest, outcome: string, detail: string): Promise<void> {
    try {
      await this.#host.audit({
        vaultId: request.vaultId,
        tool: request.toolName,
        paths: request.paths,
        outcome,
        detail,
      });
    } catch {
      // A failed audit write must not decide a permission question either way.
    }
  }
}

/**
 * The folder a "allow for this session" button would grant.
 *
 * The common parent of every path in the request, so approving an edit to
 * `Projects/2026/Plan.md` offers `Projects/2026` rather than the vault root.
 * Returns null when the paths share no parent, because the honest offer would
 * then be "the whole vault", which is a settings change, not a button.
 */
export function suggestFolder(paths: string[]): string | null {
  const parents = paths.map((p) => {
    const cut = p.lastIndexOf('/');
    return cut === -1 ? '' : p.slice(0, cut);
  });
  const first = parents[0];
  if (first === undefined) return null;
  let common = first.split('/').filter((s) => s !== '');
  for (const parent of parents.slice(1)) {
    const parts = parent.split('/').filter((s) => s !== '');
    const shared: string[] = [];
    for (let i = 0; i < Math.min(common.length, parts.length); i += 1) {
      if (common[i] !== parts[i]) break;
      shared.push(parts[i] as string);
    }
    common = shared;
  }
  return common.length === 0 ? null : common.join('/');
}
