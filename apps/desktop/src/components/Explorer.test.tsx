import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { DirEntryInfo, VaultInfo } from '@notebrowse/shared-types';

import { Explorer } from './Explorer';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

vi.mock('@/ipc/commands', () => ({
  listDir: vi.fn(),
  createNote: vi.fn(),
  createFolder: vi.fn(),
  renamePath: vi.fn(),
  renamePreview: vi.fn(),
  deletePath: vi.fn(),
  restoreFromTrash: vi.fn(),
  readText: vi.fn(),
  writeText: vi.fn(),
  saveDraft: vi.fn(async () => undefined),
  clearDraft: vi.fn(async () => undefined),
  setDraftForPreview: vi.fn(async () => undefined),
  recentNotes: vi.fn(async () => []),
}));

const ipc = await import('@/ipc/commands');

function entry(path: string, kind: DirEntryInfo['kind']): DirEntryInfo {
  return {
    path,
    name: path.split('/').pop() ?? path,
    kind,
    size: 10,
    mtimeMs: 0,
    hasChildren: kind === 'directory',
    ignored: false,
  };
}

const VAULT: VaultInfo = {
  id: 'v1',
  name: 'Notes',
  path: '/tmp/notes',
  fileCount: 3,
  lazy: false,
  workspace: { ignore: [], pinned: [], defaultView: {}, showIgnored: false },
  ignoreProblems: [],
};

const TREE: Record<string, DirEntryInfo[]> = {
  '': [entry('Projects', 'directory'), entry('Welcome.md', 'markdown')],
  Projects: [entry('Projects/Plan.md', 'markdown')],
};

describe('Explorer', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(ipc.listDir).mockImplementation(async (_v: string, path: string) => ({
      path,
      entries: TREE[path] ?? [],
      truncated: false,
    }));
    useTabs.getState().reset();
    useVault.setState({
      vault: VAULT,
      dirs: { '': TREE[''] ?? [] },
      expanded: new Set<string>(),
      selected: null,
      showIgnored: false,
      loading: false,
    });
  });

  it('lists the vault root', () => {
    render(<Explorer />);
    expect(screen.getByRole('treeitem', { name: /Projects/ })).toBeInTheDocument();
    expect(screen.getByRole('treeitem', { name: /Welcome\.md/ })).toBeInTheDocument();
  });

  it('expands a folder on click and reports its state to assistive technology', async () => {
    const user = userEvent.setup();
    render(<Explorer />);
    const folder = screen.getByRole('treeitem', { name: /Projects/ });
    expect(folder).toHaveAttribute('aria-expanded', 'false');

    await user.click(folder);
    await waitFor(() => {
      expect(screen.getByRole('treeitem', { name: /Plan\.md/ })).toBeInTheDocument();
    });
    expect(screen.getByRole('treeitem', { name: /^Projects/ })).toHaveAttribute(
      'aria-expanded',
      'true',
    );
  });

  it('opens a note in a tab when it is clicked', async () => {
    const user = userEvent.setup();
    vi.mocked(ipc.readText).mockResolvedValue({
      path: 'Welcome.md',
      content: '# Welcome',
      version: { mtimeMs: 1, size: 9, hash: 'h' },
      lineEnding: 'lf',
      hadBom: false,
      readOnly: false,
    });
    render(<Explorer />);
    await user.click(screen.getByRole('treeitem', { name: /Welcome\.md/ }));
    await waitFor(() => {
      expect(useTabs.getState().activePath).toBe('Welcome.md');
    });
  });

  it('moves selection through the visible rows with the arrow keys', async () => {
    const user = userEvent.setup();
    render(<Explorer />);
    // Clicking a folder expands it, so the next visible row is its child.
    await user.click(screen.getByRole('treeitem', { name: /Projects/ }));
    await screen.findByRole('treeitem', { name: /Plan\.md/ });

    await user.keyboard('{ArrowDown}');
    await waitFor(() => {
      expect(useVault.getState().selected).toBe('Projects/Plan.md');
    });
    await user.keyboard('{ArrowDown}');
    await waitFor(() => {
      expect(useVault.getState().selected).toBe('Welcome.md');
    });
    await user.keyboard('{ArrowUp}');
    await waitFor(() => {
      expect(useVault.getState().selected).toBe('Projects/Plan.md');
    });
    // Left collapses the parent's subtree by walking up to it.
    await user.keyboard('{ArrowLeft}');
    await waitFor(() => {
      expect(useVault.getState().selected).toBe('Projects');
    });
  });

  it('renames through the inline field, sending a vault-relative path', async () => {
    const user = userEvent.setup();
    vi.mocked(ipc.renamePath).mockResolvedValue({
      path: 'Renamed.md',
      linksUpdated: 0,
      filesUpdated: 0,
      failures: [],
    });
    vi.mocked(ipc.renamePreview).mockResolvedValue({ links: 0, files: [] });
    render(<Explorer />);
    const item = screen.getByRole('treeitem', { name: /Welcome\.md/ });
    await user.click(item);
    await user.keyboard('{F2}');

    const field = await screen.findByRole('textbox', { name: /Rename Welcome\.md/ });
    await user.clear(field);
    await user.type(field, 'Renamed.md{Enter}');

    await waitFor(() => {
      expect(ipc.renamePath).toHaveBeenCalledWith('v1', 'Welcome.md', 'Renamed.md', false);
    });
  });

  it('offers a context menu whose actions target the clicked entry', async () => {
    const user = userEvent.setup();
    render(<Explorer />);
    await user.pointer({
      keys: '[MouseRight]',
      target: screen.getByRole('treeitem', { name: /Welcome\.md/ }),
    });
    const menu = await screen.findByRole('menu');
    expect(menu).toBeInTheDocument();

    vi.mocked(ipc.deletePath).mockResolvedValue({ kind: 'system_trash', path: 'Welcome.md' });
    await user.click(screen.getByRole('menuitem', { name: 'Move to trash' }));
    await waitFor(() => {
      expect(ipc.deletePath).toHaveBeenCalledWith('v1', 'Welcome.md');
    });
  });

  it('creates a note in the selected folder, not at the root', async () => {
    const user = userEvent.setup();
    vi.mocked(ipc.createNote).mockResolvedValue('Projects/Untitled.md');
    vi.mocked(ipc.readText).mockResolvedValue({
      path: 'Projects/Untitled.md',
      content: '',
      version: { mtimeMs: 1, size: 0, hash: 'h' },
      lineEnding: 'lf',
      hadBom: false,
      readOnly: false,
    });
    render(<Explorer />);
    await user.click(screen.getByRole('treeitem', { name: /Projects/ }));
    await user.click(screen.getByRole('button', { name: 'New note' }));

    await waitFor(() => {
      expect(ipc.createNote).toHaveBeenCalledWith('v1', 'Projects', 'markdown');
    });
  });
});
