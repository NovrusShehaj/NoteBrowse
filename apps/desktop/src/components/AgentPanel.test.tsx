import { act, render, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import type { VaultInfo } from '@notebrowse/shared-types';
import { AgentPanel } from './AgentPanel';
import { useAgent } from '@/stores/agent';
import { useVault } from '@/stores/vault';

it('keeps streamed tokens out of the polite log until the response completes', () => {
  const init = vi.spyOn(useAgent.getState(), 'init').mockResolvedValue(undefined);
  useVault.setState({ vault: { id: 'v1' } as VaultInfo });
  useAgent.setState({
    transcript: [],
    proposals: [],
    providers: [],
    running: false,
    pending: null,
  });
  try {
    render(<AgentPanel />);
    const log = screen.getByRole('log', { name: 'Assistant responses' });
    act(() =>
      useAgent.setState({
        transcript: [{ id: 'a1', atMs: 0, kind: 'assistant', text: 'Hello', complete: false }],
      }),
    );
    expect(log).toBeEmptyDOMElement();
    act(() =>
      useAgent.setState({
        transcript: [
          { id: 'a1', atMs: 0, kind: 'assistant', text: 'Hello world.', complete: true },
        ],
      }),
    );
    expect(log).toHaveTextContent('Hello world.');
    expect(log).toHaveAttribute('aria-live', 'polite');
    expect(log).toHaveAttribute('aria-relevant', 'additions');
  } finally {
    init.mockRestore();
  }
});
