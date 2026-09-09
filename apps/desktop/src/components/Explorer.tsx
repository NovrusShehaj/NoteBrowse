import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  ChevronDown,
  ChevronRight,
  Code2,
  FileText,
  FilePlus2,
  FolderPlus,
  Folder,
  FolderOpen,
  Palette,
  File as FileIcon,
} from 'lucide-react';
import type { DirEntryInfo } from '@notebrowse/shared-types';

import { ContextMenu, type MenuItem } from '@/components/ContextMenu';
import * as ipc from '@/ipc/commands';
import { describeError } from '@/ipc/error';
import { basename, dirname, joinRel } from '@/lib/paths';
import { toast } from '@/lib/toast';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

function iconFor(entry: DirEntryInfo, expanded: boolean): React.JSX.Element {
  switch (entry.kind) {
    case 'directory':
      return expanded ? (
        <FolderOpen size={14} className="text-subtle" aria-hidden />
      ) : (
        <Folder size={14} className="text-subtle" aria-hidden />
      );
    case 'markdown':
      return <FileText size={14} className="text-subtle" aria-hidden />;
    case 'html':
      return <Code2 size={14} className="text-subtle" aria-hidden />;
    case 'style_file':
      return <Palette size={14} className="text-accent" aria-hidden />;
    default:
      return <FileIcon size={14} className="text-subtle" aria-hidden />;
  }
}

export function Explorer(): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const dirs = useVault((s) => s.dirs);
  const expanded = useVault((s) => s.expanded);
  const selected = useVault((s) => s.selected);
  const showIgnored = useVault((s) => s.showIgnored);
  const [renaming, setRenaming] = useState<string | null>(null);
  const selectedRef = useRef<HTMLDivElement>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; items: MenuItem[] } | null>(null);
  const [indexRecents, setIndexRecents] = useState<string[]>([]);
  const sessionRecents = useTabs((s) => s.recentNotes);

  /** The visible tree, flattened, so keyboard navigation is a list walk. */
  const rows = useMemo(() => {
    const out: { entry: DirEntryInfo; depth: number }[] = [];
    const walk = (dir: string, depth: number): void => {
      for (const entry of dirs[dir] ?? []) {
        out.push({ entry, depth });
        if (entry.kind === 'directory' && expanded.has(entry.path)) {
          walk(entry.path, depth + 1);
        }
      }
    };
    walk('', 0);
    return out;
  }, [dirs, expanded]);

  useEffect(() => {
    if (!vault) return;
    void ipc
      .recentNotes(vault.id, 8)
      .then((rows) => setIndexRecents(rows.map((r) => r.path)))
      .catch(() => setIndexRecents([]));
  }, [vault, dirs]);

  const recents = useMemo(() => {
    const seen = new Set<string>();
    const out: string[] = [];
    for (const path of [...sessionRecents, ...indexRecents]) {
      if (seen.has(path)) continue;
      seen.add(path);
      out.push(path);
      if (out.length >= 8) break;
    }
    return out;
  }, [sessionRecents, indexRecents]);

  const openEntry = useCallback(
    (entry: DirEntryInfo, pinned: boolean) => {
      if (!vault) return;
      if (entry.kind === 'directory') {
        void useVault.getState().toggleDir(entry.path);
        return;
      }
      void useTabs.getState().openFile(vault.id, entry.path, { pinned });
    },
    [vault],
  );

  const newNote = useCallback(
    async (dir: string, kind: 'markdown' | 'html') => {
      if (!vault) return;
      try {
        const path = await ipc.createNote(vault.id, dir, kind);
        await useVault.getState().expandTo(path);
        await useVault.getState().refresh(dir);
        useVault.getState().select(path);
        await useTabs.getState().openFile(vault.id, path, { pinned: true });
        setRenaming(path);
      } catch (error) {
        toast.error(describeError(error));
      }
    },
    [vault],
  );

  const newFolder = useCallback(
    async (dir: string) => {
      if (!vault) return;
      try {
        const path = await ipc.createFolder(vault.id, joinRel(dir, 'New folder'));
        await useVault.getState().refresh(dir);
        setRenaming(path);
      } catch (error) {
        toast.error(describeError(error));
      }
    },
    [vault],
  );

  const rename = useCallback(
    async (from: string, name: string) => {
      setRenaming(null);
      const trimmed = name.trim();
      if (!vault || trimmed === '' || trimmed === basename(from)) return;
      const to = joinRel(dirname(from), trimmed);
      try {
        // Renaming breaks every link to the note, so ask before doing it
        // rather than reporting the damage afterwards.
        const preview = await ipc.renamePreview(vault.id, from).catch(() => null);
        const updateLinks =
          !!preview &&
          preview.links > 0 &&
          window.confirm(
            `${preview.links} link${preview.links === 1 ? '' : 's'} in ${preview.files.length} ` +
              `note${preview.files.length === 1 ? '' : 's'} point to ${basename(from)}.\n\n` +
              'Update them to point at the new name?',
          );

        const result = await ipc.renamePath(vault.id, from, to, updateLinks);
        useTabs.getState().renamed(from, result.path);
        await useVault.getState().refresh(dirname(from));
        useVault.getState().select(result.path);
        if (result.linksUpdated > 0) {
          toast.success(
            `Updated ${result.linksUpdated} link${result.linksUpdated === 1 ? '' : 's'} in ` +
              `${result.filesUpdated} note${result.filesUpdated === 1 ? '' : 's'}.`,
          );
        }
        for (const failure of result.failures) toast.warning(failure);
      } catch (error) {
        toast.error(describeError(error));
      }
    },
    [vault],
  );

  const remove = useCallback(
    async (path: string) => {
      if (!vault) return;
      try {
        const outcome = await ipc.deletePath(vault.id, path);
        useTabs.getState().closeTab(path);
        await useVault.getState().refresh(dirname(path));
        if (outcome.kind === 'app_trash') {
          const token = outcome.token;
          toast.action('info', `${basename(path)} moved to NoteBrowse's trash.`, 'Undo', () => {
            void ipc
              .restoreFromTrash(vault.id, token)
              .then(() => useVault.getState().refresh(dirname(path)))
              .catch((error: unknown) => toast.error(describeError(error)));
          });
        } else {
          toast.info(`${basename(path)} moved to the trash.`);
        }
      } catch (error) {
        toast.error(describeError(error));
      }
    },
    [vault],
  );

  const move = useCallback(
    async (from: string, toDir: string) => {
      if (!vault || from === '') return;
      const to = joinRel(toDir, basename(from));
      if (to === from) return;
      try {
        // A drag between folders is a move, not a rename the user typed, so it
        // keeps links working without a prompt.
        const result = await ipc.renamePath(vault.id, from, to, true);
        useTabs.getState().renamed(from, result.path);
        await useVault.getState().refresh(dirname(from));
        await useVault.getState().refresh(toDir);
        if (result.linksUpdated > 0) {
          toast.info(`Updated ${result.linksUpdated} link${result.linksUpdated === 1 ? '' : 's'}.`);
        }
      } catch (error) {
        toast.error(describeError(error));
      }
    },
    [vault],
  );

  const contextItems = useCallback(
    (entry: DirEntryInfo | null): MenuItem[] => {
      const dir = entry ? (entry.kind === 'directory' ? entry.path : dirname(entry.path)) : '';
      const items: MenuItem[] = [
        { label: 'New note', run: () => void newNote(dir, 'markdown') },
        { label: 'New HTML note', run: () => void newNote(dir, 'html') },
        { label: 'New folder', run: () => void newFolder(dir) },
      ];
      if (entry) {
        items.push(
          { label: 'Rename', separatorBefore: true, run: () => setRenaming(entry.path) },
          { label: 'Move to trash', danger: true, run: () => void remove(entry.path) },
        );
      }
      return items;
    },
    [newFolder, newNote, remove],
  );

  useEffect(() => {
    if (selected && renaming === null) selectedRef.current?.focus();
  }, [selected, renaming]);

  function onKeyDown(event: React.KeyboardEvent<HTMLDivElement>): void {
    const index = rows.findIndex((r) => r.entry.path === selected);
    const current = rows[index];
    switch (event.key) {
      case 'ArrowDown': {
        event.preventDefault();
        const next = rows[Math.min(index + 1, rows.length - 1)] ?? rows[0];
        if (next) useVault.getState().select(next.entry.path);
        break;
      }
      case 'ArrowUp': {
        event.preventDefault();
        const prev = rows[Math.max(index - 1, 0)];
        if (prev) useVault.getState().select(prev.entry.path);
        break;
      }
      case 'ArrowRight':
        if (current?.entry.kind === 'directory' && !expanded.has(current.entry.path)) {
          event.preventDefault();
          void useVault.getState().toggleDir(current.entry.path);
        }
        break;
      case 'ArrowLeft':
        if (current) {
          event.preventDefault();
          if (current.entry.kind === 'directory' && expanded.has(current.entry.path)) {
            void useVault.getState().toggleDir(current.entry.path);
          } else {
            const parent = dirname(current.entry.path);
            if (parent) useVault.getState().select(parent);
          }
        }
        break;
      case 'Enter':
        if (current) {
          event.preventDefault();
          openEntry(current.entry, true);
        }
        break;
      case 'F2':
        if (current) {
          event.preventDefault();
          setRenaming(current.entry.path);
        }
        break;
      case 'Delete':
      case 'Backspace':
        if (current && (event.metaKey || event.key === 'Delete')) {
          event.preventDefault();
          void remove(current.entry.path);
        }
        break;
    }
  }

  return (
    <>
      <div className="border-line flex h-8 shrink-0 items-center justify-between border-b px-2">
        <span className="text-subtle text-[11px] font-medium uppercase tracking-wide">
          Explorer
        </span>
        <div className="flex items-center gap-0.5">
          <button
            type="button"
            aria-label="New note"
            title="New note"
            className="hover:bg-hover text-muted rounded p-1 nb-motion"
            onClick={() => void newNote(selected ? dirOf(selected, dirs) : '', 'markdown')}
          >
            <FilePlus2 size={14} aria-hidden />
          </button>
          <button
            type="button"
            aria-label="New folder"
            title="New folder"
            className="hover:bg-hover text-muted rounded p-1 nb-motion"
            onClick={() => void newFolder(selected ? dirOf(selected, dirs) : '')}
          >
            <FolderPlus size={14} aria-hidden />
          </button>
        </div>
      </div>

      {recents.length > 0 ? (
        <nav aria-label="Recent notes" className="border-line shrink-0 border-b px-2 py-1">
          <p className="text-subtle px-1 pb-1 text-[10px] font-medium uppercase tracking-wide">
            Recent notes
          </p>
          {recents.map((path) => (
            <button
              key={path}
              type="button"
              className="hover:bg-hover rounded-nb flex w-full items-center gap-1.5 px-1 py-0.5 text-left text-[12px] nb-motion"
              onClick={() => {
                if (!vault) return;
                void useTabs.getState().openFile(vault.id, path, { pinned: true });
              }}
            >
              <FileText size={12} className="text-subtle shrink-0" aria-hidden />
              <span className="truncate">{basename(path)}</span>
            </button>
          ))}
        </nav>
      ) : null}

      {/* The tree owns a tab stop; arrow keys then move a roving focus between
          rows, which is the ARIA tree pattern. Recent notes sit above this
          tree so they are not illegal children of role="tree". */}
      <div
        role="tree"
        aria-label="Vault files"
        tabIndex={rows.length === 0 ? 0 : -1}
        onFocus={(e) => {
          if (e.target === e.currentTarget && !selected && rows[0]) {
            useVault.getState().select(rows[0].entry.path);
          }
        }}
        onKeyDown={(e) => {
          if (e.target === e.currentTarget) onKeyDown(e);
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          setMenu({ x: e.clientX, y: e.clientY, items: contextItems(null) });
        }}
        className="flex-1 overflow-auto py-1 outline-none"
      >
        {rows.length === 0 ? (
          <p className="text-subtle px-3 py-2 text-[12px]">
            This vault has no notes yet. Create one with the button above.
          </p>
        ) : null}
        {rows.map(({ entry, depth }) => {
          const isOpen = expanded.has(entry.path);
          const isSelected = selected === entry.path;
          return (
            <div
              key={entry.path}
              role="treeitem"
              tabIndex={
                isSelected || (!selected && depth === 0 && rows[0]?.entry.path === entry.path)
                  ? 0
                  : -1
              }
              ref={isSelected ? selectedRef : undefined}
              onKeyDown={onKeyDown}
              aria-selected={isSelected}
              aria-expanded={entry.kind === 'directory' ? isOpen : undefined}
              aria-level={depth + 1}
              draggable
              onDragStart={(e) => e.dataTransfer.setData('text/nb-path', entry.path)}
              onDragOver={(e) => {
                if (entry.kind === 'directory') e.preventDefault();
              }}
              onDrop={(e) => {
                const from = e.dataTransfer.getData('text/nb-path');
                if (from && entry.kind === 'directory') {
                  e.preventDefault();
                  void move(from, entry.path);
                }
              }}
              onContextMenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                useVault.getState().select(entry.path);
                setMenu({ x: e.clientX, y: e.clientY, items: contextItems(entry) });
              }}
              onClick={() => {
                useVault.getState().select(entry.path);
                openEntry(entry, false);
              }}
              onDoubleClick={() => openEntry(entry, true)}
              style={{ paddingLeft: `${depth * 12 + 8}px` }}
              className={`flex h-[26px] cursor-default items-center gap-1.5 pr-2 text-[12.5px] nb-motion ${
                isSelected ? 'bg-selected' : 'hover:bg-hover'
              } ${entry.ignored ? 'opacity-50' : ''}`}
            >
              {entry.kind === 'directory' ? (
                isOpen ? (
                  <ChevronDown size={12} className="text-subtle shrink-0" aria-hidden />
                ) : (
                  <ChevronRight size={12} className="text-subtle shrink-0" aria-hidden />
                )
              ) : (
                <span className="w-3 shrink-0" />
              )}
              {iconFor(entry, isOpen)}
              {renaming === entry.path ? (
                <input
                  ref={(el) => el?.focus()}
                  defaultValue={entry.name}
                  aria-label={`Rename ${entry.name}`}
                  className="border-accent bg-raised min-w-0 flex-1 rounded border px-1 text-[12.5px] outline-none"
                  onClick={(e) => e.stopPropagation()}
                  onBlur={(e) => void rename(entry.path, e.target.value)}
                  onKeyDown={(e) => {
                    e.stopPropagation();
                    if (e.key === 'Enter') void rename(entry.path, e.currentTarget.value);
                    if (e.key === 'Escape') setRenaming(null);
                  }}
                />
              ) : (
                <span className="truncate">{entry.name}</span>
              )}
            </div>
          );
        })}
      </div>

      <label className="border-line text-subtle flex shrink-0 items-center gap-2 border-t px-3 py-1.5 text-[11px]">
        <input
          type="checkbox"
          checked={showIgnored}
          onChange={(e) => void useVault.getState().setShowIgnored(e.target.checked)}
        />
        Show ignored files
      </label>

      {menu ? (
        <ContextMenu x={menu.x} y={menu.y} items={menu.items} onClose={() => setMenu(null)} />
      ) : null}
    </>
  );
}

/** The folder a new item should go in, given what is selected. */
function dirOf(path: string, dirs: Record<string, DirEntryInfo[]>): string {
  const parent = dirname(path);
  const entry = (dirs[parent] ?? []).find((e) => e.path === path);
  return entry?.kind === 'directory' ? path : parent;
}
