// @vitest-environment jsdom
import { beforeEach, expect, it, vi } from 'vitest';
import { applyEditorChrome, DEFAULT_SETTINGS, sanitizeFontFamily } from './settings';

vi.mock('@/ipc/commands', () => ({ getSettings: vi.fn(), setSettings: vi.fn() }));
beforeEach(() => {
  document.documentElement.removeAttribute('style');
});
it('applies editor size and installed family, with safe defaults and clamps', () => {
  applyEditorChrome({ ...DEFAULT_SETTINGS, editorFontSize: 22, editorFontFamily: 'Menlo' });
  expect(document.documentElement.style.getPropertyValue('--nb-editor-font-size')).toBe('22px');
  expect(document.documentElement.style.getPropertyValue('--nb-editor-font-family')).toBe('Menlo');
  applyEditorChrome({ ...DEFAULT_SETTINGS, editorFontSize: 90 });
  expect(document.documentElement.style.getPropertyValue('--nb-editor-font-size')).toBe('32px');
  expect(document.documentElement.style.getPropertyValue('--nb-editor-font-family')).toBe(
    'var(--font-mono)',
  );
  applyEditorChrome({ ...DEFAULT_SETTINGS, editorFontSize: NaN });
  expect(document.documentElement.style.getPropertyValue('--nb-editor-font-size')).toBe('14px');
  expect(sanitizeFontFamily('url(evil)')).toBe('');
});

it('tracks OS changes only in system mode with one listener', async () => {
  const listeners = new Set<() => void>();
  const media = {
    matches: false,
    addEventListener: (_: string, cb: () => void) => listeners.add(cb),
    removeEventListener: (_: string, cb: () => void) => listeners.delete(cb),
  };
  vi.stubGlobal('matchMedia', () => media);
  const { applyTheme, useSettings } = await import('./settings');
  applyTheme('system');
  applyTheme('system');
  expect(listeners.size).toBe(1);
  expect(useSettings.getState().resolvedTheme).toBe('light');
  media.matches = true;
  listeners.forEach((cb) => cb());
  expect(document.documentElement.dataset['theme']).toBe('dark');
  applyTheme('light');
  expect(listeners.size).toBe(0);
  listeners.forEach((cb) => cb());
  expect(document.documentElement.style.colorScheme).toBe('light');
  applyTheme('hc');
  expect(document.documentElement.dataset['theme']).toBe('hc');
  expect(document.documentElement.style.colorScheme).toBe('dark');
  applyTheme('dark');
  expect(useSettings.getState().resolvedTheme).toBe('dark');
  applyTheme('system');
  expect(useSettings.getState().resolvedTheme).toBe('dark');
  applyTheme('light');
});

it('applies reduced motion without overriding system mode', async () => {
  const { applyMotion } = await import('./settings');
  applyMotion({ ...DEFAULT_SETTINGS, reduceMotion: 'reduce' });
  expect(document.documentElement.dataset['motion']).toBe('reduce');
  applyMotion(DEFAULT_SETTINGS);
  expect(document.documentElement.dataset['motion']).toBeUndefined();
});

it('debounces numbers, applies immediately and flushes the canonical reply', async () => {
  vi.useFakeTimers();
  const ipc = await import('@/ipc/commands');
  const { useSettings, flushSettings } = await import('./settings');
  vi.mocked(ipc.setSettings).mockImplementation(async (s) => ({
    ...s,
    editorFontSize: Math.min(32, s.editorFontSize),
  }));
  useSettings.setState({ settings: { ...DEFAULT_SETTINGS, theme: 'light' } });
  await useSettings.getState().update({ editorFontSize: 20 });
  await useSettings.getState().update({ editorFontSize: 45 });
  expect(useSettings.getState().settings.editorFontSize).toBe(45);
  expect(document.documentElement.style.getPropertyValue('--nb-editor-font-size')).toBe('32px');
  expect(ipc.setSettings).not.toHaveBeenCalled();
  await flushSettings();
  expect(ipc.setSettings).toHaveBeenCalledTimes(1);
  expect(useSettings.getState().settings.editorFontSize).toBe(32);
  vi.useRealTimers();
});

it('does not let a stale canonical response overwrite newer input', async () => {
  const ipc = await import('@/ipc/commands');
  const { useSettings, flushSettings } = await import('./settings');
  let resolve!: (s: typeof DEFAULT_SETTINGS) => void;
  vi.mocked(ipc.setSettings)
    .mockImplementationOnce(
      () =>
        new Promise((done) => {
          resolve = done;
        }),
    )
    .mockImplementationOnce(async (s) => s);
  const first = useSettings.getState().update({ theme: 'dark' });
  await vi.waitFor(() => expect(resolve).toBeTypeOf('function'));
  await useSettings.getState().update({ editorFontSize: 23 });
  resolve({ ...DEFAULT_SETTINGS, theme: 'dark' });
  await first;
  expect(useSettings.getState().settings.editorFontSize).toBe(23);
  await flushSettings();
});
