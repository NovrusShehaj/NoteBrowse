/**
 * The command registry.
 *
 * Everything the user can do from the palette or a keystroke is registered
 * here, so there is one list to render, one list to rebind, and one place where
 * a duplicate binding is caught rather than silently shadowing another command.
 */
import { create } from 'zustand';

export interface Command {
  id: string;
  title: string;
  /** Grouping label in the palette. */
  category: string;
  /** Default binding, e.g. "Mod+P". `Mod` is Cmd on macOS and Ctrl elsewhere. */
  keys?: string;
  run: () => void | Promise<void>;
  /** When false the command is listed but not runnable. */
  enabled?: () => boolean;
}

interface RegistryStore {
  commands: Record<string, Command>;
  /** Command id → binding, overriding the command's default. */
  overrides: Record<string, string>;
  register: (commands: Command[]) => () => void;
  setBinding: (id: string, keys: string) => void;
  bindingFor: (id: string) => string | undefined;
  conflicts: () => { keys: string; ids: string[] }[];
  run: (id: string) => void;
  match: (event: KeyboardEvent) => Command | undefined;
}

export const useCommands = create<RegistryStore>((set, get) => ({
  commands: {},
  overrides: {},

  register: (commands) => {
    set((s) => {
      const next = { ...s.commands };
      for (const command of commands) next[command.id] = command;
      return { commands: next };
    });
    return () => {
      set((s) => {
        const next = { ...s.commands };
        for (const command of commands) delete next[command.id];
        return { commands: next };
      });
    };
  },

  setBinding: (id, keys) => set((s) => ({ overrides: { ...s.overrides, [id]: keys } })),

  bindingFor: (id) => {
    const { commands, overrides } = get();
    return overrides[id] ?? commands[id]?.keys;
  },

  /**
   * Bindings that would fire two commands. Reported rather than resolved: which
   * one should win is the user's decision, not the registry's.
   */
  conflicts: () => {
    const byKeys = new Map<string, string[]>();
    for (const command of Object.values(get().commands)) {
      const keys = get().bindingFor(command.id);
      if (!keys) continue;
      const normalized = normalizeBinding(keys);
      byKeys.set(normalized, [...(byKeys.get(normalized) ?? []), command.id]);
    }
    return [...byKeys.entries()]
      .filter(([, ids]) => ids.length > 1)
      .map(([keys, ids]) => ({ keys, ids }));
  },

  run: (id) => {
    const command = get().commands[id];
    if (!command) return;
    if (command.enabled && !command.enabled()) return;
    void command.run();
  },

  match: (event) => {
    const pressed = bindingFromEvent(event);
    if (!pressed) return undefined;
    for (const command of Object.values(get().commands)) {
      const keys = get().bindingFor(command.id);
      if (keys && normalizeBinding(keys) === pressed) return command;
    }
    return undefined;
  },
}));

export const isMac = (): boolean =>
  typeof navigator !== 'undefined' && /mac/i.test(navigator.platform || navigator.userAgent);

/** A canonical form so "Mod+Shift+P" and "shift+mod+p" are the same binding. */
export function normalizeBinding(keys: string): string {
  const parts = keys
    .split('+')
    .map((p) => p.trim().toLowerCase())
    .filter(Boolean);
  const modifiers = new Set(
    parts.filter((p) => ['mod', 'ctrl', 'alt', 'shift', 'meta'].includes(p)),
  );
  const key = parts.find((p) => !modifiers.has(p)) ?? '';
  const order = ['mod', 'ctrl', 'alt', 'shift', 'meta'].filter((m) => modifiers.has(m));
  return [...order, key].join('+');
}

export function bindingFromEvent(event: KeyboardEvent): string | null {
  const key = event.key.length === 1 ? event.key.toLowerCase() : event.key.toLowerCase();
  if (['control', 'meta', 'shift', 'alt'].includes(key)) return null;
  const parts: string[] = [];
  if (isMac() ? event.metaKey : event.ctrlKey) parts.push('mod');
  if (isMac() ? event.ctrlKey : event.metaKey) parts.push(isMac() ? 'ctrl' : 'meta');
  if (event.altKey) parts.push('alt');
  if (event.shiftKey) parts.push('shift');
  parts.push(key);
  return normalizeBinding(parts.join('+'));
}

/** A binding rendered for display: ⌘⇧P on macOS, Ctrl+Shift+P elsewhere. */
export function formatBinding(keys: string): string {
  const mac = isMac();
  return normalizeBinding(keys)
    .split('+')
    .map((part) => {
      switch (part) {
        case 'mod':
          return mac ? '⌘' : 'Ctrl';
        case 'shift':
          return mac ? '⇧' : 'Shift';
        case 'alt':
          return mac ? '⌥' : 'Alt';
        case 'ctrl':
          return mac ? '⌃' : 'Ctrl';
        case 'meta':
          return mac ? '⌘' : 'Win';
        default:
          return part.length === 1
            ? part.toUpperCase()
            : part.replace(/^./, (c) => c.toUpperCase());
      }
    })
    .join(mac ? '' : '+');
}
