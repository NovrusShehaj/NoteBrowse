import { useState } from 'react';
import * as Menu from '@radix-ui/react-dropdown-menu';
import { ChevronDown } from 'lucide-react';
import type { RecentVault } from '@notebrowse/shared-types';

import { Button } from '@/components/ui/Button';
import * as ipc from '@/ipc/commands';
import { describeError } from '@/ipc/error';
import { toast } from '@/lib/toast';
import { useAgent } from '@/stores/agent';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

/** Slim vault switcher beneath the native window chrome. */
export function TitleBar({ onSettings }: { onSettings: () => void }): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const [recents, setRecents] = useState<RecentVault[]>([]);
  const [busy, setBusy] = useState(false);

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    try {
      await action();
    } catch (error) {
      toast.error(describeError(error));
    } finally {
      setBusy(false);
    }
  };
  const switchVault = async (path: string) => {
    if (path === vault?.path) return;
    // Flush existing buffers before handing the host to a different vault.
    if (vault) {
      for (const tab of useTabs.getState().tabs) {
        await useTabs.getState().save(vault.id, tab.path);
        const buffer = useTabs.getState().buffers[tab.path];
        if (buffer && buffer.content !== buffer.saved) return;
      }
    }
    const previousTabs = useTabs.getState();
    useTabs.getState().reset();
    // Permissions and proposals belong to the previous vault, never the next one.
    useAgent.getState().reset();
    useAgent.getState().setMode('ask_before_edits');
    try {
      await useVault.getState().open(path, false);
    } catch (error) {
      if (useVault.getState().vault?.id === vault?.id) useTabs.setState(previousTabs);
      throw error;
    }
  };
  const item =
    'nb-focus cursor-default rounded-nb px-2 py-1.5 text-ui data-[highlighted]:bg-hover data-[disabled]:opacity-50';
  return (
    <header className="bg-raised flex h-9 shrink-0 items-center justify-center px-3">
      <div data-tauri-drag-region className="flex-1 self-stretch" />
      <Menu.Root
        onOpenChange={(open) => {
          if (open)
            void ipc
              .recentVaults()
              .then(setRecents)
              .catch(() => setRecents([]));
        }}
      >
        <Menu.Trigger asChild>
          <Button variant="ghost" disabled={busy} title={vault?.path}>
            {vault?.name ?? 'NoteBrowse'}
            <ChevronDown size={12} aria-hidden />
          </Button>
        </Menu.Trigger>
        <Menu.Portal>
          <Menu.Content
            aria-label="Vault menu"
            aria-labelledby={undefined}
            sideOffset={4}
            className="z-dialog min-w-56 max-w-[92vw] rounded-nb-lg border border-line bg-raised p-1 text-ink shadow-nb-md"
          >
            <Menu.Label className="px-2 py-1 text-micro text-subtle">Recent vaults</Menu.Label>
            {recents.map((recent) => (
              <Menu.Item
                key={recent.id}
                disabled={!recent.exists || busy}
                className={item}
                onSelect={() => void run(() => switchVault(recent.path))}
              >
                {recent.name}
                {recent.path === vault?.path ? ' ✓' : ''}
              </Menu.Item>
            ))}
            <Menu.Separator className="my-1 h-px bg-line" />
            <Menu.Item
              className={item}
              disabled={busy}
              onSelect={() =>
                void run(async () => {
                  const path = await ipc.pickFolder(false);
                  if (path) await switchVault(path);
                })
              }
            >
              Open folder…
            </Menu.Item>
            <Menu.Item
              className={`${item} text-danger`}
              disabled={busy}
              onSelect={() =>
                void run(async () => {
                  useTabs.getState().reset();
                  await useVault.getState().close();
                })
              }
            >
              Close vault
            </Menu.Item>
          </Menu.Content>
        </Menu.Portal>
      </Menu.Root>
      <div data-tauri-drag-region className="flex-1 self-stretch" />
      <Button variant="ghost" aria-label="Settings" onClick={onSettings}>
        Settings
      </Button>
    </header>
  );
}
