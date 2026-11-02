import type { ComponentProps, ReactNode } from 'react';
import { cn } from '@/lib/cn';
export function PanelHeader({
  children,
  actions,
  className,
  ...props
}: ComponentProps<'div'> & { actions?: ReactNode }) {
  return (
    <div
      className={cn(
        'flex h-8 shrink-0 items-center gap-2 bg-sunken px-2 text-micro text-subtle',
        className,
      )}
      {...props}
    >
      <div className="min-w-0 flex-1 font-medium uppercase tracking-wide">{children}</div>
      {actions}
    </div>
  );
}
