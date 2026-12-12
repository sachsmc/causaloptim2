import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';

// Card A5 acceptance, against the production build with the real WASM engine:
//  1. the explain drawer walks all 5 steps on the IV case; every step shows a
//     paper proposition and a Lean link to the Verso site;
//  2. the methodologist panel exports P, alpha and the LP (CSV/JSON), the LP
//     as cdd .ine (parsed back by co-poly: crates/co-engine/tests/
//     lp_export_roundtrip.rs) and MPS after evaluating data.

async function openFile(page: Page, path: string, name: string) {
  const buffer = readFileSync(new URL(path, import.meta.url));
  const chooser = page.waitForEvent('filechooser');
  await page.getByTestId('open-project').click();
  await (await chooser).setFiles({ name, mimeType: 'application/json', buffer });
  await expect(page.getByTestId('query-editor')).toBeVisible();
  await expect(page.getByTestId('status-file')).toContainText(name);
}

test.describe('explain mode and methodologist panel (A5)', () => {
  test('walks all five explain steps on the IV case, each with citation and Lean link', async ({
    page,
  }) => {
    test.setTimeout(300_000);
    await page.goto('/');
    await page.addInitScript(() => {
      (window as unknown as Record<string, unknown>).showSaveFilePicker = undefined;
    });

    await openFile(page, '../../corpus/cases/iv_ate.cobound', 'iv_ate.cobound');
    await page.getByTestId('toggle-explain').click();
    await expect(page.getByTestId('pane-explain')).toBeVisible();

    const propositions = [
      'Proposition 1',
      'Proposition 2',
      'Proposition 3',
      'Proposition 4',
      'Section 5',
    ];
    for (let step = 1; step <= 5; step++) {
      await page.getByTestId(`explain-step-${step}`).click();
      await expect(page.getByTestId(`explain-panel-${step}`)).toBeVisible({ timeout: 120_000 });
      await expect(page.getByTestId(`explain-progress`)).toContainText(`Step ${step} of 5`);
      const citations = page.getByTestId(`explain-citations-${step}`);
      await expect(citations).toContainText(propositions[step - 1] ?? '');
      const links = citations.locator('a');
      await expect(links.first()).toBeVisible();
      const href = await links.first().getAttribute('href');
      expect(href).toContain('https://sachsmc.github.io/causaloptim-lean/CausalOptim/');
      expect(href).toContain('#CausalOptim___');
    }

    // Step data on the real engine:
    await page.getByTestId('explain-step-1').click();
    await expect(page.getByTestId('response-types')).toBeVisible();
    await expect(page.getByTestId('response-types')).toContainText('complier');

    await page.getByTestId('explain-step-2').click();
    await expect(page.getByTestId('p-heatmap')).toBeVisible();
    await expect(page.getByTestId('p-heatmap')).toContainText('8 rows × 16 columns, 32 ones');

    await page.getByTestId('explain-step-3').click();
    await expect(page.getByTestId('alpha-table')).toBeVisible();

    await page.getByTestId('explain-step-4').click();
    await expect(page.getByTestId('lp')).toBeVisible();

    await page.getByTestId('explain-step-5').click();
    await expect(page.getByTestId('dual-vertices-lower')).toBeVisible();
    await expect(page.getByTestId('dual-lower')).toContainText('8 dual vertices');
    await expect(page.getByTestId('dual-upper')).toContainText('8 dual vertices');

    // Concrete vertex -> term pairs (checked against `causaloptim2 matrices
    // corpus/cases/iv_ate.cobound --format json`: lower vertex 0 is
    // (0, 1, 0, 0, 0, -1, -1, -1, 0) over the coordinates
    // [1, p_X_0_Y_0__Z_0, ..., p_X_1_Y_1__Z_1] and yields term 5).
    const lowerRow = page
      .getByTestId('dual-vertices-lower')
      .locator('tr', { hasText: '(0, 1, 0, 0, 0, -1, -1, -1, 0)' });
    await expect(lowerRow).toContainText(
      'p_X_0_Y_0__Z_0 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_1',
    );
    // Upper vertex 0 is (1, 0, 0, -1, 0, 0, -1, 0, 0) and yields term 5:
    // 1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_1.
    const upperRow = page
      .getByTestId('dual-vertices-upper')
      .locator('tr', { hasText: '(1, 0, 0, -1, 0, 0, -1, 0, 0)' });
    await expect(upperRow).toContainText('1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_1');

    // Next/Back walk as well.
    await page.getByTestId('explain-back').click();
    await expect(page.getByTestId('explain-panel-4')).toBeVisible();
    await page.getByTestId('close-explain').click();
    await expect(page.getByTestId('pane-explain')).toHaveCount(0);
  });

  test('methodologist panel: P/alpha/LP exports, .ine, MPS after data, bundle', async ({
    page,
  }) => {
    test.setTimeout(300_000);
    await page.goto('/');
    await page.addInitScript(() => {
      (window as unknown as Record<string, unknown>).showSaveFilePicker = undefined;
    });

    await openFile(page, '../../corpus/cases/iv_ate.cobound', 'iv_ate.cobound');
    await page.getByTestId('solve').click();
    await expect(page.getByTestId('bounds')).toBeVisible({ timeout: 120_000 });
    await expect(page.getByTestId('methodologist')).toBeVisible();

    const output = page.getByTestId('methodologist-output');

    await page.getByTestId('methodologist-p-csv').click();
    await expect(output).toBeVisible();
    await expect.poll(async () => output.inputValue()).toContain('p_X_0_Y_0__Z_0');

    await page.getByTestId('methodologist-alpha-csv').click();
    await expect.poll(async () => output.inputValue()).toContain('response_type,alpha');

    await page.getByTestId('methodologist-lp-json').click();
    await expect.poll(async () => output.inputValue()).toContain('A_eq');

    // The exported .ine is byte-identical to the committed native engine
    // export fixtures (both sides); lp_export_roundtrip.rs parses those same
    // fixture files back with co-poly.
    const lowerIne = readFileSync(new URL('./fixtures/iv_ate_lower.ine', import.meta.url), 'utf8');
    const upperIne = readFileSync(new URL('./fixtures/iv_ate_upper.ine', import.meta.url), 'utf8');
    await page.getByTestId('methodologist-lp-ine').click();
    await expect.poll(async () => output.inputValue()).toBe(lowerIne);
    await page.getByTestId('methodologist-side').selectOption('upper');
    await page.getByTestId('methodologist-lp-ine').click();
    await expect.poll(async () => output.inputValue()).toBe(upperIne);
    await page.getByTestId('methodologist-side').selectOption('lower');

    // MPS needs probabilities at the data: refused before evaluation…
    await page.getByTestId('methodologist-lp-mps').click();
    await expect(page.getByTestId('methodologist-error')).toBeVisible();

    // …and works after entering uniform probabilities and evaluating.
    for (const sym of [
      'p_X_0_Y_0__Z_0',
      'p_X_0_Y_0__Z_1',
      'p_X_0_Y_1__Z_0',
      'p_X_0_Y_1__Z_1',
      'p_X_1_Y_0__Z_0',
      'p_X_1_Y_0__Z_1',
      'p_X_1_Y_1__Z_0',
      'p_X_1_Y_1__Z_1',
    ]) {
      await page.getByTestId(`prob-${sym}`).fill('1/8');
    }
    await page.getByTestId('evaluate-data').click();
    await expect(page.getByTestId('evaluation-result')).toBeVisible();
    await page.getByTestId('methodologist-lp-mps').click();
    await expect.poll(async () => output.inputValue()).toContain('OBJSENSE');

    // The bundle downloads as a zip with provenance.
    const download = page.waitForEvent('download');
    await page.getByTestId('methodologist-bundle').click();
    const dl = await download;
    expect(dl.suggestedFilename()).toBe('causaloptim2-bundle.zip');
  });
});
