import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

async function openVault(page: Page) {
  await page.goto('http://localhost:1428/e2e/app/harness.html');
  await page
    .getByRole('button', { name: /Test Vault/ })
    .first()
    .click();
  await expect(page.getByRole('navigation', { name: 'Sidebar' })).toBeVisible();
}
async function noSeriousViolations(page: Page) {
  const result = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21aa'])
    .analyze();
  expect(
    result.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical'),
  ).toEqual([]);
}
for (const theme of ['light', 'dark', 'hc']) {
  test(`${theme}: focus, selection, primary contrast and semantic shadows`, async ({ page }) => {
    await openVault(page);
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await page.getByLabel('Theme', { exact: true }).selectOption(theme);
    if (theme === 'hc') await expect(page.getByRole('dialog')).toHaveCSS('box-shadow', 'none');
    await page.getByRole('tab', { name: 'AI', exact: true }).click();
    await page.getByLabel('API key for xAI').fill('synthetic-contrast-only');
    const primary = page
      .getByLabel('API key for xAI')
      .locator('../..')
      .getByRole('button', { name: 'Save', exact: true });
    await expect(primary).toHaveCSS('opacity', '1');
    const contrast = await primary.evaluate((el) => {
      const style = getComputedStyle(el);
      const luminance = (color: string) => {
        const rgb = color
          .match(/[\d.]+/g)!
          .slice(0, 3)
          .map(Number)
          .map((c) => {
            const s = c / 255;
            return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
          });
        return rgb[0]! * 0.2126 + rgb[1]! * 0.7152 + rgb[2]! * 0.0722;
      };
      const a = luminance(style.color);
      const b = luminance(style.backgroundColor);
      return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
    });
    expect(contrast).toBeGreaterThanOrEqual(4.5);
    await noSeriousViolations(page);
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Search', exact: true }).click();
    await expect(page.getByText('Search titles and contents.', { exact: false })).toBeVisible();
    const search = page.getByRole('searchbox');
    // Rail controls precede the search input in the document tab order.
    for (let i = 0; i < 8 && !(await search.evaluate((el) => el === document.activeElement)); i++) {
      await page.keyboard.press('Tab');
    }
    await expect(search).toBeFocused();
    await expect(search).toHaveCSS('outline-style', 'solid');
    await expect(search).not.toHaveCSS('outline-width', '0px');
    const selected = page.getByRole('button', { name: 'Search', exact: true });
    await expect(selected).toHaveAttribute('aria-pressed', 'true');
    await expect(selected).toHaveCSS('border-left-width', '2px');
    await noSeriousViolations(page);
    await page.keyboard.press('ControlOrMeta+Shift+p');
    await expect(page.getByRole('combobox')).toBeFocused();
    await expect(page.getByRole('combobox')).toHaveCSS('outline-style', 'solid');
    await noSeriousViolations(page);
  });
}

test('900×600 keeps rail, settings, palette and editor within the window', async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 600 });
  await openVault(page);
  await page.getByRole('treeitem', { name: /Roadmap/ }).click();
  await page.getByRole('button', { name: 'Assistant', exact: true }).click();
  await expect(page.getByTestId('code-editor')).toBeVisible();
  await expect(page.getByRole('navigation', { name: 'Sidebar' })).toHaveCSS('width', '44px');
  const fits = async () =>
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(
      true,
    );
  await fits();
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await page.getByLabel('Theme', { exact: true }).selectOption('dark');
  await page.getByLabel('Reduced motion').selectOption('reduce');
  for (const tab of ['Appearance', 'Editor', 'Keys', 'AI', 'Privacy']) {
    await page.getByRole('tab', { name: tab, exact: true }).click();
    const bounds = await page.getByRole('dialog').boundingBox();
    expect(bounds!.x).toBeGreaterThanOrEqual(0);
    expect(bounds!.y).toBeGreaterThanOrEqual(0);
    expect(bounds!.y + bounds!.height).toBeLessThanOrEqual(600);
    await noSeriousViolations(page);
  }
  await page.keyboard.press('Escape');
  await expect(page.getByRole('button', { name: 'Files', exact: true })).toHaveCSS(
    'transition-duration',
    '1e-05s',
  );
  await page.keyboard.press('ControlOrMeta+Shift+p');
  await expect(page.getByRole('dialog')).toBeVisible();
  await fits();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('navigation', { name: 'Sidebar' })).toBeVisible();
});
