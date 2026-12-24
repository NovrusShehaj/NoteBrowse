import { describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';

import { ErrorBoundary } from './ErrorBoundary';

vi.mock('@/ipc/commands', () => ({ logToHost: vi.fn() }));
const ipc = await import('@/ipc/commands');

function Boom(): React.JSX.Element {
  throw new Error('boom');
}

describe('ErrorBoundary', () => {
  it('renders a recovery screen and reports the error instead of a blank window', () => {
    const consoleError = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    try {
      render(
        <ErrorBoundary>
          <Boom />
        </ErrorBoundary>,
      );
      expect(screen.getByRole('alert')).toBeInTheDocument();
      expect(screen.getByText(/unexpected error/i)).toBeInTheDocument();
      expect(screen.getByText('boom')).toBeInTheDocument();
      expect(ipc.logToHost).toHaveBeenCalledWith('error', expect.stringContaining('boom'));
    } finally {
      consoleError.mockRestore();
    }
  });

  it('renders its children when nothing has failed', () => {
    render(
      <ErrorBoundary>
        <p>all good</p>
      </ErrorBoundary>,
    );
    expect(screen.getByText('all good')).toBeInTheDocument();
  });
});
