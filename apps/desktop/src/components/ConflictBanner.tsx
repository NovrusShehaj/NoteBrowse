import { useState } from 'react';
import { AlertTriangle } from 'lucide-react';

import { TextMergeView } from '@/components/TextMergeView';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

/**
 * Shown when a file changed on disk while the buffer had unsaved edits.
 *
 * Neither version is thrown away without the user saying so: the banner offers
 * Keep mine, Load theirs, and Compare. Compare is read-only.
 */
export function ConflictBanner({ path }: { path: string }): React.JSX.Element | null {
  const vault = useVault((s) => s.vault);
  const buffer = useTabs((s) => s.buffers[path]);
  const conflict = buffer?.conflict;
  const [compare, setCompare] = useState(false);
  if (!conflict || !vault || !buffer) return null;

  return (
    <div className="border-line bg-warning-soft text-ink border-b">
      <div role="alert" className="flex items-center gap-3 px-3 py-2 text-[12px]">
        <AlertTriangle size={14} aria-hidden className="shrink-0" />
        <span className="flex-1">
          This file changed outside NoteBrowse while you were editing it.
        </span>
        <button
          type="button"
          className="border-line hover:bg-hover rounded-nb border px-2 py-1 text-[12px] nb-motion"
          onClick={() => void useTabs.getState().keepMine(vault.id, path)}
        >
          Keep mine
        </button>
        <button
          type="button"
          className="border-line hover:bg-hover rounded-nb border px-2 py-1 text-[12px] nb-motion"
          onClick={() => void useTabs.getState().reload(vault.id, path)}
        >
          Load theirs
        </button>
        <button
          type="button"
          aria-pressed={compare}
          className="border-line hover:bg-hover rounded-nb border px-2 py-1 text-[12px] nb-motion"
          onClick={() => setCompare((open) => !open)}
        >
          Compare
        </button>
      </div>
      {compare ? (
        <TextMergeView a={conflict.theirs} b={buffer.content} aLabel="Theirs" bLabel="Mine" />
      ) : null}
    </div>
  );
}
