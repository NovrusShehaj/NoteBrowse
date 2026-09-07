import { expect, test } from '@playwright/test';

/**
 * NB-030 — does Tailwind v4's compiler actually run in a Web Worker?
 *
 * The plan called for a spike before committing to the in-app worker, with a
 * standalone `tailwindcss` sidecar binary as the fallback. This is that spike,
 * kept as a test: it runs the worker the application ships, in a real browser
 * worker, and fails if a future version starts needing a filesystem.
 */

const HARNESS = 'http://localhost:1426/tailwind';

interface CompileMessage {
  type: 'result' | 'failure';
  css?: string;
  ms?: number;
  message?: string;
}

test.describe('the Tailwind worker', () => {
  test('compiles utilities from the class names a note uses', async ({ page }) => {
    await page.goto(HARNESS);
    await expect(page.locator('#out')).toHaveText('ready');

    const result = (await page.evaluate(async () => {
      const compile = (
        window as unknown as {
          __nbCompile: (css: string, candidates: string[]) => Promise<CompileMessage>;
        }
      ).__nbCompile;
      return compile('@import "tailwindcss";', ['text-red-500', 'p-4', 'md:flex']);
    })) as CompileMessage;

    expect(result.type).toBe('result');
    const css = result.css ?? '';
    // The classes the note used are present…
    expect(css).toContain('.text-red-500');
    expect(css).toContain('.p-4');
    expect(css).toContain('@media');
    // …and nothing else is, which is the point of passing candidates.
    expect(css).not.toContain('.text-blue-500');
    expect(css.length).toBeGreaterThan(100);
  });

  test('refuses @plugin, which would run vault JavaScript in the app', async ({ page }) => {
    await page.goto(HARNESS);
    await expect(page.locator('#out')).toHaveText('ready');

    const result = (await page.evaluate(async () => {
      const compile = (
        window as unknown as {
          __nbCompile: (css: string, candidates: string[]) => Promise<CompileMessage>;
        }
      ).__nbCompile;
      return compile('@import "tailwindcss";\n@plugin "./evil.js";', ['p-4']);
    })) as CompileMessage;

    expect(result.type).toBe('failure');
    expect(result.message ?? '').toMatch(/plugin|config|JavaScript/i);
  });

  test('an @import it cannot satisfy fails instead of guessing', async ({ page }) => {
    await page.goto(HARNESS);
    await expect(page.locator('#out')).toHaveText('ready');

    const result = (await page.evaluate(async () => {
      const compile = (
        window as unknown as {
          __nbCompile: (css: string, candidates: string[]) => Promise<CompileMessage>;
        }
      ).__nbCompile;
      return compile('@import "tailwindcss";\n@import "./missing.css";', ['p-4']);
    })) as CompileMessage;

    expect(result.type).toBe('failure');
  });
});
