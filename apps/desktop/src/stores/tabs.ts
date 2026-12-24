/**
 * Tabs and editor buffers.
 *
 * The rules that matter here are about not losing work:
 *
 * - A buffer remembers the `FileVersion` it was loaded from, and every save
 *   sends it. If the file changed underneath, the host refuses and the UI shows
 *   a conflict banner instead of overwriting.
 * - Dirty buffers are written to a draft file in the app data directory every
 *   few seconds, so a crash costs seconds of typing rather than a session.
 * - An external change to a *clean* buffer reloads it silently; to a *dirty*
 *   one it raises the banner. Reloading over unsaved work is never automatic.
 */
import { create } from 'zustand';
import type { FileVersion, LineEnding, TextFile } from '@notebrowse/shared-types';

import * as ipc from '@/ipc/commands';
import { NbError, describeError } from '@/ipc/error';
import { extOf, isEditable } from '@/lib/paths';
import { toast } from '@/lib/toast';
import { useSettings } from './settings';

export type ViewMode = 'source' | 'preview' | 'split';

export interface Buffer {
  path: string;
  /** What the editor shows. */
  content: string;
  /** What is believed to be on disk. */
  saved: string;
  version: FileVersion | null;
  lineEnding: LineEnding;
  bom: boolean;
  /** Non-UTF-8 files load lossily and cannot be saved. */
  readOnly: boolean;
  loading: boolean;
  error: string | null;
  /** Set when the file changed on disk while this buffer had unsaved edits. */
  conflict: { theirs: string; theirVersion: FileVersion } | null;
  saving: boolean;
  /** True when this buffer was filled from a crash-recovery draft. */
  recoveredDraft: boolean;
}

export interface Tab {
  path: string;
  /** Preview tabs are replaced by the next single click; pinned ones are not. */
  pinned: boolean;
}

/** What the user has highlighted, if anything. */
export interface Selection {
  path: string;
  startLine: number;
  endLine: number;
  text: string;
}

interface TabsStore {
  tabs: Tab[];
  activePath: string | null;
  buffers: Record<string, Buffer>;
  viewModes: Record<string, ViewMode>;
  /**
   * The live selection in the editor. Deliberately not persisted: it is a
   * property of what the user is doing right now, and the agent reads it only
   * through `get_open_note_context`.
   */
  selection: Selection | null;
  setSelection: (selection: Selection | null) => void;

  openFile: (vaultId: string, path: string, options?: { pinned?: boolean }) => Promise<void>;
  activate: (path: string) => void;
  closeTab: (path: string) => void;
  closeOthers: (path: string) => void;
  pin: (path: string) => void;
  setContent: (vaultId: string, path: string, content: string) => void;
  toggleTask: (vaultId: string, path: string, line: number, checked: boolean) => Promise<void>;
  save: (vaultId: string, path: string, options?: { force?: boolean }) => Promise<void>;
  reload: (vaultId: string, path: string) => Promise<void>;
  keepMine: (vaultId: string, path: string) => Promise<void>;
  externalChange: (vaultId: string, path: string) => Promise<void>;
  externalRemoval: (path: string) => void;
  renamed: (from: string, to: string) => void;
  setViewMode: (path: string, mode: ViewMode) => void;
  viewModeFor: (path: string) => ViewMode;
  isDirty: (path: string) => boolean;
  anyDirty: () => boolean;
  restore: (vaultId: string, paths: string[], activePath: string | null) => Promise<void>;
  restoreDraft: (vaultId: string, path: string, content: string) => Promise<void>;
  saveAs: (vaultId: string, path: string) => Promise<void>;
  recentNotes: string[];
  touchRecent: (path: string) => void;
  reset: () => void;
}

const autosaveTimers = new Map<string, ReturnType<typeof setTimeout>>();
const draftTimers = new Map<string, ReturnType<typeof setTimeout>>();
const DRAFT_INTERVAL_MS = 5000;

/**
 * Toggle the `[ ]`/`[x]` marker on a Markdown task-list line, preserving
 * indentation and bullet character. Mirrors `toggle_task_marker` in the host.
 */
export function toggleTaskMarker(line: string, checked: boolean): string | null {
  const trimmed = line.trimStart();
  const indent = line.slice(0, line.length - trimmed.length);
  const marker = trimmed.slice(0, 2);
  if (marker !== '- ' && marker !== '* ' && marker !== '+ ') return null;
  const body = trimmed.slice(2);
  if (!/^\[[ xX]\]/.test(body)) return null;
  return `${indent}${marker}[${checked ? 'x' : ' '}]${body.slice(3)}`;
}

function bufferFromFile(file: TextFile): Buffer {
  return {
    path: file.path,
    content: file.content,
    saved: file.content,
    version: file.version,
    lineEnding: file.lineEnding,
    bom: file.hadBom,
    readOnly: file.readOnly,
    loading: false,
    error: null,
    conflict: null,
    saving: false,
    recoveredDraft: false,
  };
}

export const useTabs = create<TabsStore>((set, get) => ({
  tabs: [],
  activePath: null,
  buffers: {},
  viewModes: {},
  selection: null,
  recentNotes: [],

  openFile: async (vaultId, path, options) => {
    if (!isEditable(path)) {
      toast.warning(`NoteBrowse does not open .${extOf(path) || 'this kind of'} files yet.`);
      return;
    }
    const existing = get().tabs.find((t) => t.path === path);
    set((s) => {
      let tabs = s.tabs;
      if (existing) {
        if (options?.pinned) {
          tabs = tabs.map((t) => (t.path === path ? { ...t, pinned: true } : t));
        }
      } else {
        // The preview-tab pattern: an unpinned tab is reused rather than
        // accumulating a tab per file the user glances at.
        const replaceable = tabs.findIndex((t) => !t.pinned && t.path === s.activePath);
        const tab: Tab = { path, pinned: options?.pinned ?? false };
        tabs =
          replaceable === -1 ? [...tabs, tab] : tabs.map((t, i) => (i === replaceable ? tab : t));
      }
      return { tabs, activePath: path };
    });

    if (get().buffers[path]) return;

    set((s) => ({
      buffers: {
        ...s.buffers,
        [path]: {
          path,
          content: '',
          saved: '',
          version: null,
          lineEnding: 'lf',
          bom: false,
          readOnly: false,
          loading: true,
          error: null,
          conflict: null,
          saving: false,
          recoveredDraft: false,
        },
      },
    }));

    try {
      const file = await ipc.readText(vaultId, path);
      set((s) => ({ buffers: { ...s.buffers, [path]: bufferFromFile(file) } }));
      get().touchRecent(path);
      if (file.readOnly) {
        toast.warning(`${path} is not UTF-8 text, so it is open read-only.`);
      }
    } catch (error) {
      const message = describeError(error);
      set((s) => {
        const buffer = s.buffers[path];
        if (!buffer) return {};
        return { buffers: { ...s.buffers, [path]: { ...buffer, loading: false, error: message } } };
      });
    }
  },

  activate: (path) => set({ activePath: path }),

  closeTab: (path) => {
    clearTimer(autosaveTimers, path);
    clearTimer(draftTimers, path);
    set((s) => {
      const index = s.tabs.findIndex((t) => t.path === path);
      const tabs = s.tabs.filter((t) => t.path !== path);
      const { [path]: _closed, ...buffers } = s.buffers;
      let activePath = s.activePath;
      if (s.activePath === path) {
        const next = tabs[Math.min(index, tabs.length - 1)];
        activePath = next ? next.path : null;
      }
      return { tabs, buffers, activePath };
    });
  },

  closeOthers: (path) => {
    for (const tab of get().tabs) {
      if (tab.path !== path) get().closeTab(tab.path);
    }
  },

  pin: (path) =>
    set((s) => ({ tabs: s.tabs.map((t) => (t.path === path ? { ...t, pinned: true } : t)) })),

  setContent: (vaultId, path, content) => {
    set((s) => {
      const buffer = s.buffers[path];
      if (!buffer) return {};
      return { buffers: { ...s.buffers, [path]: { ...buffer, content } } };
    });

    const { autosaveMs } = useSettings.getState().settings;
    clearTimer(autosaveTimers, path);
    if (autosaveMs > 0) {
      autosaveTimers.set(
        path,
        setTimeout(() => {
          void get().save(vaultId, path);
        }, autosaveMs),
      );
    }

    // Drafts are a crash net, so they run on their own slower clock and are
    // written whether or not autosave is enabled.
    if (!draftTimers.has(path)) {
      draftTimers.set(
        path,
        setTimeout(() => {
          draftTimers.delete(path);
          const buffer = get().buffers[path];
          if (buffer && buffer.content !== buffer.saved) {
            void ipc
              .saveDraft(vaultId, path, buffer.content, buffer.version?.hash ?? null)
              .catch(() => undefined);
          }
        }, DRAFT_INTERVAL_MS),
      );
    }

    // Keep the preview showing what the user is typing.
    void ipc.setDraftForPreview(vaultId, path, content).catch(() => undefined);
  },

  /**
   * Toggle a task-list checkbox from the preview.
   *
   * When the note is open in a buffer, the preview is showing that buffer's
   * draft, so the line number refers to the buffer's content. The edit belongs
   * in the buffer (and its draft + autosave), not a disk write: the on-disk
   * file may be older, and writing it would race the editor and discard
   * unsaved typing. A note previewed without an open buffer falls back to the
   * host command, which edits the file under the version guard.
   */
  toggleTask: async (vaultId, path, line, checked) => {
    const buffer = get().buffers[path];
    if (!buffer) {
      await ipc.toggleTask(vaultId, path, line, checked);
      return;
    }
    if (buffer.readOnly) {
      throw new Error('This file cannot be edited.');
    }
    const lines = buffer.content.split('\n');
    const index = line - 1;
    const target = index >= 0 ? lines[index] : undefined;
    if (target === undefined) {
      throw new Error('Task lines are numbered from 1.');
    }
    const replaced = toggleTaskMarker(target, checked);
    if (replaced === null) {
      throw new Error('That line is not a task list item any more.');
    }
    lines[index] = replaced;
    get().setContent(vaultId, path, lines.join('\n'));
  },

  save: async (vaultId, path, options) => {
    const buffer = get().buffers[path];
    if (!buffer || buffer.readOnly || buffer.saving) return;
    if (buffer.content === buffer.saved && !options?.force) return;

    clearTimer(autosaveTimers, path);
    set((s) => {
      const b = s.buffers[path];
      return b ? { buffers: { ...s.buffers, [path]: { ...b, saving: true } } } : {};
    });

    try {
      const version = await ipc.writeText(vaultId, path, buffer.content, {
        expected: options?.force ? null : buffer.version,
        lineEnding: buffer.lineEnding,
        bom: buffer.bom,
      });
      set((s) => {
        const b = s.buffers[path];
        if (!b) return {};
        return {
          buffers: {
            ...s.buffers,
            [path]: {
              ...b,
              saved: buffer.content,
              version,
              conflict: null,
              saving: false,
              recoveredDraft: false,
            },
          },
        };
      });
      // A keystroke can land while the write is in flight. If it did, the
      // buffer is dirty again: keep the crash-recovery draft as the net for
      // that newer text and restart the autosave/draft timers this save
      // cleared. Only a clean buffer may discard its draft.
      const after = get().buffers[path];
      if (after && after.content !== after.saved) {
        get().setContent(vaultId, path, after.content);
      } else if (after) {
        await ipc.clearDraft(vaultId, path).catch(() => undefined);
      }
    } catch (error) {
      set((s) => {
        const b = s.buffers[path];
        return b ? { buffers: { ...s.buffers, [path]: { ...b, saving: false } } } : {};
      });
      if (error instanceof NbError && error.isConflict) {
        await loadConflict(vaultId, path, set);
        return;
      }
      toast.error(describeError(error));
    }
  },

  reload: async (vaultId, path) => {
    try {
      const file = await ipc.readText(vaultId, path);
      set((s) => ({ buffers: { ...s.buffers, [path]: bufferFromFile(file) } }));
      await ipc.clearDraft(vaultId, path).catch(() => undefined);
    } catch (error) {
      toast.error(describeError(error));
    }
  },

  /** Resolve a conflict by overwriting what is on disk, at the user's request. */
  keepMine: async (vaultId, path) => {
    await get().save(vaultId, path, { force: true });
  },

  externalChange: async (vaultId, path) => {
    const buffer = get().buffers[path];
    if (!buffer || buffer.loading) return;
    const dirty = buffer.content !== buffer.saved;
    if (!dirty) {
      await get().reload(vaultId, path);
      return;
    }
    await loadConflict(vaultId, path, set);
  },

  externalRemoval: (path) => {
    const buffer = get().buffers[path];
    if (!buffer) return;
    if (buffer.content === buffer.saved) {
      get().closeTab(path);
      return;
    }
    // The file is gone but the work is not: keep the buffer and say so.
    set((s) => {
      const b = s.buffers[path];
      if (!b) return {};
      return {
        buffers: {
          ...s.buffers,
          [path]: { ...b, version: null, error: 'This file was deleted outside NoteBrowse.' },
        },
      };
    });
  },

  renamed: (from, to) => {
    set((s) => {
      const buffer = s.buffers[from];
      if (!buffer) return {};
      const { [from]: _old, ...rest } = s.buffers;
      return {
        buffers: { ...rest, [to]: { ...buffer, path: to } },
        tabs: s.tabs.map((t) => (t.path === from ? { ...t, path: to } : t)),
        activePath: s.activePath === from ? to : s.activePath,
      };
    });
  },

  setSelection: (selection) => set({ selection }),

  setViewMode: (path, mode) => set((s) => ({ viewModes: { ...s.viewModes, [path]: mode } })),

  viewModeFor: (path) => {
    const explicit = get().viewModes[path];
    if (explicit) return explicit;
    const fallback = useSettings.getState().settings.defaultView[extOf(path)];
    return fallback === 'preview' || fallback === 'split' || fallback === 'source'
      ? fallback
      : 'source';
  },

  isDirty: (path) => {
    const buffer = get().buffers[path];
    return !!buffer && buffer.content !== buffer.saved;
  },

  anyDirty: () => Object.values(get().buffers).some((b) => b.content !== b.saved),

  restore: async (vaultId, paths, activePath) => {
    for (const path of paths) {
      await get().openFile(vaultId, path, { pinned: true });
    }
    if (activePath && get().buffers[activePath]) set({ activePath });
  },

  restoreDraft: async (vaultId, path, content) => {
    await get().openFile(vaultId, path, { pinned: true });
    set((s) => {
      const buffer = s.buffers[path];
      if (!buffer) return {};
      return {
        buffers: {
          ...s.buffers,
          [path]: { ...buffer, content, recoveredDraft: true, loading: false, error: null },
        },
        activePath: path,
      };
    });
    void ipc.setDraftForPreview(vaultId, path, content).catch(() => undefined);
  },

  saveAs: async (vaultId, path) => {
    const buffer = get().buffers[path];
    if (!buffer || buffer.readOnly) return;
    try {
      const dest = await ipc.saveAs(vaultId, path, buffer.content);
      if (!dest) return;
      await ipc.clearDraft(vaultId, path).catch(() => undefined);
      await get().openFile(vaultId, dest, { pinned: true });
      toast.success(`Saved as ${dest}`);
    } catch (error) {
      toast.error(describeError(error));
    }
  },

  touchRecent: (path) =>
    set((s) => ({
      recentNotes: [path, ...s.recentNotes.filter((p) => p !== path)].slice(0, 20),
    })),

  reset: () => {
    for (const key of autosaveTimers.keys()) clearTimer(autosaveTimers, key);
    for (const key of draftTimers.keys()) clearTimer(draftTimers, key);
    set({ tabs: [], activePath: null, buffers: {}, viewModes: {}, recentNotes: [] });
  },
}));

function clearTimer(map: Map<string, ReturnType<typeof setTimeout>>, key: string): void {
  const timer = map.get(key);
  if (timer) clearTimeout(timer);
  map.delete(key);
}

async function loadConflict(
  vaultId: string,
  path: string,
  set: (fn: (s: TabsStore) => Partial<TabsStore>) => void,
): Promise<void> {
  try {
    const theirs = await ipc.readText(vaultId, path);
    set((s) => {
      const buffer = s.buffers[path];
      if (!buffer) return {};
      return {
        buffers: {
          ...s.buffers,
          [path]: {
            ...buffer,
            conflict: { theirs: theirs.content, theirVersion: theirs.version },
          },
        },
      };
    });
  } catch (error) {
    toast.error(describeError(error));
  }
}
