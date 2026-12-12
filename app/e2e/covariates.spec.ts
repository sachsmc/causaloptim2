import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';

// Card V3 acceptance, against the production build with the real WASM engine:
//  1. open the Jonzon et al. setting (e) IV + binary-S model
//     (crates/co-cov/tests/data/jonzon_e.cobound), upload an S-column CSV and run
//     the covariate analysis: the three bounds at the data equal the engine JSON
//     (`causaloptim2 covariates ... --data jonzon_e_data.csv --format json --exact`
//     gives cm [-425/1404, 451/702], ca [-428/1431, 20219/31482],
//     co [-19/78, 451/702]), and the audits render;
//  2. on the Figure 4 model (jonzon_fig4.cobound), co is unavailable and the
//     reason (Q120 diagnostics) is shown.

async function openFile(page: Page, path: string, name: string) {
  const buffer = readFileSync(new URL(path, import.meta.url));
  const chooser = page.waitForEvent('filechooser');
  await page.getByTestId('open-project').click();
  await (await chooser).setFiles({ name, mimeType: 'application/json', buffer });
  await expect(page.getByTestId('query-editor')).toBeVisible();
  await expect(page.getByTestId('status-file')).toContainText(name);
}

async function uploadCsv(page: Page, fixture: string, name: string) {
  const buffer = readFileSync(new URL(fixture, import.meta.url));
  const chooser = page.waitForEvent('filechooser');
  await page.getByTestId('cov-data-upload').click();
  await (await chooser).setFiles({ name, mimeType: 'text/csv', buffer });
  await expect(page.getByTestId('cov-data-summary')).toContainText(name);
}

test.describe('covariate workflow (V3)', () => {
  test('IV + binary S: cm/ca/co at the data, audits', async ({ page }) => {
    test.setTimeout(300_000);
    await page.goto('/');
    await page.addInitScript(() => {
      (window as unknown as Record<string, unknown>).showSaveFilePicker = undefined;
    });

    await openFile(page, '../../crates/co-cov/tests/data/jonzon_e.cobound', 'jonzon_e.cobound');
    await expect(page.getByTestId('covariate-pane')).toBeVisible();
    // S is in the opened DAG, so the role is placed.
    await expect(page.getByTestId('cov-role-placed')).toBeChecked();

    await uploadCsv(page, './fixtures/jonzon_e_data.csv', 'jonzon_e_data.csv');
    await page.getByTestId('cov-samples').fill('10');
    await page.getByTestId('cov-run').click();

    // The three bounds at the data equal the engine JSON.
    await expect(page.getByTestId('cov-cm-atdata')).toBeVisible({ timeout: 120_000 });
    await expect(page.getByTestId('cov-cm-atdata')).toHaveText('[-425/1404, 451/702]');
    await expect(page.getByTestId('cov-ca-atdata')).toHaveText('[-428/1431, 20219/31482]');
    await expect(page.getByTestId('cov-co-atdata')).toHaveText('[-19/78, 451/702]');
    await expect(page.getByTestId('cov-ca-strata')).toBeVisible();
    await expect(page.getByTestId('cov-hint')).toContainText('hint, not a guarantee');

    // The audit view renders: verdicts, validity and sharpness.
    await expect(page.getByTestId('covariate-audits')).toBeVisible();
    await expect(page.getByTestId('cov-verdict-ordering')).toContainText('co ⊆');
    await expect(page.getByTestId('cov-validity-ok')).toBeVisible();
  });

  test('Figure 4: co unavailable with its reason', async ({ page }) => {
    test.setTimeout(300_000);
    await page.goto('/');
    await page.addInitScript(() => {
      (window as unknown as Record<string, unknown>).showSaveFilePicker = undefined;
    });

    await openFile(
      page,
      '../../crates/co-cov/tests/data/jonzon_fig4.cobound',
      'jonzon_fig4.cobound',
    );
    await page.getByTestId('cov-samples').fill('10');
    await page.getByTestId('cov-run').click();

    await expect(page.getByTestId('cov-co-unavailable')).toBeVisible({ timeout: 120_000 });
    await expect(page.getByTestId('cov-co-reason')).toContainText('co unavailable in 2.0');
    await expect(page.getByTestId('cov-co-unavailable')).toContainText('Q120');
    await expect(page.getByTestId('cov-sharpness-na')).toBeVisible();
  });
});
