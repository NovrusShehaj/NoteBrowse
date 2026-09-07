import { AlertTriangle } from 'lucide-react';

import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

/**
 * Shown when a file changed on disk while the buffer had unsaved edits.
 *
 * Neither version is thrown away without the user saying so: the banner offers
 * both, and does nothing until one is chosen.
 */
export function ConflictBanner({ path }: { path: string }): React.JSX.Element | null {
  const vault = useVault((s) => s.vault);
  const conflict = useTabs((s) => s.buffers[path]?.conflict);
  if (!conflict || !vault) return null;

  return (
    <div
      role="alert"
      className="border-line bg-warning-soft text-ink flex items-center gap-3 border-b px-3 py-2 text-[12px]"
    >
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
    </div>
  );
}
