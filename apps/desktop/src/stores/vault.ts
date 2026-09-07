/**
 * The open vault and the explorer tree.
 *
 * Directory contents are fetched per directory and cached, which is the same
 * shape whether the vault is small or in lazy mode; the only difference is
 * whether the tree is expanded eagerly on open.
 */
import { create } from 'zustand';
import type { DirEntryInfo, VaultChange, VaultInfo } from '@notebrowse/shared-types';

import * as ipc from '@/ipc/commands';
import { ancestors, dirname } from '@/lib/paths';
import { describeError } from '@/ipc/error';
import { toast } from '@/lib/toast';

interface VaultStore {
  vault: VaultInfo | null;
  /** Directory path → its entries. `''` is the vault root. */
  dirs: Record<string, DirEntryInfo[]>;
  expanded: Set<string>;
  selected: string | null;
  loading: boolean;
  showIgnored: boolean;

  open: (path: string, initialize: boolean) => Promise<VaultInfo>;
  close: () => Promise<void>;
  loadDir: (path: string) => Promise<void>;
  toggleDir: (path: string) => Promise<void>;
  expandTo: (path: string) => Promise<void>;
  select: (path: string | null) => void;
  setShowIgnored: (show: boolean) => Promise<void>;
  applyChanges: (changes: VaultChange[]) => Promise<void>;
  refresh: (dir: string) => Promise<void>;
}

export const useVault = create<VaultStore>((set, get) => ({
  vault: null,
  dirs: {},
  expanded: new Set<string>(),
  selected: null,
  loading: false,
  showIgnored: false,

  open: async (path, initialize) => {
    set({ loading: true });
    try {
      const vault = await ipc.openVault(path, initialize);
      set({
        vault,
        dirs: {},
        expanded: new Set<string>(),
        selected: null,
        showIgnored: vault.workspace.showIgnored,
      });
      await get().loadDir('');
      return vault;
    } finally {
      set({ loading: false });
    }
  },

  close: async () => {
    const vault = get().vault;
    if (vault) await ipc.closeVault(vault.id);
    set({ vault: null, dirs: {}, expanded: new Set<string>(), selected: null });
  },

  loadDir: async (path) => {
    const vault = get().vault;
    if (!vault) return;
    try {
      const listing = await ipc.listDir(vault.id, path, get().showIgnored);
      set((s) => ({ dirs: { ...s.dirs, [path]: listing.entries } }));
      if (listing.truncated) {
        toast.warning(`${path || 'The vault root'} has too many items to show at once.`);
      }
    } catch (error) {
      toast.error(describeError(error));
    }
  },

  toggleDir: async (path) => {
    const expanded = new Set(get().expanded);
    if (expanded.has(path)) {
      expanded.delete(path);
      set({ expanded });
      return;
    }
    expanded.add(path);
    set({ expanded });
    if (!(path in get().dirs)) await get().loadDir(path);
  },

  expandTo: async (path) => {
    const expanded = new Set(get().expanded);
    for (const dir of ancestors(path)) {
      expanded.add(dir);
      if (!(dir in get().dirs)) await get().loadDir(dir);
    }
    set({ expanded });
  },

  select: (path) => set({ selected: path }),

  setShowIgnored: async (show) => {
    set({ showIgnored: show, dirs: {} });
    const vault = get().vault;
    if (!vault) return;
    await get().loadDir('');
    for (const dir of get().expanded) await get().loadDir(dir);
  },

  refresh: async (dir) => {
    if (dir in get().dirs || dir === '') await get().loadDir(dir);
  },

  /**
   * Reconcile watcher events. Only directories we are actually showing are
   * refetched: a change deep inside a collapsed folder costs nothing.
   */
  applyChanges: async (changes) => {
    const touched = new Set<string>();
    for (const change of changes) {
      switch (change.kind) {
        case 'created':
        case 'modified':
        case 'removed':
          touched.add(dirname(change.path));
          break;
        case 'renamed':
          touched.add(dirname(change.from));
          touched.add(dirname(change.to));
          break;
      }
    }
    const known = get().dirs;
    for (const dir of touched) {
      if (dir === '' || dir in known) await get().loadDir(dir);
    }
  },
}));
