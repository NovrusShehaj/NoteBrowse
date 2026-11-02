import type { ReactNode } from 'react';
import { cn } from '@/lib/cn';
export function EmptyState({
  title,
  children,
  action,
  className,
}: {
  title: ReactNode;
  children?: ReactNode;
  action?: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        'flex min-w-0 flex-col items-center justify-center gap-2 p-4 text-center text-ui text-muted',
        className,
      )}
    >
      <p className="text-ink">{title}</p>
      {children ? <div>{children}</div> : null}
      {action}
    </div>
  );
}
