import { useCallback, useEffect, useId, useMemo, useState } from 'react';
import * as Dialog from '@radix-ui/react-dialog';
import { FileText, Hash, Search, Terminal } from 'lucide-react';
import type { QuickOpenHit, SearchHit } from '@notebrowse/shared-types';

import * as ipc from '@/ipc/commands';
import { formatBinding, useCommands } from '@/lib/commands';
import { basename } from '@/lib/paths';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

type Mode = 'files' | 'commands' | 'search';

interface Props {
  open: boolean;
  initialMode: Mode;
  onOpenChange: (open: boolean) => void;
}

const PREFIXES: Record<string, Mode> = { '>': 'commands', '?': 'search' };

/**
 * One palette, three modes.
 *
 * Typing a prefix switches mode — `>` for commands, `?` for full-text search —
 * which keeps a single keyboard entry point instead of three overlapping
 * dialogs. Results are keyboard-first: arrows move, Enter opens, Escape closes.
 */
export function CommandPalette({ open, initialMode, onOpenChange }: Props): React.JSX.Element {
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-black/25" />
        <Dialog.Content
          aria-label="Command palette"
          className="border-line bg-raised fixed left-1/2 top-24 z-50 w-[min(640px,92vw)] -translate-x-1/2 rounded-nb-lg border shadow-lg"
        >
          {/* Remounted per opening, so the query and selection always start
              from the mode the caller asked for. */}
          <PaletteBody initialMode={initialMode} onOpenChange={onOpenChange} />
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function PaletteBody({
  initialMode,
  onOpenChange,
}: {
  initialMode: Mode;
  onOpenChange: (open: boolean) => void;
}): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const commands = useCommands((s) => s.commands);
  const bindingFor = useCommands((s) => s.bindingFor);
  const [query, setQuery] = useState(
    initialMode === 'commands' ? '>' : initialMode === 'search' ? '?' : '',
  );
  const [files, setFiles] = useState<QuickOpenHit[]>([]);
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [active, setActive] = useState(0);
  const listId = useId();

  const mode: Mode = PREFIXES[query.slice(0, 1)] ?? initialMode;
  const term = mode === initialMode ? query : query.slice(1);

  useEffect(() => {
    if (!vault) return undefined;
    let cancelled = false;
    const timer = setTimeout(() => {
      if (mode === 'search') {
        void ipc
          .search(vault.id, term, 40)
          .then((r) => !cancelled && setHits(r))
          .catch(() => undefined);
      } else if (mode === 'files') {
        void ipc
          .quickOpen(vault.id, term, 40)
          .then((r) => !cancelled && setFiles(r))
          .catch(() => undefined);
      }
    }, 80);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [vault, mode, term]);

  const commandResults = useMemo(() => {
    const needle = term.trim().toLowerCase();
    return Object.values(commands)
      .filter((c) => !needle || `${c.category} ${c.title}`.toLowerCase().includes(needle))
      .sort((a, b) => a.category.localeCompare(b.category) || a.title.localeCompare(b.title));
  }, [commands, term]);

  const count =
    mode === 'commands' ? commandResults.length : mode === 'search' ? hits.length : files.length;

  const choose = useCallback(
    (index: number) => {
      if (!vault) return;
      if (mode === 'commands') {
        const command = commandResults[index];
        if (command) {
          onOpenChange(false);
          useCommands.getState().run(command.id);
        }
        return;
      }
      const path = mode === 'search' ? hits[index]?.path : files[index]?.path;
      if (!path) return;
      onOpenChange(false);
      void useTabs.getState().openFile(vault.id, path, { pinned: true });
      void useVault.getState().expandTo(path);
      useVault.getState().select(path);
    },
    [commandResults, files, hits, mode, onOpenChange, vault],
  );

  function onKeyDown(event: React.KeyboardEvent<HTMLInputElement>): void {
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      setActive((a) => (count === 0 ? 0 : (a + 1) % count));
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      setActive((a) => (count === 0 ? 0 : (a - 1 + count) % count));
    } else if (event.key === 'Enter') {
      event.preventDefault();
      choose(active);
    }
  }

  return (
    <>
      <Dialog.Title className="sr-only">
        {mode === 'commands' ? 'Run a command' : mode === 'search' ? 'Search notes' : 'Open a note'}
      </Dialog.Title>
      <div className="border-line flex items-center gap-2 border-b px-3">
        {mode === 'commands' ? (
          <Terminal size={15} className="text-subtle" aria-hidden />
        ) : mode === 'search' ? (
          <Search size={15} className="text-subtle" aria-hidden />
        ) : (
          <FileText size={15} className="text-subtle" aria-hidden />
        )}
        <input
          ref={(el) => el?.focus()}
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setActive(0);
          }}
          onKeyDown={onKeyDown}
          role="combobox"
          aria-expanded
          aria-controls={listId}
          aria-activedescendant={count > 0 ? `${listId}-${active}` : undefined}
          aria-label={
            mode === 'commands'
              ? 'Run a command'
              : mode === 'search'
                ? 'Search note contents'
                : 'Open a note by name'
          }
          placeholder={
            mode === 'commands'
              ? 'Run a command…'
              : mode === 'search'
                ? 'Search note contents…'
                : 'Open a note…   (> commands, ? search)'
          }
          className="flex-1 bg-transparent py-3 text-[14px] outline-none"
        />
      </div>

      {/* Outside the listbox on purpose: `role="listbox"` replaces the <ul>'s
          list role, so a plain <li> inside it is an orphaned list item and a
          listbox child that is not an option. The empty state is neither. */}
      {count === 0 ? (
        <p className="text-muted px-3 py-2 text-[12px]" role="status">
          No matches.
        </p>
      ) : null}

      <ul id={listId} role="listbox" className="max-h-80 overflow-auto py-1">
        {mode === 'commands'
          ? commandResults.map((command, i) => (
              /* eslint-disable-next-line jsx-a11y/click-events-have-key-events -- keyboard handling belongs on the combobox input in the ARIA listbox pattern; these are pointer affordances */
              <li
                key={command.id}
                id={`${listId}-${i}`}
                role="option"
                aria-selected={i === active}
                onMouseEnter={() => setActive(i)}
                onClick={() => choose(i)}
                className={`flex cursor-default items-center gap-2 px-3 py-1.5 text-[12.5px] ${
                  i === active ? 'bg-selected' : ''
                }`}
              >
                <span className="text-subtle w-24 shrink-0 truncate text-[11px]">
                  {command.category}
                </span>
                <span className="flex-1 truncate">{command.title}</span>
                {bindingFor(command.id) ? (
                  <kbd className="text-subtle font-mono text-[11px]">
                    {formatBinding(bindingFor(command.id) ?? '')}
                  </kbd>
                ) : null}
              </li>
            ))
          : mode === 'search'
            ? hits.map((hit, i) => (
                /* eslint-disable-next-line jsx-a11y/click-events-have-key-events -- see above */
                <li
                  key={`${hit.path}:${i}`}
                  id={`${listId}-${i}`}
                  role="option"
                  aria-selected={i === active}
                  onMouseEnter={() => setActive(i)}
                  onClick={() => choose(i)}
                  className={`cursor-default px-3 py-1.5 ${i === active ? 'bg-selected' : ''}`}
                >
                  <div className="flex items-baseline gap-2">
                    <span className="truncate text-[12.5px]">
                      {hit.title || basename(hit.path)}
                    </span>
                    <span className="text-subtle truncate text-[11px]">{hit.path}</span>
                  </div>
                  {/* The snippet comes from SQLite with <mark> around the
                          match. It is rendered as text, with the marks turned
                          into elements here rather than by injecting HTML. */}
                  <p className="text-muted text-[11px]">{renderSnippet(hit.snippet)}</p>
                </li>
              ))
            : files.map((hit, i) => (
                /* eslint-disable-next-line jsx-a11y/click-events-have-key-events -- see above */
                <li
                  key={hit.path}
                  id={`${listId}-${i}`}
                  role="option"
                  aria-selected={i === active}
                  onMouseEnter={() => setActive(i)}
                  onClick={() => choose(i)}
                  className={`flex cursor-default items-baseline gap-2 px-3 py-1.5 ${
                    i === active ? 'bg-selected' : ''
                  }`}
                >
                  {hit.kind === 'html' ? (
                    <Hash size={12} className="text-subtle" aria-hidden />
                  ) : (
                    <FileText size={12} className="text-subtle" aria-hidden />
                  )}
                  <span className="truncate text-[12.5px]">{hit.title || basename(hit.path)}</span>
                  <span className="text-subtle flex-1 truncate text-right text-[11px]">
                    {hit.path}
                  </span>
                </li>
              ))}
      </ul>
    </>
  );
}

/**
 * Turn SQLite's `<mark>`-delimited snippet into elements.
 *
 * Deliberately not `dangerouslySetInnerHTML`: the surrounding text is note
 * content, and note content never becomes markup in the application document.
 */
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
