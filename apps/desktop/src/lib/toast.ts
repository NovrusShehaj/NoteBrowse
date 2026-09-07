import { create } from 'zustand';

export type ToastTone = 'info' | 'success' | 'warning' | 'error';

export interface Toast {
  id: number;
  tone: ToastTone;
  message: string;
  /** Optional single action, e.g. "Undo". */
  action?: { label: string; run: () => void };
}

interface ToastStore {
  toasts: Toast[];
  push: (tone: ToastTone, message: string, action?: Toast['action']) => number;
  dismiss: (id: number) => void;
}

let nextId = 1;

export const useToasts = create<ToastStore>((set) => ({
  toasts: [],
  push: (tone, message, action) => {
    const id = nextId++;
    set((s) => ({ toasts: [...s.toasts, { id, tone, message, action }] }));
    return id;
  },
  dismiss: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
}));

export const toast = {
  info: (m: string) => useToasts.getState().push('info', m),
  success: (m: string) => useToasts.getState().push('success', m),
  warning: (m: string) => useToasts.getState().push('warning', m),
  error: (m: string) => useToasts.getState().push('error', m),
  action: (tone: ToastTone, m: string, label: string, run: () => void) =>
    useToasts.getState().push(tone, m, { label, run }),
};
