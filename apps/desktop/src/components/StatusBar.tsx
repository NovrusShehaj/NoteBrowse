import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

export function StatusBar(): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const activePath = useTabs((s) => s.activePath);
  const buffer = useTabs((s) => (s.activePath ? s.buffers[s.activePath] : undefined));

  const dirty = !!buffer && buffer.content !== buffer.saved;
  const lines = buffer ? buffer.content.split('\n').length : 0;

  return (
    <footer className="border-line bg-raised text-subtle flex h-6 shrink-0 items-center gap-4 border-t px-3 text-[11px]">
      <span>{vault ? `${vault.fileCount} files` : ''}</span>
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
