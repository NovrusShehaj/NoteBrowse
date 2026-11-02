import { act, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import type { IndexProgress, VaultInfo } from '@notebrowse/shared-types';
import { StatusBar } from './StatusBar';
import { useVault } from '@/stores/vault';

const mocks = vi.hoisted(() => ({ listen: vi.fn(), state: vi.fn() }));
vi.mock('@/ipc/events', () => ({ onIndexProgress: mocks.listen }));
vi.mock('@/ipc/commands', () => ({ indexState: mocks.state }));
beforeEach(() => {
  mocks.listen.mockReset();
  mocks.state.mockReset();
  useVault.setState({ vault: { id: 'v1', fileCount: 2 } as VaultInfo });
});
it('shows only this vault progress and removes the listener on unmount', async () => {
  let notify!: (event: IndexProgress & { vaultId: string }) => void;
  const stop = vi.fn();
  mocks.listen.mockImplementation(async (handler) => {
    notify = handler;
    return stop;
  });
  mocks.state.mockResolvedValue({ ready: true });
  const { unmount } = render(<StatusBar />);
  await waitFor(() => expect(mocks.state).toHaveBeenCalledWith('v1'));
  act(() => notify({ vaultId: 'other', done: 1, total: 5, current: 'note.md', complete: false }));
  expect(screen.queryByText('Indexing…')).toBeNull();
  act(() => notify({ vaultId: 'v1', done: 1, total: 5, current: 'note.md', complete: false }));
  expect(screen.getByText('Indexing…')).toBeVisible();
  act(() => notify({ vaultId: 'v1', done: 5, total: 5, current: '', complete: true }));
  expect(screen.queryByText('Indexing…')).toBeNull();
  unmount();
  expect(stop).toHaveBeenCalledOnce();
});
it('does not let a late readiness snapshot overwrite a newer completion event', async () => {
  let notify!: (event: IndexProgress & { vaultId: string }) => void;
  let ready!: (state: { ready: boolean }) => void;
  mocks.listen.mockImplementation(async (handler) => {
    notify = handler;
    return vi.fn();
  });
  mocks.state.mockImplementation(
    () =>
      new Promise((resolve) => {
        ready = resolve;
      }),
  );
  render(<StatusBar />);
  await waitFor(() => expect(mocks.state).toHaveBeenCalled());
  await act(async () => {
    notify({ vaultId: 'v1', done: 2, total: 2, current: '', complete: true });
    ready({ ready: false });
  });
  expect(screen.queryByText('Indexing…')).toBeNull();
});
