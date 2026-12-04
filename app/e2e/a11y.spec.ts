import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';

// Accessibility baseline: no serious or critical axe violations, in both themes and with a
// project open. Keyboard reachability of the panes is covered below.
for (const scheme of ['light', 'dark'] as const) {
  test(`axe: shell without a project (${scheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto('/');
    await expect(page.locator('html')).toHaveAttribute('data-theme', scheme);
    const results = await new AxeBuilder({ page }).analyze();
    const bad = results.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
    expect(bad.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual(
      [],
    );
  });

  test(`axe: Balke-Pearl solved with the explain drawer open (${scheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto('/');
    await page.getByText('Examples', { exact: true }).click();
    await page.getByTestId('example-balke-pearl').click();
    await page.getByTestId('solve').click();
    await expect(page.getByTestId('sharpness')).toBeVisible();
    await page.getByTestId('toggle-explain').click();
    await expect(page.getByTestId('response-types')).toBeVisible();
    const results = await new AxeBuilder({ page }).analyze();
    const bad = results.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
    expect(bad.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual(
      [],
    );
  });
}

test('keyboard: skip link and Alt+number focus the panes', async ({ page }) => {
  await page.goto('/');
  await page.keyboard.press('Tab');
  await expect(page.getByRole('link', { name: 'Skip to the workspace' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('pane-graph')).toBeFocused();
  await page.keyboard.press('Alt+4');
  await expect(page.getByTestId('pane-results')).toBeFocused();
  await page.keyboard.press('Alt+5');
  await expect(page.getByTestId('pane-explain')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('region', { name: 'Explain' })).toBeHidden();
});

test('keyboard: the whole open-solve flow works without a mouse', async ({ page }) => {
  await page.goto('/');
  const examples = page.getByText('Examples', { exact: true });
  await examples.focus();
  await page.keyboard.press('Enter');
  await page.getByTestId('example-balke-pearl').focus();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('status-file')).toHaveText('balke-pearl.cobound');
  await page.getByTestId('solve').focus();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('sharpness')).toHaveText('sharp');
});
