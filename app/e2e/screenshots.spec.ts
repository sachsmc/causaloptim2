import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, test, type Page } from '@playwright/test';

// Regenerates the screenshots in spec/reports/app/ (`pnpm -C app e2e:screenshots`). Skipped in
// the normal run so that CI does not rewrite committed files. Run against the production web
// build with the real WASM engine (the determinism of every capture is asserted: the Balke-Pearl
// solve must show 8/8 terms and the `sharp` badge, and the evaluation on the CSV fixture must give
// -1/5, 3/5, exactly as `causaloptim2 eval --exact` does).
test.skip(!process.env.SCREENSHOTS, 'set SCREENSHOTS=1 to regenerate spec/reports/app/*.png');

const out = (name: string) =>
  fileURLToPath(new URL(`../../spec/reports/app/${name}`, import.meta.url));

test.use({ viewport: { width: 1360, height: 860 } });

async function openGalleryCase(page: Page, id: string) {
  await page.goto('/');
  await page.addInitScript(() => {
    (window as unknown as Record<string, unknown>).showSaveFilePicker = undefined;
  });
  await page.getByTestId('open-gallery').click();
  await expect(page.getByTestId('gallery-panel')).toBeVisible();
  await page.getByTestId(`gallery-load-${id}`).click();
  await expect(page.getByTestId('status-file')).toHaveText(`${id}.cobound`);
}

async function solveIvAte(page: Page) {
  await page.getByTestId('solve').click();
  await expect(page.getByTestId('bounds')).toBeVisible({ timeout: 120_000 });
  await expect(page.getByTestId('sharpness')).toHaveText('sharp');
  await expect(page.getByTestId('lower-terms').locator('li')).toHaveCount(8);
  await expect(page.getByTestId('upper-terms').locator('li')).toHaveCount(8);
}

test('empty shell (placeholders)', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.goto('/');
  // The real engine is loaded in the status bar (not a mock).
  await expect(page.getByTestId('status-engine')).toContainText('Engine: wasm');
  await page.screenshot({ path: out('shell-empty.png') });
});

test('gallery panel open (real engine)', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light', reducedMotion: 'reduce' });
  await page.goto('/');
  await page.addInitScript(() => {
    (window as unknown as Record<string, unknown>).showSaveFilePicker = undefined;
  });
  await page.getByTestId('open-gallery').click();
  await expect(page.getByTestId('gallery-panel')).toBeVisible();
  await expect(page.locator('.gallery-item')).toHaveCount(12);
  await expect(page.getByTestId('status-engine')).toContainText('Engine: wasm');
  await page.waitForTimeout(300);
  await page.screenshot({ path: out('gallery-panel.png') });
});

test('Balke-Pearl solved from the gallery, explain drawer, and evaluation on data', async ({
  page,
}) => {
  test.setTimeout(300_000);
  await page.emulateMedia({ colorScheme: 'light', reducedMotion: 'reduce' });
  await openGalleryCase(page, 'iv_ate');
  await expect(page.locator('.react-flow__node')).toHaveCount(3);
  await solveIvAte(page);
  await page.setViewportSize({ width: 1360, height: 1600 }); // tall enough for both term lists
  await page.waitForTimeout(500); // let React Flow finish fitView
  await page.screenshot({ path: out('gallery-solved.png') });

  // The explain drawer walks the five steps of sachs2023jcgs.
  await page.getByTestId('toggle-explain').click();
  await expect(page.getByTestId('pane-explain')).toBeVisible();
  await page.getByTestId('explain-step-1').click();
  await expect(page.getByTestId('response-types')).toBeVisible();
  await page.waitForTimeout(300);
  await page.screenshot({ path: out('gallery-explain.png') });
  await page.getByTestId('close-explain').click();

  // Evaluate on data: the CSV fixture gives the CLI's exact -1/5, 3/5.
  const buffer = readFileSync(new URL('./fixtures/iv_ate_data.csv', import.meta.url));
  const chooser = page.waitForEvent('filechooser');
  await page.getByTestId('csv-upload').click();
  await chooser.then((c) => c.setFiles({ name: 'iv_ate_data.csv', mimeType: 'text/csv', buffer }));
  await expect(page.getByTestId('csv-summary')).toContainText('iv_ate_data.csv');
  await page.getByTestId('evaluate-data').click();
  await expect(page.getByTestId('evaluation-result')).toBeVisible();
  await expect(page.getByTestId('eval-lower')).toHaveText('-1/5');
  await expect(page.getByTestId('eval-upper')).toHaveText('3/5');
  await page.waitForTimeout(300);
  await page.screenshot({ path: out('gallery-evaluate.png') });
});
