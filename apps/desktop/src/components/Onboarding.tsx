import { useCallback, useEffect, useState } from 'react';
import { FolderOpen, FolderPlus, Notebook, X } from 'lucide-react';
import type { RecentVault } from '@notebrowse/shared-types';

import * as ipc from '@/ipc/commands';
import { NbError, describeError } from '@/ipc/error';
import { toast } from '@/lib/toast';
import { useVault } from '@/stores/vault';

/**
 * The first screen: open a folder, or pick one that was opened before.
 *
 * A folder is not a vault until the user says so. Opening a folder that has no
 * `.notebrowse/` asks first, because initialising writes into a directory the
 * user may have picked by mistake.
 */
export function Onboarding(): React.JSX.Element {
  const [recents, setRecents] = useState<RecentVault[]>([]);
  const [pendingInit, setPendingInit] = useState<string | null>(null);
  const [writeAgents, setWriteAgents] = useState(true);
  const [busy, setBusy] = useState(false);
  const open = useVault((s) => s.open);

  const refreshRecents = useCallback(() => {
    ipc
      .recentVaults()
      .then(setRecents)
      .catch(() => setRecents([]));
  }, []);

  useEffect(refreshRecents, [refreshRecents]);

  const openPath = useCallback(
    async (path: string, initialize: boolean, options?: { writeAgentsMd?: boolean }) => {
      setBusy(true);
      try {
        const vault = await open(path, initialize);
        setPendingInit(null);
        if (options?.writeAgentsMd) {
          await ipc.writeAgentsMd(vault.id, false).catch((error: unknown) => {
            if (error instanceof NbError && error.code === 'already_exists') return;
            toast.error(describeError(error));
          });
        }
      } catch (error) {
        if (error instanceof NbError && error.code === 'needs_init') {
          setPendingInit(path);
        } else {
          toast.error(describeError(error));
        }
      } finally {
        setBusy(false);
      }
    },
    [open],
  );

  const choose = useCallback(
    async (initialize: boolean) => {
      try {
        const path = await ipc.pickFolder(initialize);
        if (path) await openPath(path, initialize);
      } catch (error) {
        toast.error(describeError(error));
      }
    },
    [openPath],
  );

  return (
    <main className="flex h-full items-center justify-center p-8">
      <div className="w-full max-w-lg">
        <div className="mb-8 flex items-center gap-3">
          <Notebook size={28} className="text-accent" aria-hidden />
          <div>
            <h1 className="text-[20px] font-semibold tracking-tight">NoteBrowse</h1>
            <p className="text-muted text-[13px]">
              A folder of Markdown and HTML notes, with a browser for them.
            </p>
          </div>
        </div>

        {pendingInit ? (
          <div
            className="border-line bg-raised mb-6 rounded-nb border p-4"
            role="alertdialog"
            aria-labelledby="init-title"
          >
            <h2 id="init-title" className="mb-1 text-[14px] font-medium">
              Set up this folder as a vault?
            </h2>
            <p className="text-muted mb-3 text-[12px]">
              NoteBrowse will create a <code>.notebrowse/</code> folder in{' '}
              <span className="nb-selectable font-mono">{pendingInit}</span> to hold its vault id
              and workspace settings. Your notes are not changed.
            </p>
            <label className="mb-3 flex items-start gap-2 text-[12px]">
              <input
                type="checkbox"
                className="mt-0.5"
                checked={writeAgents}
                onChange={(e) => setWriteAgents(e.target.checked)}
              />
              <span>
                Also write an <code>AGENTS.md</code> describing this vault for command-line agents.
                It is a document, not a permission — nothing in it can grant access.
              </span>
            </label>
            <div className="flex gap-2">
              <button
                type="button"
                className="bg-accent text-white rounded-nb px-3 py-1.5 text-[12px] font-medium hover:bg-accent-hover nb-motion"
                disabled={busy}
                onClick={() => void openPath(pendingInit, true, { writeAgentsMd: writeAgents })}
              >
                Set up vault
              </button>
              <button
                type="button"
                className="border-line hover:bg-hover rounded-nb border px-3 py-1.5 text-[12px] nb-motion"
                onClick={() => setPendingInit(null)}
              >
                Cancel
              </button>
            </div>
          </div>
        ) : null}

        <div className="flex gap-2">
          <button
            type="button"
            className="border-line hover:bg-hover flex flex-1 items-center gap-2 rounded-nb border px-3 py-2 text-[13px] nb-motion"
            onClick={() => void choose(false)}
            disabled={busy}
          >
            <FolderOpen size={16} aria-hidden /> Open folder…
          </button>
          <button
            type="button"
            className="border-line hover:bg-hover flex flex-1 items-center gap-2 rounded-nb border px-3 py-2 text-[13px] nb-motion"
            onClick={() => void choose(true)}
            disabled={busy}
          >
            <FolderPlus size={16} aria-hidden /> New vault…
          </button>
        </div>

        {recents.length > 0 ? (
          <section className="mt-8">
            <h2 className="text-subtle mb-2 text-[11px] font-medium uppercase tracking-wide">
              Recent
            </h2>
            <ul className="flex flex-col">
              {recents.map((r) => (
                <li key={r.id} className="group flex items-center">
                  <button
                    type="button"
                    className="hover:bg-hover flex-1 rounded-nb px-2 py-1.5 text-left nb-motion disabled:opacity-50"
                    disabled={!r.exists || busy}
                    onClick={() => void openPath(r.path, true)}
                  >
                    <span className="text-[13px]">{r.name}</span>
                    <span className="text-subtle ml-2 text-[11px]">
                      {r.exists ? r.path : `${r.path} — no longer there`}
                    </span>
                  </button>
                  <button
                    type="button"
                    aria-label={`Remove ${r.name} from the recent list`}
                    className="text-subtle hover:text-ink px-2 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                    onClick={() => {
                      void ipc.forgetVault(r.id).then(refreshRecents);
                    }}
                  >
                    <X size={13} aria-hidden />
                  </button>
                </li>
              ))}
            </ul>
          </section>
        ) : null}
      </div>
    </main>
  );
}
