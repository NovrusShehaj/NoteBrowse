import type { ComponentProps } from 'react';
import { cn } from '@/lib/cn';
export function Banner({
  className,
  tone = 'warning',
  ...props
}: ComponentProps<'div'> & { tone?: 'warning' | 'danger' | 'info' }) {
  return (
    <div
      className={cn(
        'flex shrink-0 items-center gap-2 px-3 py-2 text-ui text-ink',
        { warning: 'bg-warning-soft', danger: 'bg-danger-soft', info: 'bg-info-soft' }[tone],
        className,
      )}
      {...props}
    />
  );
}
