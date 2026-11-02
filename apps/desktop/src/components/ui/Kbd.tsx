import type { ComponentProps } from 'react';
import { cn } from '@/lib/cn';
export function Kbd({ className, ...props }: ComponentProps<'kbd'>) {
  return (
    <kbd
      className={cn(
        'rounded-nb border border-line bg-inset px-1 py-0.5 font-mono text-micro text-muted',
        className,
      )}
      {...props}
    />
  );
}
