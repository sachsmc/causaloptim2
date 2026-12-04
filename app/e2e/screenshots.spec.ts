import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';

// Regenerates the screenshots in spec/reports/app/ (`pnpm -C app e2e:screenshots`). Skipped in
// the normal run so that CI does not rewrite committed files.
test.skip(!process.env.SCREENSHOTS, 'set SCREENSHOTS=1 to regenerate spec/reports/app/*.png');

const out = (name: string) =>
  fileURLToPath(new URL(`../../spec/reports/app/${name}`, import.meta.url));

test.use({ viewport: { width: 1360, height: 860 } });

for (const scheme of ['light', 'dark'] as const) {
  test(`shell with the Balke-Pearl example solved (${scheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
    await page.goto('/');
    await page.getByText('Examples', { exact: true }).click();
    await page.getByTestId('example-balke-pearl').click();
    await expect(page.locator('.react-flow__node')).toHaveCount(3);
    await page.getByTestId('solve').click();
    await expect(page.getByTestId('sharpness')).toBeVisible();
    await page.getByTestId('toggle-explain').click();
    await expect(page.getByTestId('response-types')).toBeVisible();
    await page.waitForTimeout(500); // let React Flow finish fitView
    await page.screenshot({ path: out(`shell-${scheme}.png`) });
  });
}

test('empty shell (placeholders)', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.goto('/');
  await page.screenshot({ path: out('shell-empty.png') });
});
