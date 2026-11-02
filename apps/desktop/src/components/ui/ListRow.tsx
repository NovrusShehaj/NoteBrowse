import type { ComponentProps } from 'react';
import { cn } from '@/lib/cn';

const rowClass = (selected: boolean, className?: string) =>
  cn(
    'nb-focus nb-motion min-h-[26px] w-full border-l-2 border-transparent px-2 text-left text-ui',
    selected ? 'nb-selected text-ink' : 'text-ink hover:bg-hover',
    className,
  );
// A tree row must remain a div: its inline rename input cannot nest in a button.
export function TreeRow({
  selected = false,
  className,
  ...props
}: ComponentProps<'div'> & { selected?: boolean }) {
  return <div className={rowClass(selected, className)} {...props} />;
}
export function ListRow({
  selected = false,
  className,
  ...props
}: ComponentProps<'button'> & { selected?: boolean }) {
  return (
    <button
      type="button"
      className={rowClass(selected, cn('disabled:opacity-50', className))}
      {...props}
    />
  );
}
