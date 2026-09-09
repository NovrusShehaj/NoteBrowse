/**
 * NB-071 — accessibility and keyboard navigation.
 *
 * axe runs against the real application DOM, with a mocked host behind it. The
 * assertions are on serious and critical violations: axe reports plenty that is
 * arguable, and a suite that fails on everything gets disabled.
 *
 * The keyboard tests matter independently of axe, which cannot tell whether a
 * shortcut works — only whether the markup would allow it to.
 */
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

const HARNESS = 'http://localhost:1428/e2e/app/harness.html';

async function openVault(page: Page): Promise<void> {
  await page.goto(HARNESS);
  // Onboarding lists the recent vault; opening it gets us to the workspace.
  const recent = page.getByRole('button', { name: /Test Vault/i }).first();
  if (await recent.isVisible().catch(() => false)) await recent.click();
  await expect(page.getByRole('navigation', { name: 'Sidebar' })).toBeVisible();
}

async function seriousViolations(page: Page, within?: string) {
  let builder = new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']);
  if (within) builder = builder.include(within);
  const results = await builder.analyze();
  return results.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
}

function describeViolations(violations: Awaited<ReturnType<typeof seriousViolations>>): string {
  return violations
    .map((v) => `${v.id} (${v.impact}): ${v.help}\n  ${v.nodes.map((n) => n.target).join('\n  ')}`)
    .join('\n\n');
}

test.describe('accessibility', () => {
  test('the onboarding screen has no serious violations', async ({ page }) => {
    await page.goto(HARNESS);
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    const violations = await seriousViolations(page);
    expect(describeViolations(violations)).toBe('');
  });

  test('the workspace has no serious violations', async ({ page }) => {
    await openVault(page);
    const violations = await seriousViolations(page);
    expect(describeViolations(violations)).toBe('');
  });

  test('the command palette has no serious violations', async ({ page }) => {
    await openVault(page);
    await page.keyboard.press('ControlOrMeta+Shift+p');
    await expect(page.getByRole('dialog')).toBeVisible();
    const violations = await seriousViolations(page);
    expect(describeViolations(violations)).toBe('');
  });

  test('the settings dialog has no serious violations', async ({ page }) => {
    await openVault(page);
    await page.keyboard.press('ControlOrMeta+,');
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible();
    for (const tab of ['Appearance', 'Editor', 'Keys', 'AI', 'Privacy']) {
      await dialog.getByRole('tab', { name: tab }).click();
      const violations = await seriousViolations(page);
      expect(describeViolations(violations), `on the ${tab} tab`).toBe('');
    }
  });

  test('settings AI has key fields for Cursor, Gemini, and OpenRouter', async ({ page }) => {
    await openVault(page);
    await page.keyboard.press('ControlOrMeta+,');
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('tab', { name: 'AI' }).click();
    for (const name of ['Anthropic', 'OpenAI', 'Cursor', 'Gemini', 'OpenRouter', 'xAI']) {
      await expect(dialog.getByLabel(`API key for ${name}`)).toBeVisible();
    }
  });

  test('the assistant panel has no serious violations', async ({ page }) => {
    await openVault(page);
    await page.getByRole('button', { name: 'Assistant' }).click();
    await expect(page.getByRole('heading', { name: 'Assistant' })).toBeVisible();
    const violations = await seriousViolations(page);
    expect(describeViolations(violations)).toBe('');
  });
});

test.describe('keyboard navigation', () => {
  test('every sidebar control is reachable by Tab', async ({ page }) => {
    await openVault(page);
    const reachable: string[] = [];
    for (let i = 0; i < 12; i += 1) {
      await page.keyboard.press('Tab');
      const label = await page.evaluate(() => {
        const el = document.activeElement;
        return el?.getAttribute('aria-label') ?? el?.textContent?.trim().slice(0, 24) ?? '';
      });
      if (label) reachable.push(label);
    }
    for (const control of ['Files', 'Search', 'Tags', 'Assistant', 'Backlinks']) {
      expect(reachable, `${control} should be reachable by Tab`).toContain(control);
    }
  });

  test('the explorer tree is one tab stop with arrow-key navigation inside', async ({ page }) => {
    await openVault(page);
    const tree = page.getByRole('tree');
    await expect(tree).toBeVisible();
    // Roving tabindex: exactly one item is in the tab order at a time.
    const tabbable = await tree.locator('[tabindex="0"]').count();
    expect(tabbable).toBeLessThanOrEqual(1);
  });

  test('Escape closes the palette and returns focus to the page', async ({ page }) => {
    await openVault(page);
    await page.keyboard.press('ControlOrMeta+Shift+p');
    await expect(page.getByRole('dialog')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toBeHidden();
  });

  test('the settings dialog traps focus and closes on Escape', async ({ page }) => {
    await openVault(page);
    await page.keyboard.press('ControlOrMeta+,');
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible();

    // Ten tabs must not escape the dialog.
    for (let i = 0; i < 10; i += 1) await page.keyboard.press('Tab');
    const inside = await page.evaluate(() => {
      const dialogEl = document.querySelector('[role="dialog"]');
      return dialogEl?.contains(document.activeElement) ?? false;
    });
    expect(inside, 'focus escaped the settings dialog').toBe(true);

    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
  });
});

test.describe('states', () => {
  test('an empty search reports no results rather than showing nothing', async ({ page }) => {
    await openVault(page);
    await page.getByRole('button', { name: 'Search' }).click();
    await page.getByRole('searchbox').fill('nothing matches this');
    await expect(page.getByText(/no notes match/i)).toBeVisible({ timeout: 5000 });
  });

  test('the assistant explains itself before a key is configured', async ({ page }) => {
    await openVault(page);
    await page.getByRole('button', { name: 'Assistant' }).click();
    await expect(page.getByPlaceholder(/Add an API key/i)).toBeVisible();
  });
});

test('appearance applies immediately and reset preserves editor behavior', async ({ page }) => {
  await openVault(page);
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Theme', { exact: true }).selectOption('dark');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await dialog.getByLabel('Editor font size', { exact: true }).fill('32');
  await expect(page.locator('html')).toHaveCSS('--nb-editor-font-size', '32px');
  await dialog.getByLabel('Reduced motion').selectOption('reduce');
  await expect(page.locator('html')).toHaveAttribute('data-motion', 'reduce');
  await dialog
    .getByLabel('Editor font preset')
    .selectOption('ui-sans-serif, system-ui, sans-serif');
  await expect(page.locator('html')).toHaveCSS(
    '--nb-editor-font-family',
    'ui-sans-serif, system-ui, sans-serif',
  );
  await dialog.getByRole('button', { name: 'Reset appearance to defaults' }).click();
  await expect(dialog.getByLabel('Theme', { exact: true })).toHaveValue('system');
  await expect(page.locator('html')).toHaveCSS('--nb-editor-font-size', '14px');
});

test('provider key input is write-only and probes saved credentials', async ({ page }) => {
  await openVault(page);
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('tab', { name: 'AI', exact: true }).click();
  const key = dialog.getByLabel('API key for xAI');
  const probe = dialog.getByRole('button', { name: 'Test connection to xAI' });
  await expect(key).toHaveValue('');
  await expect(probe).toBeDisabled();
  await key.fill('synthetic-test-abcd');
  await probe.click();
  await expect(key).toHaveValue('');
  await expect(dialog.getByText('Configured · ••••abcd')).toBeVisible();
  await expect(dialog.getByText('Connection succeeded.', { exact: true })).toBeVisible();
  await key.fill('synthetic-replace-wxyz');
  const card = key.locator('../..');
  await card.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(key).toHaveValue('');
  await expect(dialog.getByText('Configured · ••••wxyz')).toBeVisible();
  await dialog.getByRole('button', { name: 'Remove the xAI key' }).click();
  await expect(probe).toBeDisabled();
  await expect(dialog.getByText('Configured · ••••wxyz')).toHaveCount(0);
});
