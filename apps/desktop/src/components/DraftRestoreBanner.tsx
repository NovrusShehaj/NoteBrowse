import { useState } from 'react';
import type { Draft } from '@notebrowse/shared-types';

import { Banner } from '@/components/ui/Banner';
import { Button } from '@/components/ui/Button';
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
    <Banner role="region" aria-label="Unsaved drafts" className="block">
      <p className="mb-1.5">
        NoteBrowse found unsaved text from the last session. Recover keeps it in the editor; Discard
        throws it away.
      </p>
      <ul className="space-y-1">
        {drafts.map((draft) => (
          <DraftRow key={draft.path} vaultId={vaultId} draft={draft} onResolved={onResolved} />
        ))}
      </ul>
    </Banner>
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
      <Button type="button" disabled={busy} onClick={() => void recover()}>
        Recover
      </Button>
      <Button type="button" disabled={busy} onClick={() => void discard()}>
        Discard
      </Button>
    </li>
  );
}
