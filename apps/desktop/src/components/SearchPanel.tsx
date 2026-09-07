import { useEffect, useState } from 'react';
import { Loader2, Search } from 'lucide-react';
import type { SearchHit } from '@notebrowse/shared-types';

import * as ipc from '@/ipc/commands';
import { describeError } from '@/ipc/error';
import { basename } from '@/lib/paths';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

/**
 * Full-text search over the vault.
 *
 * Queries are passed to the host verbatim; the index quotes every term before
 * it reaches FTS5, so a query full of punctuation is a search for punctuation
 * rather than a syntax error or an injected operator.
 */
export function SearchPanel(): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const [query, setQuery] = useState('');
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const trimmed = query.trim();
  // An empty box shows nothing without having to clear state first.
  const results = trimmed === '' ? [] : hits;

  useEffect(() => {
    if (!vault || query.trim() === '') return undefined;
    let cancelled = false;
    const timer = setTimeout(() => {
      setBusy(true);
      ipc
        .search(vault.id, query, 100)
        .then((results) => {
          if (cancelled) return;
          setHits(results);
          setError(null);
        })
        .catch((e: unknown) => !cancelled && setError(describeError(e)))
        .finally(() => !cancelled && setBusy(false));
    }, 150);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [vault, query]);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-line flex h-8 shrink-0 items-center gap-2 border-b px-2">
        <Search size={13} className="text-subtle" aria-hidden />
        <input
          type="search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search notes…   tag: path: ext:"
          aria-label="Search note contents"
          className="flex-1 bg-transparent text-[12px] outline-none"
        />
        {busy ? <Loader2 size={12} className="text-subtle animate-spin" aria-hidden /> : null}
      </div>

      {error ? (
        <p className="text-danger px-3 py-2 text-[12px]" role="alert">
          {error}
        </p>
      ) : null}

      <ul className="flex-1 overflow-auto py-1" aria-live="polite">
        {trimmed !== '' && results.length === 0 && !busy ? (
          <li className="text-subtle px-3 py-2 text-[12px]">No notes match.</li>
        ) : null}
        {results.map((hit, i) => (
          <li key={`${hit.path}:${i}`}>
            <button
              type="button"
              className="hover:bg-hover w-full px-3 py-1.5 text-left nb-motion"
              onClick={() => {
                if (!vault) return;
                void useTabs.getState().openFile(vault.id, hit.path, { pinned: true });
                void useVault.getState().expandTo(hit.path);
                useVault.getState().select(hit.path);
              }}
            >
              <span className="block truncate text-[12.5px]">
                {hit.title || basename(hit.path)}
              </span>
              <span className="text-subtle block truncate text-[11px]">{hit.path}</span>
              <span className="text-muted mt-0.5 block text-[11px]">
                {renderSnippet(hit.snippet)}
              </span>
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** SQLite marks matches with `<mark>`; render them as elements, never as HTML. */
function renderSnippet(snippet: string): React.ReactNode[] {
  return snippet.split(/(<mark>[\s\S]*?<\/mark>)/g).map((part, i) => {
    const match = /^<mark>([\s\S]*?)<\/mark>$/.exec(part);
    return match ? (
      <mark key={i} className="bg-warning-soft text-ink rounded-sm px-0.5">
        {match[1]}
      </mark>
    ) : (
      <span key={i}>{part}</span>
    );
  });
}
