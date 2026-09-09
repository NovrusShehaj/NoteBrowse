import { useCallback } from 'react';
import { ChevronDown } from 'lucide-react';

import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

/**
 * A slim header carrying the vault name. It is also the window drag region, so
 * the app keeps a native feel without the platform title bar.
 */
export function TitleBar({ onSettings }: { onSettings: () => void }): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const close = useVault((s) => s.close);
  const resetTabs = useTabs((s) => s.reset);

  const closeVault = useCallback(() => {
    resetTabs();
    void close();
  }, [close, resetTabs]);

  return (
    <header className="border-line bg-raised flex h-9 shrink-0 items-center justify-center border-b px-3">
      <div data-tauri-drag-region className="flex-1 self-stretch" />
      <button
        type="button"
        onClick={closeVault}
        title={vault?.path}
        className="hover:bg-hover text-muted flex items-center gap-1 rounded-nb px-2 py-0.5 text-[12px] nb-motion"
      >
        {vault?.name ?? 'NoteBrowse'}
        <ChevronDown size={12} aria-hidden />
      </button>
      <div data-tauri-drag-region className="flex-1 self-stretch" />
      <button
        type="button"
        aria-label="Settings"
        onClick={onSettings}
        className="text-muted hover:bg-hover rounded-nb px-2 py-1 text-xs"
      >
        Settings
      </button>
    </header>
  );
}
