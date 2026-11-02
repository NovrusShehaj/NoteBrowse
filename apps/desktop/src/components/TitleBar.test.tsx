import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { VaultInfo } from '@notebrowse/shared-types';
import { TitleBar } from './TitleBar';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';
import { useAgent } from '@/stores/agent';

vi.mock('@/ipc/commands', () => ({
  recentVaults: vi.fn(async () => [
    { id: 'v2', name: 'Other vault', path: '/other', exists: true },
  ]),
  pickFolder: vi.fn(async () => '/other'),
}));
const originalVault = { id: 'v1', path: '/current', name: 'Current' } as VaultInfo;
beforeEach(() => {
  useVault.setState({ vault: originalVault });
  useTabs.getState().reset();
  useAgent.getState().reset();
});
afterEach(() => vi.restoreAllMocks());
it('opens a different vault with a fresh tab and permission session', async () => {
  const user = userEvent.setup();
  useTabs.setState({ tabs: [{ path: 'one.md', pinned: true }], activePath: 'one.md' });
  const save = vi.spyOn(useTabs.getState(), 'save').mockResolvedValue(undefined);
  useAgent.getState().setMode('full_vault');
  const open = vi.spyOn(useVault.getState(), 'open').mockImplementation(async () => {
    expect(useTabs.getState().tabs).toEqual([]);
    expect(useAgent.getState().mode).toBe('ask_before_edits');
    const next = { ...originalVault, id: 'v2', path: '/other' };
    useVault.setState({ vault: next });
    return next;
  });
  render(<TitleBar onSettings={() => undefined} />);
  await user.click(screen.getByRole('button', { name: 'Current' }));
  await user.click(await screen.findByRole('menuitem', { name: 'Other vault' }));
  await waitFor(() => expect(open).toHaveBeenCalledWith('/other', false));
  expect(save).toHaveBeenCalledWith('v1', 'one.md');
});
it('retains the old tabs if opening the new vault fails', async () => {
  const user = userEvent.setup();
  useTabs.setState({ tabs: [{ path: 'one.md', pinned: true }], activePath: 'one.md' });
  vi.spyOn(useTabs.getState(), 'save').mockResolvedValue(undefined);
  vi.spyOn(useVault.getState(), 'open').mockRejectedValue(new Error('unavailable'));
  render(<TitleBar onSettings={() => undefined} />);
  await user.click(screen.getByRole('button', { name: 'Current' }));
  await user.click(await screen.findByRole('menuitem', { name: 'Other vault' }));
  await waitFor(() => expect(useTabs.getState().activePath).toBe('one.md'));
  expect(useVault.getState().vault?.id).toBe('v1');
});
