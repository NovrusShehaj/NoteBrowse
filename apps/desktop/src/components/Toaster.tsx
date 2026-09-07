import { useEffect } from 'react';
import { X } from 'lucide-react';

import { useToasts, type Toast } from '@/lib/toast';

const TONE_CLASS: Record<Toast['tone'], string> = {
  info: 'bg-info-soft text-ink',
  success: 'bg-success-soft text-ink',
  warning: 'bg-warning-soft text-ink',
  error: 'bg-danger-soft text-ink',
};

const DISMISS_AFTER_MS = 6000;

export function Toaster(): React.JSX.Element {
  const toasts = useToasts((s) => s.toasts);
  const dismiss = useToasts((s) => s.dismiss);

  useEffect(() => {
    const timers = toasts.map((t) => setTimeout(() => dismiss(t.id), DISMISS_AFTER_MS));
    return () => timers.forEach(clearTimeout);
  }, [toasts, dismiss]);

  return (
    <div
      className="pointer-events-none fixed bottom-3 right-3 z-50 flex w-80 flex-col gap-2"
      // Assistive technology announces these as they arrive; they are never the
      // only place an outcome is reported.
      role="status"
      aria-live="polite"
    >
      {toasts.map((t) => (
        <div
          key={t.id}
          className={`pointer-events-auto flex items-start gap-2 rounded-nb border border-line px-3 py-2 shadow-md ${TONE_CLASS[t.tone]}`}
        >
          <span className="flex-1 text-[12px] leading-snug">{t.message}</span>
          {t.action ? (
            <button
              type="button"
              className="text-[12px] font-medium underline underline-offset-2"
              onClick={() => {
                t.action?.run();
                dismiss(t.id);
              }}
            >
              {t.action.label}
            </button>
          ) : null}
          <button
            type="button"
            aria-label="Dismiss"
            className="text-muted hover:text-ink"
            onClick={() => dismiss(t.id)}
          >
            <X size={14} aria-hidden />
          </button>
        </div>
      ))}
    </div>
  );
}
