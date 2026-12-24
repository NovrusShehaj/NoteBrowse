import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { FileVersion, TextFile } from '@notebrowse/shared-types';

import { NbError } from '@/ipc/error';
import { useTabs } from './tabs';
import { useSettings, DEFAULT_SETTINGS } from './settings';

vi.mock('@/ipc/commands', () => ({
  readText: vi.fn(),
  writeText: vi.fn(),
  saveDraft: vi.fn(async () => undefined),
  clearDraft: vi.fn(async () => undefined),
  setDraftForPreview: vi.fn(async () => undefined),
  saveAs: vi.fn(),
  toggleTask: vi.fn(async () => undefined),
}));

const ipc = await import('@/ipc/commands');

function version(hash: string): FileVersion {
  return { mtimeMs: 1, size: 10, hash };
}

function file(path: string, content: string, hash = 'h1'): TextFile {
  return {
    path,
    content,
    version: version(hash),
    lineEnding: 'lf',
    hadBom: false,
    readOnly: false,
  };
}

const VAULT = 'vault-1';

describe('tabs and buffers', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useTabs.getState().reset();
    // Autosave off by default in tests: saving is asserted explicitly.
    useSettings.setState({ settings: { ...DEFAULT_SETTINGS, autosaveMs: 0 }, loaded: true });
  });

  it('opens a file once and reuses the buffer', async () => {
    vi.mocked(ipc.readText).mockResolvedValue(file('a.md', 'hello'));
    await useTabs.getState().openFile(VAULT, 'a.md');
    await useTabs.getState().openFile(VAULT, 'a.md');
    expect(ipc.readText).toHaveBeenCalledTimes(1);
    expect(useTabs.getState().buffers['a.md']?.content).toBe('hello');
    expect(useTabs.getState().activePath).toBe('a.md');
  });

  it('replaces the unpinned preview tab instead of piling up tabs', async () => {
    vi.mocked(ipc.readText).mockImplementation(async (_v: string, p: string) => file(p, p));
    await useTabs.getState().openFile(VAULT, 'a.md');
    await useTabs.getState().openFile(VAULT, 'b.md');
    expect(useTabs.getState().tabs.map((t) => t.path)).toEqual(['b.md']);

    useTabs.getState().pin('b.md');
    await useTabs.getState().openFile(VAULT, 'c.md');
    expect(useTabs.getState().tabs.map((t) => t.path)).toEqual(['b.md', 'c.md']);
  });

  it('sends the loaded version with every save so a race becomes a conflict', async () => {
    vi.mocked(ipc.readText).mockResolvedValue(file('a.md', 'hello'));
    vi.mocked(ipc.writeText).mockResolvedValue(version('h2'));
    await useTabs.getState().openFile(VAULT, 'a.md');
    useTabs.getState().setContent(VAULT, 'a.md', 'hello world');
    await useTabs.getState().save(VAULT, 'a.md');

    expect(ipc.writeText).toHaveBeenCalledWith(
      VAULT,
      'a.md',
      'hello world',
      expect.objectContaining({ expected: version('h1') }),
    );
    const buffer = useTabs.getState().buffers['a.md'];
    expect(buffer?.saved).toBe('hello world');
    expect(useTabs.getState().isDirty('a.md')).toBe(false);
    expect(ipc.clearDraft).toHaveBeenCalledWith(VAULT, 'a.md');
  });

  it('keeps the crash draft when typing lands during a save', async () => {
    vi.useFakeTimers();
    useSettings.setState({ settings: { ...DEFAULT_SETTINGS, autosaveMs: 0 }, loaded: true });
    vi.mocked(ipc.readText).mockResolvedValue(file('a.md', 'hello'));
    await useTabs.getState().openFile(VAULT, 'a.md');
    useTabs.getState().setContent(VAULT, 'a.md', 'being saved');

    let resolveWrite: ((value: FileVersion) => void) | undefined;
    vi.mocked(ipc.writeText).mockImplementation(
      () =>
        new Promise<FileVersion>((resolve) => {
          resolveWrite = resolve;
        }),
    );
    const saving = useTabs.getState().save(VAULT, 'a.md');

    // The keystroke races the in-flight write; its crash net must survive.
    useTabs.getState().setContent(VAULT, 'a.md', 'typed during save');
    resolveWrite?.(version('h2'));
    await saving;

    expect(ipc.clearDraft).not.toHaveBeenCalled();
    const buffer = useTabs.getState().buffers['a.md'];
    expect(buffer?.content).toBe('typed during save');
    expect(buffer?.saved).toBe('being saved');
    expect(useTabs.getState().isDirty('a.md')).toBe(true);

    await vi.advanceTimersByTimeAsync(5000);
    expect(ipc.saveDraft).toHaveBeenCalledWith(VAULT, 'a.md', 'typed during save', 'h2');
    vi.useRealTimers();
  });

  it('raises a conflict rather than losing the edit when the host refuses', async () => {
    vi.mocked(ipc.readText).mockResolvedValueOnce(file('a.md', 'mine'));
    vi.mocked(ipc.writeText).mockRejectedValue(
      new NbError({ code: 'conflict', message: 'a.md changed on disk.' }),
    );
    await useTabs.getState().openFile(VAULT, 'a.md');
    useTabs.getState().setContent(VAULT, 'a.md', 'my edit');

    vi.mocked(ipc.readText).mockResolvedValueOnce(file('a.md', 'their edit', 'h9'));
    await useTabs.getState().save(VAULT, 'a.md');

    const buffer = useTabs.getState().buffers['a.md'];
    expect(buffer?.content).toBe('my edit');
    expect(buffer?.conflict?.theirs).toBe('their edit');
  });

  it('reloads a clean buffer on an external change and never a dirty one', async () => {
    vi.mocked(ipc.readText).mockResolvedValueOnce(file('a.md', 'v1'));
    await useTabs.getState().openFile(VAULT, 'a.md');

    vi.mocked(ipc.readText).mockResolvedValueOnce(file('a.md', 'v2', 'h2'));
    await useTabs.getState().externalChange(VAULT, 'a.md');
    expect(useTabs.getState().buffers['a.md']?.content).toBe('v2');

    useTabs.getState().setContent(VAULT, 'a.md', 'my unsaved work');
    vi.mocked(ipc.readText).mockResolvedValueOnce(file('a.md', 'v3', 'h3'));
    await useTabs.getState().externalChange(VAULT, 'a.md');

    const buffer = useTabs.getState().buffers['a.md'];
    expect(buffer?.content).toBe('my unsaved work');
    expect(buffer?.conflict?.theirs).toBe('v3');
  });

  it('keeps a dirty buffer when the file is deleted underneath it', async () => {
    vi.mocked(ipc.readText).mockResolvedValue(file('a.md', 'v1'));
    await useTabs.getState().openFile(VAULT, 'a.md');
    useTabs.getState().setContent(VAULT, 'a.md', 'unsaved');
    useTabs.getState().externalRemoval('a.md');

    const buffer = useTabs.getState().buffers['a.md'];
    expect(buffer?.content).toBe('unsaved');
    expect(buffer?.error).toMatch(/deleted outside/i);
  });

  it('closes a clean tab when its file is deleted underneath it', async () => {
    vi.mocked(ipc.readText).mockResolvedValue(file('a.md', 'v1'));
    await useTabs.getState().openFile(VAULT, 'a.md');
    useTabs.getState().externalRemoval('a.md');
    expect(useTabs.getState().tabs).toHaveLength(0);
  });

  it('follows a rename without losing the buffer', async () => {
    vi.mocked(ipc.readText).mockResolvedValue(file('a.md', 'body'));
    await useTabs.getState().openFile(VAULT, 'a.md', { pinned: true });
    useTabs.getState().renamed('a.md', 'notes/b.md');

    expect(useTabs.getState().buffers['a.md']).toBeUndefined();
    expect(useTabs.getState().buffers['notes/b.md']?.content).toBe('body');
    expect(useTabs.getState().activePath).toBe('notes/b.md');
  });

  it('does not save a read-only buffer', async () => {
    vi.mocked(ipc.readText).mockResolvedValue({ ...file('a.md', 'x'), readOnly: true });
    await useTabs.getState().openFile(VAULT, 'a.md');
    useTabs.getState().setContent(VAULT, 'a.md', 'y');
    await useTabs.getState().save(VAULT, 'a.md');
    expect(ipc.writeText).not.toHaveBeenCalled();
  });

  it('overwrites only when the user asks to keep their version', async () => {
    vi.mocked(ipc.readText).mockResolvedValue(file('a.md', 'x'));
    vi.mocked(ipc.writeText).mockResolvedValue(version('h5'));
    await useTabs.getState().openFile(VAULT, 'a.md');
    useTabs.getState().setContent(VAULT, 'a.md', 'mine');
    await useTabs.getState().keepMine(VAULT, 'a.md');
    expect(ipc.writeText).toHaveBeenCalledWith(
      VAULT,
      'a.md',
      'mine',
      expect.objectContaining({ expected: null }),
    );
  });

  it('refuses to open a file type it cannot edit', async () => {
    await useTabs.getState().openFile(VAULT, 'photo.png');
    expect(ipc.readText).not.toHaveBeenCalled();
    expect(useTabs.getState().tabs).toHaveLength(0);
  });

  it('restores a crash draft into a dirty buffer without writing', async () => {
    vi.mocked(ipc.readText).mockResolvedValue(file('a.md', 'on disk'));
    await useTabs.getState().restoreDraft(VAULT, 'a.md', 'recovered typing');
    const buffer = useTabs.getState().buffers['a.md'];
    expect(buffer?.content).toBe('recovered typing');
    expect(buffer?.saved).toBe('on disk');
    expect(buffer?.recoveredDraft).toBe(true);
    expect(useTabs.getState().isDirty('a.md')).toBe(true);
    expect(ipc.writeText).not.toHaveBeenCalled();
  });

  it('asks the host to save as a new vault path', async () => {
    vi.mocked(ipc.readText).mockImplementation(async (_v: string, p: string) => file(p, 'body'));
    vi.mocked(ipc.saveAs).mockResolvedValue('copy.md');
    await useTabs.getState().openFile(VAULT, 'a.md');
    await useTabs.getState().saveAs(VAULT, 'a.md');
    expect(ipc.saveAs).toHaveBeenCalledWith(VAULT, 'a.md', 'body');
    expect(useTabs.getState().activePath).toBe('copy.md');
  });

  it('toggles a task checkbox in the open buffer without writing stale disk content', async () => {
    vi.mocked(ipc.readText).mockResolvedValue(file('a.md', '- [ ] one\n- [x] two'));
    await useTabs.getState().openFile(VAULT, 'a.md');
    // Unsaved typing arrives before the checkbox click; it must survive.
    useTabs.getState().setContent(VAULT, 'a.md', '- [ ] one\n- [x] two\nunsaved');

    await useTabs.getState().toggleTask(VAULT, 'a.md', 1, true);
    await useTabs.getState().toggleTask(VAULT, 'a.md', 2, false);

    const buffer = useTabs.getState().buffers['a.md'];
    expect(buffer?.content).toBe('- [x] one\n- [ ] two\nunsaved');
    expect(buffer?.saved).toBe('- [ ] one\n- [x] two');
    expect(useTabs.getState().isDirty('a.md')).toBe(true);
    expect(ipc.setDraftForPreview).toHaveBeenLastCalledWith(
      VAULT,
      'a.md',
      '- [x] one\n- [ ] two\nunsaved',
    );
    expect(ipc.toggleTask).not.toHaveBeenCalled();
    expect(ipc.writeText).not.toHaveBeenCalled();
  });

  it('sends task toggles for preview-only notes to the host', async () => {
    await useTabs.getState().toggleTask(VAULT, 'other.md', 3, true);
    expect(ipc.toggleTask).toHaveBeenCalledWith(VAULT, 'other.md', 3, true);
  });

  it('rejects a checkbox toggle that is not a task line in an open buffer', async () => {
    vi.mocked(ipc.readText).mockResolvedValue(file('a.md', 'plain line'));
    await useTabs.getState().openFile(VAULT, 'a.md');

    await expect(useTabs.getState().toggleTask(VAULT, 'a.md', 1, true)).rejects.toThrow(
      /not a task/i,
    );
    expect(useTabs.getState().buffers['a.md']?.content).toBe('plain line');
    expect(ipc.toggleTask).not.toHaveBeenCalled();
  });

  it('autosaves after the configured idle delay', async () => {
    vi.useFakeTimers();
    useSettings.setState({ settings: { ...DEFAULT_SETTINGS, autosaveMs: 1000 }, loaded: true });
    vi.mocked(ipc.readText).mockResolvedValue(file('a.md', 'x'));
    vi.mocked(ipc.writeText).mockResolvedValue(version('h2'));
    await useTabs.getState().openFile(VAULT, 'a.md');

    useTabs.getState().setContent(VAULT, 'a.md', 'typed');
    expect(ipc.writeText).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1000);
    expect(ipc.writeText).toHaveBeenCalledTimes(1);
    vi.useRealTimers();
  });
});
