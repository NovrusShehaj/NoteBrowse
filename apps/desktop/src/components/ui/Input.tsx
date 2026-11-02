import type { ComponentProps } from 'react';
import { cn } from '@/lib/cn';

const control =
  'nb-focus nb-motion min-w-0 rounded-nb border border-line bg-inset px-2 py-1.5 text-ui text-ink disabled:opacity-50';
export function Input({ className, type, ...props }: ComponentProps<'input'>) {
  return (
    <input
      type={type}
      className={cn(
        type === 'checkbox' ? 'nb-focus size-4 shrink-0 accent-accent' : control,
        className,
      )}
      {...props}
    />
  );
}
export function Textarea({ className, ...props }: ComponentProps<'textarea'>) {
  return <textarea className={cn(control, className)} {...props} />;
}
export function Select({ className, ...props }: ComponentProps<'select'>) {
  return <select className={cn(control, className)} {...props} />;
}
