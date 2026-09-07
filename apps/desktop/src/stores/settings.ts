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

export const DEFAULT_SETTINGS: AppSettings = {
  theme: 'system',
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
  load: () => Promise<void>;
  update: (patch: Partial<AppSettings>) => Promise<void>;
}

export const useSettings = create<SettingsStore>((set, get) => ({
  settings: DEFAULT_SETTINGS,
  loaded: false,
  load: async () => {
    const settings = await ipc.getSettings();
    set({ settings, loaded: true });
    applyTheme(settings.theme);
    // Saved rebindings are preferences, restored the same way the theme is.
    // The registry is the only thing that reads them, and a binding grants
    // nothing a command did not already have.
    useCommands.setState({ overrides: { ...settings.keybindings } });
  },
  update: async (patch) => {
    const next = { ...get().settings, ...patch };
    set({ settings: next });
    applyTheme(next.theme);
    await ipc.setSettings(next);
  },
}));

/**
 * Themes are CSS custom properties on `<html>`; "system" defers to the OS.
 */
export function applyTheme(theme: string): void {
  const root = document.documentElement;
  const resolved =
    theme === 'system'
      ? window.matchMedia('(prefers-color-scheme: dark)').matches
        ? 'dark'
        : 'light'
      : theme;
  root.dataset['theme'] = resolved;
  root.style.colorScheme = resolved === 'hc' ? 'dark' : resolved;
}
