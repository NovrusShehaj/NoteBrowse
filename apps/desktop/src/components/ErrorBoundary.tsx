import { Component, type ErrorInfo, type ReactNode } from 'react';

import { Button } from '@/components/ui/Button';
import { logToHost } from '@/ipc/commands';

interface Props {
  children: ReactNode;
}

interface State {
  error: Error | null;
}

/**
 * Last line of defence for a render failure.
 *
 * The notes are files on disk and are never at risk from a UI crash, but a
 * blank window with no explanation is not an acceptable failure mode. This
 * shows what happened and offers a reload, and reports the error to the host
 * log (debug builds only) so it is diagnosable.
 */
export class ErrorBoundary extends Component<Props, State> {
  override state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  override componentDidCatch(error: Error, info: ErrorInfo): void {
    logToHost('error', `UI error: ${error.message}${info.componentStack ?? ''}`);
  }

  override render(): ReactNode {
    const { error } = this.state;
    if (!error) return this.props.children;
    return (
      <div
        role="alert"
        className="bg-bg text-ink flex h-full flex-col items-center justify-center gap-3 p-8 text-center"
      >
        <h1 className="text-ui font-semibold">NoteBrowse hit an unexpected error.</h1>
        <p className="text-muted text-ui max-w-md break-words">{error.message}</p>
        <p className="text-subtle text-micro">
          Your files are safe. Reload the window to continue.
        </p>
        <Button variant="primary" onClick={() => window.location.reload()}>
          Reload NoteBrowse
        </Button>
      </div>
    );
  }
}
