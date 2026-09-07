/**
 * The `AgentHost` implementation, over Tauri commands.
 *
 * `@notebrowse/agent-core` performs no I/O of its own; this is the whole of its
 * reach into the application. Reading this file tells you exactly what the
 * agent can do, and every entry is a command the host validates again on its
 * own side.
 *
 * Note the two commands that are *not* forwarded: there is no way to read a
 * provider key (none exists), and no way to change the permission mode. The
 * mode is read from settings by the caller and passed in.
 */
import type { AgentHost, GatewayChunk, OpenNoteContext } from '@notebrowse/agent-core';
import type { NetRequest } from '@notebrowse/shared-types';

import * as ipc from '@/ipc/commands';
import { useTabs } from '@/stores/tabs';

/** Cancellation ids are generated here so `net_cancel` can find the request. */
let requestCounter = 0;

export function createAgentHost(): AgentHost {
  return {
    async netStream(request, onChunk, signal) {
      requestCounter += 1;
      const requestId = `req_${Date.now().toString(36)}_${requestCounter}`;

      // The abort has to reach Rust: aborting only on this side would leave
      // the request running, and a cancelled turn would keep costing money.
      const cancel = (): void => {
        void ipc.netCancel(requestId).catch(() => undefined);
      };
      signal.addEventListener('abort', cancel, { once: true });

      const payload: NetRequest = {
        providerId: request.providerId,
        url: request.url,
        method: request.method,
        headers: request.headers,
        body: request.body,
      };

      try {
        await ipc.netRequestStream(requestId, payload, (chunk) => {
          onChunk(chunk as GatewayChunk);
        });
      } finally {
        signal.removeEventListener('abort', cancel);
      }
    },

    listProviders: () => ipc.listProviders(),

    authorize: (input) =>
      ipc.agentAuthorize({
        vaultId: input.vaultId,
        mode: input.mode,
        capability: input.capability,
        toolName: input.toolName,
        paths: input.paths,
        grants: input.grants,
        isBinaryWrite: false,
      }),

    audit: (entry) =>
      // Best effort. A log that cannot be written must not stop the session,
      // and it must not be able to imply a permission was granted either.
      ipc
        .agentAudit(entry.vaultId, entry.tool, entry.paths, entry.outcome, entry.detail)
        .catch(() => undefined),

    readText: (vaultId, path) => ipc.readText(vaultId, path),
    listDir: (vaultId, path, showIgnored) => ipc.listDir(vaultId, path, showIgnored),
    search: (vaultId, query, limit) => ipc.search(vaultId, query, limit),
    backlinks: (vaultId, path) => ipc.backlinks(vaultId, path),
    outgoingLinks: (vaultId, path) => ipc.outgoingLinks(vaultId, path),
    // `style_request` carries the compilation inputs as well as the cascade;
    // the tool only needs to say which stylesheets apply.
    styleCascade: async (vaultId, path) => {
      const request = await ipc.styleRequest(vaultId, path);
      return {
        tailwindEntry: request.tailwindEntry,
        cssFiles: request.cssFiles,
        hash: request.hash,
        optedOut: request.optedOut,
      };
    },
    stat: (vaultId, path) => ipc.statFile(vaultId, path),

    validateChangeSet: (vaultId, changeSet) => ipc.agentValidateChangeSet(vaultId, changeSet),
    applyChangeSet: () => {
      throw new Error(
        'Applying a change set is a user action; the agent panel calls the host command directly.',
      );
    },
    undoChangeSet: (vaultId, changeSetId) => ipc.agentUndoChangeSet(vaultId, changeSetId),

    async openNoteContext(): Promise<OpenNoteContext | null> {
      const { activePath, selection, viewModeFor } = useTabs.getState();
      if (!activePath) return null;
      const view = viewModeFor(activePath);
      const mode = view === 'preview' ? 'preview' : view === 'split' ? 'split' : 'edit';
      if (!selection || selection.path !== activePath) return { path: activePath, mode };
      return {
        path: activePath,
        mode,
        selection: {
          startLine: selection.startLine,
          endLine: selection.endLine,
          text: selection.text,
        },
      };
    },
  };
}
