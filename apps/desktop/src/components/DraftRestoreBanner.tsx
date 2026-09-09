import { useState } from 'react';
import type { Draft } from '@notebrowse/shared-types';

import * as ipc from '@/ipc/commands';
import { describeError } from '@/ipc/error';
import { toast } from '@/lib/toast';
import { useTabs } from '@/stores/tabs';

/**
 * Offered after a vault opens when crash-recovery drafts exist.
 *
 * Recover loads the draft into a dirty buffer so the user can keep typing.
 * Discard deletes the draft file. Neither writes the vault until the user saves.
 */
export function DraftRestoreBanner({
  vaultId,
  drafts,
  onResolved,
}: {
  vaultId: string;
  drafts: Draft[];
  onResolved: (path: string) => void;
}): React.JSX.Element | null {
  if (drafts.length === 0) return null;

  return (
    <div
      role="region"
      aria-label="Unsaved drafts"
      className="border-line bg-warning-soft text-ink border-b px-3 py-2 text-[12px]"
    >
      <p className="mb-1.5">
        NoteBrowse found unsaved text from the last session. Recover keeps it in the editor; Discard
        throws it away.
      </p>
      <ul className="space-y-1">
        {drafts.map((draft) => (
          <DraftRow key={draft.path} vaultId={vaultId} draft={draft} onResolved={onResolved} />
        ))}
      </ul>
    </div>
  );
}

function DraftRow({
  vaultId,
  draft,
  onResolved,
}: {
  vaultId: string;
  draft: Draft;
  onResolved: (path: string) => void;
}): React.JSX.Element {
  const [busy, setBusy] = useState(false);

  const recover = async (): Promise<void> => {
    setBusy(true);
    try {
      await useTabs.getState().restoreDraft(vaultId, draft.path, draft.content);
      onResolved(draft.path);
    } catch (error) {
      toast.error(describeError(error));
    } finally {
      setBusy(false);
    }
  };

  const discard = async (): Promise<void> => {
    setBusy(true);
    try {
      await ipc.clearDraft(vaultId, draft.path);
      onResolved(draft.path);
    } catch (error) {
      toast.error(describeError(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <li className="flex items-center gap-2">
      <span className="min-w-0 flex-1 truncate font-mono">{draft.path}</span>
      <button
        type="button"
        className="border-line hover:bg-hover rounded-nb border px-2 py-0.5 text-[12px] nb-motion disabled:opacity-50"
        disabled={busy}
        onClick={() => void recover()}
      >
        Recover
      </button>
      <button
        type="button"
        className="border-line hover:bg-hover rounded-nb border px-2 py-0.5 text-[12px] nb-motion disabled:opacity-50"
        disabled={busy}
        onClick={() => void discard()}
      >
        Discard
      </button>
    </li>
  );
}
