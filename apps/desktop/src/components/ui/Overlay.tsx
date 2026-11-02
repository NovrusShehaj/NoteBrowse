import * as Dialog from '@radix-ui/react-dialog';
import type { ComponentProps } from 'react';
import { cn } from '@/lib/cn';
export function Overlay({ className, ...props }: ComponentProps<typeof Dialog.Overlay>) {
  return (
    <Dialog.Overlay className={cn('fixed inset-0 z-overlay bg-overlay', className)} {...props} />
  );
}
export function DialogPanel({ className, ...props }: ComponentProps<typeof Dialog.Content>) {
  return (
    <Dialog.Content
      className={cn(
        'fixed z-dialog rounded-nb-lg border border-line bg-raised text-ink shadow-nb-md',
        className,
      )}
      {...props}
    />
  );
}
