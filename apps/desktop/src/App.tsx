import { useEffect, useState } from 'react';

import { Onboarding } from '@/components/Onboarding';
import { Toaster } from '@/components/Toaster';
import { Workspace } from '@/components/Workspace';
import { logToHost } from '@/ipc/commands';
import { onVaultChanged } from '@/ipc/events';
import { describeError } from '@/ipc/error';
import { dirname } from '@/lib/paths';
import { toast } from '@/lib/toast';
import { useSettings } from '@/stores/settings';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

export function App(): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const loadSettings = useSettings((s) => s.load);
  const settingsLoaded = useSettings((s) => s.loaded);
  const [fatal, setFatal] = useState<string | null>(null);

  useEffect(() => {
    // A single line in the host log confirming the webview loaded and IPC works.
    // Only recorded in development builds; the host discards it otherwise.
    logToHost('info', 'NoteBrowse UI ready');
  }, []);

  useEffect(() => {
    loadSettings().catch((error: unknown) => {
      // Settings are a convenience; failing to read them must not stop the app.
      toast.warning(describeError(error));
      useSettings.setState({ loaded: true });
    });
  }, [loadSettings]);

  // Watcher events: the vault tree and any open buffer both react to them.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onVaultChanged((event) => {
      const current = useVault.getState().vault;
      if (!current || current.id !== event.vaultId) return;
      void useVault.getState().applyChanges(event.changes);

      const tabs = useTabs.getState();
      for (const change of event.changes) {
        switch (change.kind) {
          case 'modified':
            if (tabs.buffers[change.path]) {
              void tabs.externalChange(current.id, change.path);
            }
            break;
          case 'removed':
            if (tabs.buffers[change.path]) tabs.externalRemoval(change.path);
            break;
          case 'renamed':
            if (tabs.buffers[change.from]) tabs.renamed(change.from, change.to);
            break;
          case 'created':
            if (!change.isDir) void useVault.getState().refresh(dirname(change.path));
            break;
        }
      }
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch((error: unknown) => {
        setFatal(
          `NoteBrowse could not subscribe to file changes: ${describeError(error)}. ` +
            'Edits made outside the app will not be noticed.',
        );
      });
    return () => unlisten?.();
  }, []);

  if (!settingsLoaded) {
    return (
      <div className="flex h-full items-center justify-center text-subtle" role="status">
        Starting NoteBrowse…
      </div>
    );
  }

  return (
    <>
      {fatal ? (
        <div
          role="alert"
          className="bg-warning-soft text-ink px-4 py-2 text-[12px] border-b border-line"
        >
          {fatal}
        </div>
      ) : null}
      {vault ? <Workspace /> : <Onboarding />}
      <Toaster />
    </>
  );
}
