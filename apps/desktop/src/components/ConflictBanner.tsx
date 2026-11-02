import { useState } from 'react';
import { TriangleAlert } from 'lucide-react';

import { Banner } from '@/components/ui/Banner';
import { Button } from '@/components/ui/Button';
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
      <Banner role="alert" className="flex-wrap">
        <TriangleAlert size={14} aria-hidden className="shrink-0" />
        <span className="flex-1">
          This file changed outside NoteBrowse while you were editing it.
        </span>
        <Button type="button" onClick={() => void useTabs.getState().keepMine(vault.id, path)}>
          Keep mine
        </Button>
        <Button type="button" onClick={() => void useTabs.getState().reload(vault.id, path)}>
          Load theirs
        </Button>
        <Button type="button" aria-pressed={compare} onClick={() => setCompare((open) => !open)}>
          Compare
        </Button>
      </Banner>
      {compare ? (
        <TextMergeView a={conflict.theirs} b={buffer.content} aLabel="Theirs" bLabel="Mine" />
      ) : null}
    </div>
  );
}
