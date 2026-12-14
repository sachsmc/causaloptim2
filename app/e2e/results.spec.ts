import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';

// Card A4 acceptance, against the production build with the real WASM engine:
//  1. open the IV corpus case and compute: the bounds equal the engine JSON
//     (the actual terms, not only the counts — compared against the committed
//     `causaloptim2 solve --certificates --prune` fixture iv_ate_solve.json);
//  2. upload CSV fixtures: the numbers equal `causaloptim2 eval` CLI output
//     (-1/5, 3/5 for iv_ate_data.csv; 197/253, 21/23 for the counts table
//     iv_ate_counts.csv), the same via manual counts entry, and entered
//     probabilities that are not a distribution are flagged, not presented
//     as meaningful bounds;
//  3. export R code: the file content matches B1's CLI output
//     (e2e/fixtures/iv_ate_bounds.R, from `causaloptim2 export --format r`);
//  4. the δ plot renders for the X2 case (corpus/sensitivity/iv_defiers.cobound),
//     at the default probabilities (flat) and at user data (infeasible gaps
//     and CLI values [0, 2/5] for δ ≥ 3/5).

const IV_SYMS = [
  'p_X_0_Y_0__Z_0',
  'p_X_0_Y_0__Z_1',
  'p_X_0_Y_1__Z_0',
  'p_X_0_Y_1__Z_1',
  'p_X_1_Y_0__Z_0',
  'p_X_1_Y_0__Z_1',
  'p_X_1_Y_1__Z_0',
  'p_X_1_Y_1__Z_1',
];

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

async function uploadCsv(page: Page, fixture: string, name: string) {
  const buffer = readFileSync(new URL(fixture, import.meta.url));
  const chooser = page.waitForEvent('filechooser');
  await page.getByTestId('csv-upload').click();
  await (await chooser).setFiles({ name, mimeType: 'text/csv', buffer });
  await expect(page.getByTestId('csv-summary')).toContainText(name);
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
    await expect(page.getByTestId('lower-pruned')).toContainText('pruned');
    await expect(page.locator('[data-testid="bounds"] .katex').first()).toBeVisible();
    await expect(page.getByTestId('bounds')).toContainText('4 testable observable constraints');

    // …and the terms themselves, not only the counts: export JSON through the
    // UI and compare lower/upper (constants + coefficients) with the
    // committed CLI `solve --certificates --prune` fixture.
    const cli = JSON.parse(
      readFileSync(new URL('./fixtures/iv_ate_solve.json', import.meta.url), 'utf8'),
    ) as {
      lower: { terms: { constant: string; coefficients: Record<string, string> }[] };
      upper: { terms: { constant: string; coefficients: Record<string, string> }[] };
    };
    await page.getByTestId('export-json').click();
    const jsonOut = page.getByTestId('export-output');
    await expect(jsonOut).toBeVisible();
    const ui = JSON.parse(await jsonOut.inputValue()) as {
      lower: { terms: { constant: string; coefficients: Record<string, string> }[] };
      upper: { terms: { constant: string; coefficients: Record<string, string> }[] };
    };
    expect(ui.lower.terms.length).toBe(cli.lower.terms.length);
    expect(ui.upper.terms.length).toBe(cli.upper.terms.length);
    for (const side of ['lower', 'upper'] as const) {
      ui[side].terms.forEach((term, i) => {
        expect(term.constant).toBe(cli[side].terms[i]?.constant);
        expect(term.coefficients).toEqual(cli[side].terms[i]?.coefficients);
      });
    }

    // Certificates are off by default (they cost several times the solve); compute them
    // on demand from the result. Every term has a validity ✓.
    await page.getByTestId('compute-certificates').click();
    await expect(page.getByTestId('cert-validity-lower-0')).toHaveText('✓', { timeout: 60_000 });
    await expect(page.getByTestId('cert-validity-upper-7')).toHaveText('✓');

    // CSV upload → numbers equal `causaloptim2 eval --exact` on the fixture.
    await uploadCsv(page, './fixtures/iv_ate_data.csv', 'iv_ate_data.csv');
    await expect(page.getByTestId('csv-summary')).toContainText('10 rows');
    await page.getByTestId('evaluate-data').click();
    await expect(page.getByTestId('evaluation-result')).toBeVisible();
    await expect(page.getByTestId('eval-lower')).toHaveText('-1/5');
    await expect(page.getByTestId('eval-upper')).toHaveText('3/5');
    await expect(page.getByTestId('evaluation-result')).toContainText('term 5');
    await expect(page.getByTestId('evaluation-result')).toContainText('term 4');
    await expect(page.getByTestId('evaluation-valid')).toBeVisible();

    // Sharpness witness at the data: certify_at on the CSV's *empirical*
    // probabilities (label says your data; engine tags the witness origin).
    await expect(page.getByTestId('witness-at-data-origin-label')).toContainText('your data');
    await page.getByTestId('witness-at-data').click();
    await expect(page.getByTestId('witness-at-data-result')).toBeVisible({ timeout: 60_000 });
    await expect(page.getByTestId('witness-origin-lower-5')).toHaveText('data');
    await expect(page.getByTestId('witness-origin-upper-4')).toHaveText('data');
    await expect(page.getByTestId('witness-at-data-result')).toContainText('lower');

    // Counts CSV → the engine's counts input (197/253, 21/23 per the CLI).
    await uploadCsv(page, './fixtures/iv_ate_counts.csv', 'iv_ate_counts.csv');
    await expect(page.getByTestId('csv-summary')).toContainText('counts table');
    await page.getByTestId('evaluate-data').click();
    await expect(page.getByTestId('evaluation-result')).toBeVisible();
    await expect(page.getByTestId('eval-lower')).toHaveText('197/253');
    await expect(page.getByTestId('eval-upper')).toHaveText('21/23');
    await expect(page.getByTestId('evaluation-valid')).toBeVisible();
    // The witness at the data now uses the counts CSV's empirical probabilities.
    await expect(page.getByTestId('certificates')).toContainText('your data');

    // Bootstrap on count data: replicates are reported (succeeded/invalid/failed).
    await page.getByTestId('bootstrap-toggle').check();
    await page.getByTestId('bootstrap-b').fill('10');
    await page.getByTestId('evaluate-data').click();
    await expect(page.getByTestId('bootstrap-interval')).toBeVisible({ timeout: 120_000 });
    await expect(page.getByTestId('bootstrap-interval')).toContainText('succeeded');
    await expect(page.getByTestId('bootstrap-interval')).toContainText('invalid');

    // Manual counts entry: the same cells as iv_ate_counts.csv, entered by
    // hand, evaluated through the engine's counts input.
    await page.getByTestId('csv-summary').getByRole('button', { name: 'Remove CSV' }).click();
    await page.getByTestId('entry-mode-counts').click();
    const counts: Record<string, string> = {
      p_X_0_Y_0__Z_0: '20',
      p_X_0_Y_1__Z_0: '1',
      p_X_1_Y_0__Z_0: '1',
      p_X_1_Y_1__Z_0: '1',
      p_X_0_Y_0__Z_1: '1',
      p_X_0_Y_1__Z_1: '1',
      p_X_1_Y_0__Z_1: '1',
      p_X_1_Y_1__Z_1: '30',
    };
    for (const [sym, value] of Object.entries(counts)) {
      await page.getByTestId(`count-${sym}`).fill(value);
    }
    await page.getByTestId('evaluate-data').click();
    await expect(page.getByTestId('evaluation-result')).toBeVisible();
    await expect(page.getByTestId('eval-lower')).toHaveText('197/253');
    await expect(page.getByTestId('eval-upper')).toHaveText('21/23');
    await expect(page.getByTestId('evaluation-valid')).toBeVisible();

    // Entered values that are not probabilities (1..8) are flagged as
    // probability_violations; the bounds are not presented as meaningful.
    await page.getByTestId('entry-mode-probabilities').click();
    for (const [i, sym] of IV_SYMS.entries()) {
      await page.getByTestId(`prob-${sym}`).fill(String(i + 1));
    }
    await page.getByTestId('evaluate-data').click();
    await expect(page.getByTestId('evaluation-probability-violations')).toBeVisible();
    await expect(page.getByTestId('evaluation-probability-violations')).toContainText(
      'not meaningful',
    );

    // R export matches B1's CLI output byte for byte.
    const expectedR = readFileSync(new URL('./fixtures/iv_ate_bounds.R', import.meta.url), 'utf8');
    await page.getByTestId('export-r').click();
    const output = page.getByTestId('export-output');
    await expect(output).toBeVisible();
    await expect.poll(async () => output.inputValue()).toBe(expectedR);
  });

  test('the δ plot renders for the X2 defiers case, flat by default and structured at user data', async ({
    page,
  }) => {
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
    await expect(page.getByTestId('sensitivity-probs-origin')).toContainText('default');

    // Enter a distribution with defier evidence (the cli_delta2 fixture):
    // at δ ≤ 1/2 the joint point is infeasible, at δ ≥ 3/5 the bounds are
    // [0, 2/5]. Evaluate once (this reports the data), then the plot must
    // recompute at the user's data and show gaps + those values.
    const probs: Record<string, string> = {
      p_X_0_Y_0__Z_0: '1/10',
      p_X_0_Y_1__Z_0: '1/10',
      p_X_1_Y_0__Z_0: '1/5',
      p_X_1_Y_1__Z_0: '3/5',
      p_X_0_Y_0__Z_1: '2/5',
      p_X_0_Y_1__Z_1: '2/5',
      p_X_1_Y_0__Z_1: '1/10',
      p_X_1_Y_1__Z_1: '1/10',
    };
    for (const [sym, value] of Object.entries(probs)) {
      await page.getByTestId(`prob-${sym}`).fill(value);
    }
    await page.getByTestId('param-delta').fill('3/5');
    await page.getByTestId('evaluate-data').click();
    await expect(page.getByTestId('evaluation-result')).toBeVisible();
    await expect(page.getByTestId('eval-lower')).toHaveText('0');
    await expect(page.getByTestId('eval-upper')).toHaveText('2/5');

    await expect(page.getByTestId('sensitivity-probs-origin')).toContainText('your data');
    await expect(page.getByTestId('sensitivity-table')).toContainText('infeasible');
    await expect(page.getByTestId('sensitivity-table')).toContainText('2/5');
    await expect(page.getByTestId('sensitivity-gap-0')).toBeVisible();
  });
});
