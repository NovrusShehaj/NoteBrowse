import type { ComponentProps } from 'react';
import * as Tooltip from '@radix-ui/react-tooltip';
import { cn } from '@/lib/cn';

const variants = {
  primary: 'bg-accent text-accent-on hover:bg-accent-hover active:bg-accent-hover',
  secondary: 'border border-line text-ink hover:bg-hover active:bg-active',
  ghost: 'text-muted hover:bg-hover hover:text-ink active:bg-active',
  danger: 'text-danger bg-danger-soft hover:bg-hover active:bg-active',
};
export interface ButtonProps extends ComponentProps<'button'> {
  variant?: keyof typeof variants;
}
export function Button({
  variant = 'secondary',
  className,
  type = 'button',
  ...props
}: ButtonProps) {
  return (
    <button
      type={type}
      className={cn(
        'nb-focus nb-motion inline-flex min-h-7 shrink-0 items-center justify-center gap-1.5 rounded-nb px-2 py-1 text-ui disabled:pointer-events-none disabled:opacity-50',
        variants[variant],
        className,
      )}
      {...props}
    />
  );
}

export function IconButton({
  'aria-label': label,
  title,
  className,
  ...props
}: ButtonProps & { 'aria-label': string }) {
  return (
    <Tooltip.Provider delayDuration={400}>
      <Tooltip.Root>
        <Tooltip.Trigger asChild>
          <Button
            variant="ghost"
            {...props}
            aria-label={label}
            className={cn('h-7 min-w-7 p-1', className)}
          />
        </Tooltip.Trigger>
        <Tooltip.Portal>
          <Tooltip.Content
            side="right"
            sideOffset={6}
            className="z-toast rounded-nb border border-line bg-raised px-2 py-1 text-micro text-ink shadow-nb-sm"
          >
            {title ?? label}
          </Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
    </Tooltip.Provider>
  );
}
