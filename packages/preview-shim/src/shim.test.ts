import { expect, it, vi } from 'vitest';

it('accepts only parent appearance messages with bounded numeric sizing', async () => {
  vi.useFakeTimers();
  await import('./shim');
  const send = (data: unknown, source: MessageEventSource | null = window.parent): void => {
    window.dispatchEvent(new MessageEvent('message', { data, source }));
  };
  send({ type: 'nb:theme', scheme: 'hc', fontSize: 50 });
  expect(document.documentElement.dataset['theme']).toBe('hc');
  expect(document.documentElement.style.colorScheme).toBe('dark');
  expect(document.documentElement.style.getPropertyValue('--nb-preview-font-size')).toBe('32px');
  send({ type: 'nb:theme', scheme: 'light', fontSize: 14 }, null);
  send({ type: 'nb:theme', scheme: 'url(evil)', fontSize: 14 });
  send({ type: 'nb:theme', scheme: 'light', fontSize: NaN });
  expect(document.documentElement.dataset['theme']).toBe('hc');
  send({ type: 'nb:theme', scheme: 'light', fontSize: 0 });
  expect(document.documentElement.style.colorScheme).toBe('light');
  expect(document.documentElement.style.getPropertyValue('--nb-preview-font-size')).toBe('9px');
  vi.useRealTimers();
});
