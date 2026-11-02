import { Pin, X } from 'lucide-react';

import { basename } from '@/lib/paths';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

export function TabBar(): React.JSX.Element | null {
  const tabs = useTabs((s) => s.tabs);
  const activePath = useTabs((s) => s.activePath);
  const buffers = useTabs((s) => s.buffers);
  const vault = useVault((s) => s.vault);

  if (tabs.length === 0) return null;

  return (
    <div
      role="tablist"
      aria-label="Open notes"
      className="border-line bg-sunken flex h-9 shrink-0 items-stretch overflow-x-auto"
    >
      {tabs.map((tab) => {
        const buffer = buffers[tab.path];
        const dirty = !!buffer && buffer.content !== buffer.saved;
        const active = tab.path === activePath;
        return (
          <div
            key={tab.path}
            role="tab"
            aria-selected={active}
            tabIndex={active ? 0 : -1}
            aria-label={`${basename(tab.path)} — ${tab.pinned ? 'Pinned' : 'Preview — double-click to pin'}`}
            title={`${tab.path} — ${tab.pinned ? 'Pinned' : 'Preview — double-click to pin'}`}
            onClick={() => useTabs.getState().activate(tab.path)}
            onDoubleClick={() => useTabs.getState().pin(tab.path)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') useTabs.getState().activate(tab.path);
            }}
            onAuxClick={(e) => {
              if (e.button === 1) useTabs.getState().closeTab(tab.path);
            }}
            className={`border-line group flex min-w-32 max-w-56 cursor-default items-center gap-2 px-3 text-ui nb-motion ${
              active ? 'bg-bg text-ink' : 'text-muted hover:bg-hover'
            }`}
          >
            <Pin
              size={12}
              aria-hidden
              className={tab.pinned ? 'shrink-0 text-subtle' : 'shrink-0 text-muted rotate-45'}
            />
            <span className={`truncate ${tab.pinned ? '' : 'italic'}`}>{basename(tab.path)}</span>
            <button
              type="button"
              aria-label={`Close ${basename(tab.path)}${dirty ? ' (unsaved changes)' : ''}`}
              className="text-subtle hover:text-ink shrink-0 rounded-nb p-0.5"
              onClick={(e) => {
                e.stopPropagation();
                const state = useTabs.getState();
                if (dirty && vault) void state.save(vault.id, tab.path);
                state.closeTab(tab.path);
              }}
            >
              {dirty ? (
                <span
                  aria-hidden
                  className="bg-accent block h-2 w-2 rounded-full group-hover:hidden"
                />
              ) : null}
              <X size={14} aria-hidden className={dirty ? 'hidden group-hover:block' : ''} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
