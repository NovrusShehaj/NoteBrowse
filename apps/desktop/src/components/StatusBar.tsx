import { useEffect, useState } from 'react';
import { onIndexProgress } from '@/ipc/events';
import { indexState } from '@/ipc/commands';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

export function StatusBar(): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const activePath = useTabs((s) => s.activePath);
  const buffer = useTabs((s) => (s.activePath ? s.buffers[s.activePath] : undefined));

  const vaultId = vault?.id;
  const [indexing, setIndexing] = useState(false);
  useEffect(() => {
    if (!vaultId) return;
    let disposed = false;
    let received = false;
    let stop: (() => void) | undefined;
    void onIndexProgress((event) => {
      if (!disposed && event.vaultId === vaultId) {
        received = true;
        setIndexing(!event.complete);
      }
    })
      .then((unlisten) => {
        if (disposed) unlisten();
        else stop = unlisten;
        return indexState(vaultId);
      })
      .then((state) => {
        if (!disposed && !received) setIndexing(!state.ready);
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      stop?.();
    };
  }, [vaultId]);

  const dirty = !!buffer && buffer.content !== buffer.saved;
  const lines = buffer ? buffer.content.split('\n').length : 0;

  return (
    <footer className="border-line bg-raised text-subtle flex h-6 shrink-0 items-center gap-4 px-3 text-micro">
      <span className="shrink-0">{vault ? `${vault.fileCount} files` : ''}</span>
      <span role="status" className="shrink-0">
        {indexing ? 'Indexing…' : ''}
      </span>
      {activePath ? (
        <>
          <span className="truncate">{activePath}</span>
          <span>{lines === 1 ? '1 line' : `${lines} lines`}</span>
          <span>{buffer?.lineEnding === 'crlf' ? 'CRLF' : 'LF'}</span>
          {buffer?.readOnly ? <span className="text-warning">read-only</span> : null}
          <span aria-live="polite">
            {buffer?.saving ? 'Saving…' : dirty ? 'Unsaved changes' : 'Saved'}
          </span>
        </>
      ) : null}
      {vault?.lazy ? <span className="ml-auto">Large vault: folders load on demand</span> : null}
    </footer>
  );
}
