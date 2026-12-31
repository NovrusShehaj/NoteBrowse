import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { PreviewFrameConfig, TrustLevel } from '@notebrowse/shared-types';

import { PreviewPane } from './PreviewPane';
import { useTabs } from '@/stores/tabs';

vi.mock('@/ipc/commands', () => ({
  previewConfig: vi.fn(),
  openExternal: vi.fn(async () => undefined),
  toggleTask: vi.fn(async () => undefined),
  // The trust shield rides along in the toolbar.
  trustState: vi.fn(async () => ({ effective: 'static', grants: [], reason: 'default' })),
  trustGrant: vi.fn(async () => []),
  trustRevokeAll: vi.fn(async () => []),
}));

vi.mock('@/hooks/useFolderStyles', () => ({
  useFolderStyles: () => ({
    request: null,
    compiling: false,
    error: null,
    diagnostics: [],
    revision: 0,
  }),
}));

const ipc = await import('@/ipc/commands');

function config(path: string, trust: TrustLevel): PreviewFrameConfig {
  return {
    url: `nbpreview://v1/${path}`,
    sandbox: trust === 'static' ? '' : 'allow-scripts',
    allow: '',
    trust,
    hasScripts: trust !== 'static',
  };
}

/** The frame, once the config has arrived and it has been mounted. */
async function frame(): Promise<HTMLIFrameElement> {
  return (await screen.findByTestId('preview-frame')) as HTMLIFrameElement;
}

/**
 * Send a shim message the way the real frame does: from the frame's own window,
 * which is the only sender the host listens to.
 */
function fromFrame(element: HTMLIFrameElement, data: unknown): void {
  window.dispatchEvent(
    new MessageEvent('message', { data, source: element.contentWindow as Window }),
  );
}

describe('PreviewPane', () => {
  beforeEach(() => {
    vi.mocked(ipc.previewConfig).mockReset();
    vi.mocked(ipc.previewConfig).mockImplementation(async (_v: string, path: string) =>
      config(path, 'scripts'),
    );
  });

  it('follows an in-vault link and walks back out of it', async () => {
    const user = userEvent.setup();
    render(<PreviewPane vaultId="v1" path="notes/a.md" contentKey="1" />);

    expect(await screen.findByText('notes/a.md')).toBeTruthy();
    expect(screen.getByLabelText('Back')).toHaveProperty('disabled', true);

    fromFrame(await frame(), {
      type: 'nb:link-click',
      path: 'notes/a.md',
      href: './b.md',
      external: false,
    });

    // The link was relative to the note that contained it.
    expect(await screen.findByText('notes/b.md')).toBeTruthy();

    await user.click(screen.getByLabelText('Back'));
    expect(await screen.findByText('notes/a.md')).toBeTruthy();
    expect(screen.getByLabelText('Forward')).toHaveProperty('disabled', false);

    await user.click(screen.getByLabelText('Forward'));
    expect(await screen.findByText('notes/b.md')).toBeTruthy();
  });

  it('offers a pinned editor handoff only after preview navigation diverges', async () => {
    const user = userEvent.setup();
    const openFile = vi.spyOn(useTabs.getState(), 'openFile').mockResolvedValue(undefined);
    try {
      render(<PreviewPane vaultId="v1" path="notes/a.md" contentKey="1" />);
      const element = await frame();
      expect(screen.queryByRole('button', { name: 'Open in editor' })).toBeNull();
      fromFrame(element, {
        type: 'nb:link-click',
        path: 'notes/a.md',
        href: './b.md',
        external: false,
      });
      await user.click(await screen.findByRole('button', { name: 'Open in editor' }));
      expect(openFile).toHaveBeenCalledWith('v1', 'notes/b.md', { pinned: true });
      await user.click(screen.getByLabelText('Back'));
      expect(screen.queryByRole('button', { name: 'Open in editor' })).toBeNull();
    } finally {
      openFile.mockRestore();
    }
  });

  it('ignores a link that does not name a file inside the vault', async () => {
    render(<PreviewPane vaultId="v1" path="notes/a.md" contentKey="1" />);
    const element = await frame();

    for (const href of ['https://example.com/x', 'javascript:alert(1)', '../../../etc/passwd']) {
      fromFrame(element, { type: 'nb:link-click', path: 'notes/a.md', href, external: false });
    }

    await waitFor(() => expect(screen.getByText('notes/a.md')).toBeTruthy());
    expect(screen.getByLabelText('Back')).toHaveProperty('disabled', true);
  });

  it('accepts preview navigation only from the current frame', async () => {
    render(<PreviewPane vaultId="v1" path="notes/a.md" contentKey="1" />);
    const element = await frame();
    const message = {
      type: 'nb:link-click',
      path: 'notes/a.md',
      href: './b.md',
      external: false,
    };

    const other = document.createElement('iframe');
    document.body.append(other);
    try {
      await act(async () => {
        window.dispatchEvent(
          new MessageEvent('message', { data: message, source: other.contentWindow }),
        );
        window.dispatchEvent(new MessageEvent('message', { data: message }));
      });
      expect(screen.getByText('notes/a.md')).toBeTruthy();
      expect(screen.getByLabelText('Back')).toHaveProperty('disabled', true);

      await act(async () => fromFrame(element, message));
      expect(await screen.findByText('notes/b.md')).toBeTruthy();
    } finally {
      other.remove();
    }
  });

  it('revalidates checkbox data and uses the host-selected note', async () => {
    const toggle = vi.spyOn(useTabs.getState(), 'toggleTask').mockResolvedValue(undefined);
    try {
      render(<PreviewPane vaultId="v1" path="notes/a.md" contentKey="1" />);
      const element = await frame();
      const message = { type: 'nb:checkbox-toggle', path: 'notes/a.md', line: 3, checked: true };
      await act(async () => {
        fromFrame(element, { ...message, line: -1 });
        fromFrame(element, { ...message, checked: 'true' });
      });
      expect(toggle).not.toHaveBeenCalled();

      await act(async () => fromFrame(element, { ...message, path: 'notes/unrelated.md' }));
      expect(toggle).toHaveBeenCalledExactlyOnceWith('v1', 'notes/a.md', 3, true);
    } finally {
      toggle.mockRestore();
    }
  });

  it('stops a running note by taking its frame away, and reload brings it back', async () => {
    const user = userEvent.setup();
    render(<PreviewPane vaultId="v1" path="notes/a.md" contentKey="1" />);
    await frame();

    await user.click(screen.getByLabelText('Stop scripts in this preview'));

    // The iframe is gone, which is the only way to end what it was running.
    expect(screen.queryByTestId('preview-frame')).toBeNull();
    expect(screen.getByTestId('preview-stopped')).toBeTruthy();

    await user.click(screen.getByLabelText('Reload preview'));
    expect(await screen.findByTestId('preview-frame')).toBeTruthy();
  });

  it('offers no stop control for a note that cannot run scripts', async () => {
    vi.mocked(ipc.previewConfig).mockImplementation(async (_v: string, path: string) =>
      config(path, 'static'),
    );
    render(<PreviewPane vaultId="v1" path="notes/a.md" contentKey="1" />);
    await frame();

    await waitFor(() => expect(screen.queryByLabelText('Stop scripts in this preview')).toBeNull());
  });

  it('reports a note that has gone quiet, and offers to stop it', async () => {
    vi.useFakeTimers();
    try {
      render(<PreviewPane vaultId="v1" path="notes/a.md" contentKey="1" />);
      // Let the config arrive and the debounced first load settle. A reload
      // legitimately restarts the watchdog, so the clock only starts after it.
      await act(async () => {
        await vi.advanceTimersByTimeAsync(500);
      });
      // Now go quiet: no heartbeat for longer than the timeout.
      await act(async () => {
        await vi.advanceTimersByTimeAsync(8000);
      });

      expect(screen.getByRole('alert').textContent).toContain('stopped responding');
      expect(screen.getByRole('button', { name: 'Stop it' })).toBeTruthy();
    } finally {
      vi.useRealTimers();
    }
  });

  it('keeps quiet while the note keeps beating', async () => {
    vi.useFakeTimers();
    try {
      render(<PreviewPane vaultId="v1" path="notes/a.md" contentKey="1" />);
      await act(async () => {
        await vi.advanceTimersByTimeAsync(500);
      });
      const element = screen.getByTestId('preview-frame') as HTMLIFrameElement;

      for (let i = 0; i < 6; i++) {
        await act(async () => {
          await vi.advanceTimersByTimeAsync(2000);
          fromFrame(element, { type: 'nb:heartbeat', path: 'notes/a.md' });
        });
      }

      expect(screen.queryByRole('alert')).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });
});
