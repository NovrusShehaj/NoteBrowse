/**
 * Application settings.
 *
 * Settings live in the app data directory, not in the vault and not in
 * `localStorage`: a vault must not be able to bring its own UI configuration
 * with it, and the host is the only thing that persists state.
 */
import { create } from 'zustand';
import type { AppSettings } from '@notebrowse/shared-types';

import * as ipc from '@/ipc/commands';
import { useCommands } from '@/lib/commands';
import { toast } from '@/lib/toast';
import { describeError } from '@/ipc/error';

export const DEFAULT_SETTINGS: AppSettings = {
  theme: 'system',
  reduceMotion: 'system',
  autosaveMs: 1000,
  editorFontSize: 14,
  editorFontFamily: '',
  defaultView: { md: 'split', html: 'source' },
  keybindings: {},
  wordWrap: true,
  showLineNumbers: true,
};

interface SettingsStore {
  settings: AppSettings;
  loaded: boolean;
  resolvedTheme: ResolvedTheme;
  load: () => Promise<void>;
  update: (patch: Partial<AppSettings>) => Promise<void>;
}

export const useSettings = create<SettingsStore>((set, get) => ({
  settings: DEFAULT_SETTINGS,
  loaded: false,
  resolvedTheme: 'light',
  load: async () => {
    const settings = await ipc.getSettings();
    set({ settings, loaded: true });
    applyTheme(settings.theme);
    applyEditorChrome(settings);
    applyMotion(settings);
    // Saved rebindings are preferences, restored the same way the theme is.
    // The registry is the only thing that reads them, and a binding grants
    // nothing a command did not already have.
    useCommands.setState({ overrides: { ...settings.keybindings } });
  },
  update: async (patch) => {
    const next = { ...get().settings, ...patch };
    revision += 1;
    set({ settings: next });
    applyTheme(next.theme);
    applyEditorChrome(next);
    applyMotion(next);
    pending = true;
    if (timer) clearTimeout(timer);
    if (Object.keys(patch).every((key) => key === 'editorFontSize' || key === 'autosaveMs')) {
      timer = setTimeout(() => {
        void flushSettings().catch(reportSaveError);
      }, 400);
    } else {
      await flushSettings().catch(reportSaveError);
    }
  },
}));

/**
 * Themes are CSS custom properties on `<html>`; "system" defers to the OS.
 */
export type ResolvedTheme = 'light' | 'dark' | 'hc';
let themeMedia: MediaQueryList | undefined;
let themeListener: (() => void) | undefined;

export function resolveTheme(theme: string, osDark: boolean): ResolvedTheme {
  return theme === 'hc' || theme === 'dark' || theme === 'light'
    ? theme
    : osDark
      ? 'dark'
      : 'light';
}

export function applyTheme(theme: string): void {
  if (themeListener) themeMedia?.removeEventListener('change', themeListener);
  themeListener = undefined;
  themeMedia ??= window.matchMedia('(prefers-color-scheme: dark)');
  const apply = (): void => {
    const resolved = resolveTheme(theme, themeMedia?.matches ?? false);
    document.documentElement.dataset['theme'] = resolved;
    document.documentElement.style.colorScheme = resolved === 'hc' ? 'dark' : resolved;
    useSettings.setState({ resolvedTheme: resolved });
  };
  apply();
  if (!['light', 'dark', 'hc'].includes(theme)) {
    themeListener = apply;
    themeMedia.addEventListener('change', apply);
  }
}

export function sanitizeFontFamily(value: string): string {
  const trimmed = value.trim();
  return [...trimmed].length <= 80 && /^[\p{L}\p{N} _,'"-]*$/u.test(trimmed) ? trimmed : '';
}

export function applyEditorChrome(settings: AppSettings): void {
  const size = Number.isFinite(settings.editorFontSize)
    ? Math.min(32, Math.max(9, settings.editorFontSize))
    : 14;
  document.documentElement.style.setProperty('--nb-editor-font-size', `${size}px`);
  document.documentElement.style.setProperty(
    '--nb-editor-font-family',
    sanitizeFontFamily(settings.editorFontFamily) || 'var(--font-mono)',
  );
}

export function applyMotion(settings: AppSettings): void {
  if (settings.reduceMotion === 'reduce') document.documentElement.dataset['motion'] = 'reduce';
  else delete document.documentElement.dataset['motion'];
}

let timer: ReturnType<typeof setTimeout> | undefined;
let revision = 0;
let pending = false;
let writes: Promise<void> = Promise.resolve();
const reportSaveError = (error: unknown): void => {
  toast.error(`Could not save settings: ${describeError(error)}`);
};

/** Serialize writes and never let an older reply erase more recent input. */
export function flushSettings(): Promise<void> {
  if (timer) clearTimeout(timer);
  timer = undefined;
  if (!pending) return writes;
  pending = false;
  const snapshot = useSettings.getState().settings;
  const version = revision;
  writes = writes
    .catch(() => undefined)
    .then(async () => {
      try {
        const settings = await ipc.setSettings(snapshot);
        if (revision === version) {
          useSettings.setState({ settings });
          applyTheme(settings.theme);
          applyEditorChrome(settings);
          applyMotion(settings);
        }
      } catch (error) {
        if (revision === version) pending = true;
        throw error;
      }
    });
  return writes;
}
