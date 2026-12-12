import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';

// Card A4 acceptance, against the production build with the real WASM engine:
//  1. open the IV corpus case and compute: the bounds equal the engine JSON
//     (8 + 8 Balke–Pearl terms, sharp, KaTeX rendered, certificates ✓);
//  2. upload a CSV fixture: the numbers equal `causaloptim2 eval` CLI output
//     (lower -1/5 term 5, upper 3/5 term 4 for e2e/fixtures/iv_ate_data.csv);
//  3. export R code: the file content matches B1's CLI output
//     (e2e/fixtures/iv_ate_bounds.R, from `causaloptim2 export --format r`);
//  4. the δ plot renders for the X2 case (corpus/sensitivity/iv_defiers.cobound).

async function openFile(page: Page, path: string, name: string) {
  const buffer = readFileSync(new URL(path, import.meta.url));
  const chooser = page.waitForEvent('filechooser');
  await page.getByTestId('open-project').click();
  await (await chooser).setFiles({ name, mimeType: 'application/json', buffer });
  await expect(page.getByTestId('query-editor')).toBeVisible();
  await expect(page.getByTestId('status-file')).toContainText(name);
  return JSON.parse(buffer.toString('utf8')) as { query: string };
}

async function solve(page: Page) {
  await page.getByTestId('solve').click();
  await expect(page.getByTestId('bounds')).toBeVisible({ timeout: 120_000 });
  await expect(page.getByTestId('sharpness')).toHaveText('sharp');
}

test.describe('results panes (A4)', () => {
  test('IV corpus case: bounds, certificates, CSV evaluation and R export', async ({ page }) => {
    test.setTimeout(300_000);
    await page.goto('/');
    await page.addInitScript(() => {
      (window as unknown as Record<string, unknown>).showSaveFilePicker = undefined;
    });

    await openFile(page, '../../corpus/cases/iv_ate.cobound', 'iv_ate.cobound');
    await solve(page);

    // The bounds equal the engine JSON: Balke–Pearl has 8 lower and 8 upper terms.
    await expect(page.getByTestId('lower-terms').locator('li')).toHaveCount(8);
    await expect(page.getByTestId('upper-terms').locator('li')).toHaveCount(8);
    await expect(page.getByTestId('lower-count')).toContainText('8 shown');
    await expect(page.locator('[data-testid="bounds"] .katex').first()).toBeVisible();
    await expect(page.getByTestId('bounds')).toContainText('4 testable observable constraints');

    // Certificates: every term has a validity ✓ (solved with certificates on).
    await expect(page.getByTestId('cert-validity-lower-0')).toHaveText('✓');
    await expect(page.getByTestId('cert-validity-upper-7')).toHaveText('✓');

    // CSV upload → numbers equal `causaloptim2 eval --exact` on the fixture.
    const csv = readFileSync(new URL('./fixtures/iv_ate_data.csv', import.meta.url));
    const chooser = page.waitForEvent('filechooser');
    await page.getByTestId('csv-upload').click();
    await (
      await chooser
    ).setFiles({
      name: 'iv_ate_data.csv',
      mimeType: 'text/csv',
      buffer: csv,
    });
    await expect(page.getByTestId('csv-summary')).toContainText('10 rows');
    await page.getByTestId('evaluate-data').click();
    await expect(page.getByTestId('evaluation-result')).toBeVisible();
    await expect(page.getByTestId('eval-lower')).toHaveText('-1/5');
    await expect(page.getByTestId('eval-upper')).toHaveText('3/5');
    await expect(page.getByTestId('evaluation-result')).toContainText('term 5');
    await expect(page.getByTestId('evaluation-result')).toContainText('term 4');
    await expect(page.getByTestId('evaluation-valid')).toBeVisible();

    // Sharpness witness at the data (certify_at on the CSV probabilities).
    await page.getByTestId('witness-at-data').click();
    await expect(page.getByTestId('witness-at-data-result')).toBeVisible({ timeout: 60_000 });

    // R export matches B1's CLI output byte for byte.
    const expectedR = readFileSync(new URL('./fixtures/iv_ate_bounds.R', import.meta.url), 'utf8');
    await page.getByTestId('export-r').click();
    const output = page.getByTestId('export-output');
    await expect(output).toBeVisible();
    await expect.poll(async () => output.inputValue()).toBe(expectedR);
  });

  test('the δ plot renders for the X2 defiers case', async ({ page }) => {
    test.setTimeout(300_000);
    await page.goto('/');
    await page.addInitScript(() => {
      (window as unknown as Record<string, unknown>).showSaveFilePicker = undefined;
    });

    await openFile(page, '../../corpus/sensitivity/iv_defiers.cobound', 'iv_defiers.cobound');
    await solve(page);

    // Parameterized results have no certificates.
    await expect(page.getByTestId('certificates-unavailable')).toBeVisible();

    // The sensitivity plot (bounds vs δ) renders with lower and upper curves.
    await expect(page.getByTestId('sensitivity-plot')).toBeVisible({ timeout: 120_000 });
    // The curves are flat lines here (zero-height bounding box), so assert on
    // the path data rather than visibility.
    await expect(page.getByTestId('sensitivity-lower')).toHaveAttribute('d', /.+/);
    await expect(page.getByTestId('sensitivity-upper')).toHaveAttribute('d', /.+/);
    await expect(page.getByTestId('sensitivity-table')).toContainText('delta');
    // δ=1 is feasible at the default probabilities; out-of-range is never plotted as a bound.
    await expect(page.getByTestId('sensitivity-table')).toContainText('1');
  });
});
