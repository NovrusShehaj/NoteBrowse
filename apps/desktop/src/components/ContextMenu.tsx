import { useEffect, useRef } from 'react';

export interface MenuItem {
  label: string;
  run: () => void;
  danger?: boolean;
  separatorBefore?: boolean;
}

interface Props {
  x: number;
  y: number;
  items: MenuItem[];
  onClose: () => void;
}

/**
 * A small pointer-positioned menu.
 *
 * Radix supplies the dialogs and dropdowns elsewhere; this one exists because a
 * tree context menu opens at the pointer rather than under a trigger. It is
 * keyboard-navigable and traps nothing: Escape and any outside click close it.
 */
export function ContextMenu({ x, y, items, onClose }: Props): React.JSX.Element {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    ref.current?.querySelector<HTMLButtonElement>('button')?.focus();
    function onKey(event: KeyboardEvent): void {
      if (event.key === 'Escape') onClose();
    }
    function onDown(event: MouseEvent): void {
      if (!ref.current?.contains(event.target as Node)) onClose();
    }
    window.addEventListener('keydown', onKey);
    window.addEventListener('mousedown', onDown);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('mousedown', onDown);
    };
  }, [onClose]);

  function onKeyDown(event: React.KeyboardEvent<HTMLDivElement>): void {
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    event.preventDefault();
    const buttons = Array.from(ref.current?.querySelectorAll('button') ?? []);
    const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const next =
      event.key === 'ArrowDown'
        ? buttons[(index + 1) % buttons.length]
        : buttons[(index - 1 + buttons.length) % buttons.length];
    next?.focus();
  }

  return (
    <div
      ref={ref}
      role="menu"
      tabIndex={-1}
      onKeyDown={onKeyDown}
      style={{ left: x, top: y }}
      className="border-line bg-raised fixed z-dialog min-w-44 rounded-nb border py-1 shadow-nb-lg"
    >
      {items.map((item) => (
        <div key={item.label}>
          {item.separatorBefore ? <div className="bg-line my-1 h-px" /> : null}
          <button
            type="button"
            role="menuitem"
            className={`hover:bg-hover w-full px-3 py-1 text-left text-ui nb-motion ${
              item.danger ? 'text-danger' : ''
            }`}
            onClick={() => {
              item.run();
              onClose();
            }}
          >
            {item.label}
          </button>
        </div>
      ))}
    </div>
  );
}
