import { useCallback, useEffect, useState } from 'react';
import { CornerDownRight, FilePlus2, Link2Off } from 'lucide-react';
import type { Backlink, OutgoingLink } from '@notebrowse/shared-types';

import * as ipc from '@/ipc/commands';
import { describeError } from '@/ipc/error';
import { plannedNoteFor } from '@/lib/links';
import { basename } from '@/lib/paths';
import { toast } from '@/lib/toast';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

/**
 * What links here, and what this note links to.
 *
 * Unresolved outgoing links are shown too: a link that points at nothing is the
 * most useful thing this panel can tell you, and clicking one offers to create
 * the note it was reaching for.
 */
export function BacklinksPanel({ path }: { path: string }): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const [incoming, setIncoming] = useState<Backlink[]>([]);
  const [outgoing, setOutgoing] = useState<OutgoingLink[]>([]);

  const [revision, setRevision] = useState(0);

  useEffect(() => {
    if (!vault) return;
    void ipc
      .backlinks(vault.id, path)
      .then(setIncoming)
      .catch(() => setIncoming([]));
    void ipc
      .outgoingLinks(vault.id, path)
      .then(setOutgoing)
      .catch(() => setOutgoing([]));
  }, [vault, path, revision]);

  const open = (target: string): void => {
    if (!vault) return;
    void useTabs.getState().openFile(vault.id, target, { pinned: true });
  };

  /**
   * Create the note a link was reaching for, then open it.
   *
   * The folder is created first because the host writes notes atomically into
   * an existing directory rather than making one on the way; a folder that is
   * already there is not an error worth showing.
   */
  const create = useCallback(
    async (targetRaw: string): Promise<void> => {
      if (!vault) return;
      const plan = plannedNoteFor(path, targetRaw);
      if (!plan) return;
      try {
        if (plan.dir !== '') {
          await ipc.createFolder(vault.id, plan.dir).catch(() => undefined);
        }
        const created = await ipc.createNote(vault.id, plan.dir, plan.kind, plan.stem);
        await useTabs.getState().openFile(vault.id, created, { pinned: true });
        // The link only stops being unresolved once the index has seen the new
        // file, so ask again rather than assuming.
        setRevision((r) => r + 1);
      } catch (e: unknown) {
        toast.error(describeError(e));
      }
    },
    [vault, path],
  );

  const unresolved = outgoing.filter((l) => l.targetFile === null);

  return (
    <div className="flex h-full min-h-0 flex-col overflow-auto">
      <section>
        <h2 className="text-subtle border-line sticky top-0 border-b bg-sunken px-3 py-1.5 text-[11px] font-medium uppercase tracking-wide">
          Linked from ({incoming.length})
        </h2>
        {incoming.length === 0 ? (
          <p className="text-subtle px-3 py-2 text-[12px]">No notes link here yet.</p>
        ) : (
          <ul>
            {incoming.map((link, i) => (
              <li key={`${link.fromPath}:${link.line}:${i}`}>
                <button
                  type="button"
                  className="hover:bg-hover w-full px-3 py-1.5 text-left nb-motion"
                  onClick={() => open(link.fromPath)}
                >
                  <span className="block truncate text-[12.5px]">
                    {link.fromTitle || basename(link.fromPath)}
                  </span>
                  <span className="text-subtle block truncate text-[11px]">
                    {link.fromPath}:{link.line}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>

      {unresolved.length > 0 ? (
        <section>
          <h2 className="text-subtle border-line sticky top-0 border-b bg-sunken px-3 py-1.5 text-[11px] font-medium uppercase tracking-wide">
            Points at nothing ({unresolved.length})
          </h2>
          <ul>
            {unresolved.map((link, i) => (
              <li
                key={`${link.targetRaw}:${link.line}:${i}`}
                className="group flex items-center gap-1.5 px-3 py-1.5 text-[12px]"
              >
                <Link2Off size={12} className="text-warning shrink-0" aria-hidden />
                <span className="flex-1 truncate">{link.targetRaw}</span>
                <span className="text-subtle text-[11px]">line {link.line}</span>
                {plannedNoteFor(path, link.targetRaw) ? (
                  <button
                    type="button"
                    aria-label={`Create note for ${link.targetRaw}`}
                    title={`Create note for ${link.targetRaw}`}
                    className="hover:bg-hover text-muted hover:text-ink shrink-0 rounded p-1 nb-motion"
                    onClick={() => void create(link.targetRaw)}
                  >
                    <FilePlus2 size={12} aria-hidden />
                  </button>
                ) : null}
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      <section>
        <h2 className="text-subtle border-line sticky top-0 border-b bg-sunken px-3 py-1.5 text-[11px] font-medium uppercase tracking-wide">
          Links to ({outgoing.length - unresolved.length})
        </h2>
        <ul>
          {outgoing
            .filter((l) => l.targetFile !== null)
            .map((link, i) => (
              <li key={`${link.targetFile}:${link.line}:${i}`}>
                <button
                  type="button"
                  className="hover:bg-hover flex w-full items-center gap-1.5 px-3 py-1.5 text-left nb-motion"
                  onClick={() => link.targetFile && open(link.targetFile)}
                >
                  <CornerDownRight size={12} className="text-subtle shrink-0" aria-hidden />
                  <span className="flex-1 truncate text-[12.5px]">
                    {basename(link.targetFile ?? '')}
                  </span>
                  <span className="text-subtle text-[11px]">line {link.line}</span>
                </button>
              </li>
            ))}
        </ul>
      </section>
    </div>
  );
}
