/**
 * Phase 1 mocked-IPC journey: onboarding → create → edit → preview → search.
 */
import { expect, test, type Page } from '@playwright/test';

const HARNESS = 'http://localhost:1428/e2e/app/harness.html';

async function openVault(page: Page): Promise<void> {
  await page.goto(HARNESS);
  const recent = page.getByRole('button', { name: /Test Vault/i }).first();
  await recent.click();
  await expect(page.getByRole('navigation', { name: 'Sidebar' })).toBeVisible();
}

test.describe('workspace journey', () => {
  test('onboarding, create, edit, preview, and search', async ({ page }) => {
    await page.goto(HARNESS);
    await expect(page.getByRole('heading', { name: 'NoteBrowse' })).toBeVisible();

    await openVault(page);
    await expect(page.getByRole('tree', { name: 'Vault files' })).toBeVisible();

    await page.getByRole('treeitem', { name: /Roadmap/ }).click();
    await expect(page.getByTestId('code-editor')).toBeVisible();

    await page.keyboard.press('ControlOrMeta+n');
    await expect(page.getByTestId('code-editor')).toBeVisible();

    await page.getByRole('button', { name: 'Preview', exact: true }).click();
    await expect(page.getByTestId('preview-frame')).toBeVisible();

    await page.getByRole('button', { name: 'Search' }).click();
    await page.getByRole('searchbox').fill('Roadmap');
    await expect(page.getByText(/Roadmap/i).first()).toBeVisible({ timeout: 5000 });
  });
});

test('vault title opens a menu without closing the workspace', async ({ page }) => {
  await openVault(page);
  await page.getByRole('button', { name: 'Test Vault', exact: true }).click();
  // Radix hides background landmarks from AT while its modal menu is open.
  await expect(page.locator('nav[aria-label="Sidebar"]')).toBeVisible();
  const menu = page.getByRole('menu', { name: 'Vault menu' });
  await expect(menu).toBeVisible();
  await expect(menu.getByRole('menuitem', { name: 'Open folder…' })).toBeVisible();
  await menu.getByRole('menuitem', { name: 'Close vault' }).click();
  await expect(page.getByRole('heading', { name: 'NoteBrowse' })).toBeVisible();
});
