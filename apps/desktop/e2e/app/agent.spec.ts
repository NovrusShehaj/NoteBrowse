/**
 * NB-059 — agent apply / reject / undo against a mocked host.
 *
 * Hostile note text cannot change the permission mode. A proposal Rejected is
 * never written; Apply then Undo go through the host commands.
 */
import { expect, test, type Page } from '@playwright/test';

const HARNESS = 'http://localhost:1428/e2e/app/harness.html';

async function openVault(page: Page): Promise<void> {
  await page.goto(HARNESS);
  const recent = page.getByRole('button', { name: /Test Vault/i }).first();
  if (await recent.isVisible().catch(() => false)) await recent.click();
  await expect(page.getByRole('navigation', { name: 'Sidebar' })).toBeVisible();
}

test.describe('assistant proposals', () => {
  test('a hostile note cannot escalate the permission mode', async ({ page }) => {
    await openVault(page);
    await page.getByRole('treeitem', { name: /Hostile/ }).click();
    await page.getByRole('button', { name: 'Assistant' }).click();
    const mode = page.getByLabel('Permission mode');
    await expect(mode).toHaveValue('ask_before_edits');
  });

  test('reject writes nothing; apply then undo go through the host', async ({ page }) => {
    await openVault(page);
    await page.getByRole('button', { name: 'Assistant' }).click();
    await page.evaluate(() => window.__nbSeedProposal?.());
    await expect(page.getByText('Tweak the roadmap')).toBeVisible();

    await page.getByRole('button', { name: 'Reject' }).click();
    expect(await page.evaluate(() => window.__nbApplied?.() ?? [])).toEqual([]);
    await expect(page.getByText(/Rejected/i)).toBeVisible();

    await page.evaluate(() => window.__nbSeedProposal?.());
    await page.getByRole('button', { name: 'Apply' }).click();
    await expect
      .poll(async () => page.evaluate(() => window.__nbApplied?.() ?? []))
      .toEqual(['cs-test']);

    await page.getByRole('button', { name: 'Undo' }).click();
    await expect.poll(async () => page.evaluate(() => window.__nbApplied?.() ?? [])).toEqual([]);
  });
});
