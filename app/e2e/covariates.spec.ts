import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';

// Card V3 acceptance, against the production build with the real WASM engine:
//  1. open the Jonzon et al. setting (e) IV + binary-S model
//     (crates/co-cov/tests/data/jonzon_e.cobound), upload an S-column CSV
//     (jonzon_e_data.csv, which violates co's observable constraints) and run
//     the covariate analysis: the three bounds at the data equal the engine
//     JSON (`causaloptim2 covariates ... --data jonzon_e_data.csv --format
//     json --exact` gives cm [-425/1404, 451/702],
//     ca [-428/1431, 20219/31482], co [-19/78, 451/702]), the co column is
//     flagged as not meaningful and the gaps are withheld, and the audits
//     render;
//  2. with the co-compatible uniform CSV (jonzon_e_uniform.csv) no violation
//     is flagged and the gaps are shown;
//  3. with the ancillary role although S is in the DAG, co is not applicable
//     and the at-data cm/ca equal the CLI ancillary run (anc.json in the
//     review evidence: cm [-425/1404, 451/702], ca [-428/1431, 20219/31482]);
//  4. on the Figure 4 model (jonzon_fig4.cobound), co is unavailable and the
//     reason (Q120 diagnostics) is shown, and the validity counterexample is
//     rendered as bound vs truth (cm_upper = 623/12087 vs true 34/553).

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
    // Guarantee label and engine reasons for ca.
    await expect(page.getByTestId('cov-ca-sharpness')).toContainText('valid_not_guaranteed_sharp');
    await expect(page.getByTestId('cov-ca-guarantee')).toContainText('proposition1');
    await expect(page.getByTestId('cov-ca-guarantee')).toContainText('proposition2');

    // The data violate co's observable constraints: the co column is flagged
    // as not meaningful and the at-data gaps are withheld.
    await expect(page.getByTestId('cov-co-violations')).toContainText('not meaningful');
    await expect(page.getByTestId('cov-gaps-withheld')).toBeVisible();
    await expect(page.getByTestId('cov-gaps')).toHaveCount(0);
    await expect(page.getByTestId('cov-cm-violations')).toHaveCount(0);
    await expect(page.getByTestId('cov-ca-violations')).toHaveCount(0);

    // The audit view renders: verdicts, validity and sharpness.
    await expect(page.getByTestId('covariate-audits')).toBeVisible();
    await expect(page.getByTestId('cov-verdict-ordering')).toContainText('co ⊆');
    await expect(page.getByTestId('cov-validity-ok')).toBeVisible();
    // The D1 pointwise-vs-uniform fragment is shown with the sharpness audit.
    await expect(page.getByTestId('cov-sharpness-fragment')).toContainText('uniformly sharp');
  });

  test('IV + binary S with co-compatible data: no flag and gaps shown', async ({ page }) => {
    test.setTimeout(300_000);
    await page.goto('/');
    await page.addInitScript(() => {
      (window as unknown as Record<string, unknown>).showSaveFilePicker = undefined;
    });

    await openFile(page, '../../crates/co-cov/tests/data/jonzon_e.cobound', 'jonzon_e.cobound');
    await uploadCsv(page, './fixtures/jonzon_e_uniform.csv', 'jonzon_e_uniform.csv');
    await page.getByTestId('cov-samples').fill('10');
    await page.getByTestId('cov-run').click();

    await expect(page.getByTestId('cov-co-atdata')).toBeVisible({ timeout: 120_000 });
    // The uniform CSV satisfies co's observable constraints: no warning.
    await expect(page.getByTestId('cov-co-violations')).toHaveCount(0);
    await expect(page.getByTestId('cov-cm-violations')).toHaveCount(0);
    await expect(page.getByTestId('cov-ca-violations')).toHaveCount(0);
    // The signed gaps are shown with the engine convention.
    await expect(page.getByTestId('cov-gaps')).toContainText(
      'positive means ca is wider, negative means ca is narrower',
    );
  });

  test('IV + binary S, ancillary role: co not applicable', async ({ page }) => {
    test.setTimeout(300_000);
    await page.goto('/');
    await page.addInitScript(() => {
      (window as unknown as Record<string, unknown>).showSaveFilePicker = undefined;
    });

    await openFile(page, '../../crates/co-cov/tests/data/jonzon_e.cobound', 'jonzon_e.cobound');
    // S is in the DAG, but the ancillary role must give the ancillary
    // analysis (base model + levels): the engine answers co not_applicable.
    await page.getByTestId('cov-role-ancillary').click();
    await expect(page.getByTestId('cov-role-ancillary')).toBeChecked();
    await uploadCsv(page, './fixtures/jonzon_e_data.csv', 'jonzon_e_data.csv');
    await page.getByTestId('cov-samples').fill('10');
    await page.getByTestId('cov-run').click();

    await expect(page.getByTestId('cov-cm-atdata')).toBeVisible({ timeout: 120_000 });
    await expect(page.getByTestId('cov-cm-atdata')).toHaveText('[-425/1404, 451/702]');
    await expect(page.getByTestId('cov-ca-atdata')).toHaveText('[-428/1431, 20219/31482]');
    await expect(page.getByTestId('cov-co-not-applicable')).toContainText('not applicable');
    await expect(page.getByTestId('cov-co-atdata')).toHaveCount(0);
    await expect(page.getByTestId('cov-verdict-validity')).toContainText('role ancillary');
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
    // The validity counterexample is rendered as bound vs truth.
    await expect(page.getByTestId('cov-validity-counterexample')).toContainText('cm_upper');
    await expect(page.getByTestId('cov-validity-counterexample')).toContainText('623/12087');
    await expect(page.getByTestId('cov-validity-counterexample')).toContainText('34/553');
    // The cm reasons from the engine are shown.
    await expect(page.getByTestId('cov-cm-reasons')).toContainText('l_confounding_added');
  });
});
