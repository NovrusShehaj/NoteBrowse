import { test, expect } from '@playwright/test';
import { mkdir } from 'node:fs/promises';
import path from 'node:path';

const destination = path.resolve(
  '../../tmp/modernization',
  process.env['NB_VISUAL_STAGE'] ?? 'current',
);
for (const theme of ['dark', 'light', 'hc']) {
  test(`visual inventory ${theme}`, async ({ page }) => {
    await mkdir(destination, { recursive: true });
    await page.setViewportSize({ width: 1280, height: 820 });
    await page.goto(`http://localhost:1428/e2e/app/harness.html?theme=${theme}`);
    await expect(page.getByRole('heading', { name: 'NoteBrowse' })).toBeVisible();
    const shot = async (name: string) => {
      await page.evaluate((value) => {
        document.documentElement.dataset['theme'] = value;
      }, theme);
      await page.screenshot({
        animations: 'disabled',
        path: path.join(destination, `${theme}-${name}.png`),
      });
    };
    await shot('onboarding');
    await page
      .getByRole('button', { name: /Test Vault/ })
      .first()
      .click();
    await expect(page.getByRole('navigation', { name: 'Sidebar' })).toBeVisible();
    await shot('empty-workspace');
    await page.getByRole('treeitem', { name: /Roadmap/ }).click();
    await expect(page.getByTestId('code-editor')).toBeVisible();
    await shot('note-split');
    await page.keyboard.press('ControlOrMeta+Shift+p');
    await expect(page.getByRole('dialog')).toBeVisible();
    // The existing commands prefix is left unchanged; clear it to inventory the list.
    await page.getByRole('combobox').fill('');
    await expect(page.getByRole('option').first()).toBeVisible();
    await shot('palette');
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await shot('appearance');
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Assistant', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Assistant' })).toBeVisible();
    await shot('agent');
    if (theme === 'dark') {
      await page.setViewportSize({ width: 900, height: 600 });
      await shot('minimum-workspace');
    }
  });
}
