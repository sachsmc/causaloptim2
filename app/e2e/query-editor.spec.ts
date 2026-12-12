import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';

// Card A3 acceptance: 10+ corpus queries typed into the editor show no
// diagnostics and render a KaTeX preview; a malformed input shows a
// diagnostic at the correct span. Runs against the production build with
// the real WASM engine (spec/api.md §12 `parse`, UTF-16 spans).
//
// The corpus test opens real `corpus/cases/*.cobound` files through the
// open-project file chooser (as project-files.spec.ts does), retypes each
// file's query, and asserts the editor text equals it. "No diagnostics"
// is asserted only after the positive parse signal: the preview's
// `data-parsed-text` attribute equals the query, which QueryPane sets
// only when the engine's `parse` has returned for that exact text — so
// the check cannot pass vacuously before the engine answers.

const CORPUS_CASES = [
  'hyperarc_iv',
  'iv_complier_defier',
  'rj_med_cde0',
  'med_xleft_explicit',
  'rj_med_nde0',
  'iv_med_explicit',
  'confounded_x3_2v1',
  'iv_y3_true',
  'med_cde',
  'med_nde_arvid',
  'med_total',
];

async function openBalkePearl(page: Page) {
  await page.goto('/');
  await page.getByText('Examples', { exact: true }).click();
  await page.getByTestId('example-balke-pearl').click();
  await expect(page.getByTestId('query-editor')).toBeVisible();
}

async function openCorpusCase(page: Page, id: string) {
  const buffer = readFileSync(new URL(`../../corpus/cases/${id}.cobound`, import.meta.url));
  const chooser = page.waitForEvent('filechooser');
  await page.getByTestId('open-project').click();
  await (await chooser).setFiles({ name: `${id}.cobound`, mimeType: 'application/json', buffer });
  await expect(page.getByTestId('query-editor')).toBeVisible();
  await expect(page.getByTestId('status-file')).toContainText(`${id}.cobound`);
  return JSON.parse(buffer.toString('utf8')) as { query: string };
}

async function editorText(page: Page): Promise<string> {
  return page.getByTestId('query-editor').evaluate((el) => {
    const v = el.closest('.cm-editor');
    return [...v!.querySelectorAll('.cm-line')].map((l) => l.textContent).join('\n');
  });
}

async function setQueryText(page: Page, text: string) {
  await page.getByTestId('query-editor').click();
  await page.keyboard.press('Control+a');
  await page.keyboard.press('Backspace');
  await page.keyboard.type(text);
  await page.keyboard.press('Escape'); // close any completion popup
}

test.describe('query editor (A3)', () => {
  test('11 corpus queries show no diagnostics and render a preview', async ({ page }) => {
    test.setTimeout(180_000);
    await page.goto('/');
    await page.addInitScript(() => {
      (window as unknown as Record<string, unknown>).showSaveFilePicker = undefined;
    });

    for (const id of CORPUS_CASES) {
      const doc = await openCorpusCase(page, id);
      const query = doc.query;
      // Loading the file puts its query in the editor; retype it exactly.
      await expect.poll(() => editorText(page)).toBe(query);
      await setQueryText(page, query);
      await expect.poll(() => editorText(page)).toBe(query);

      // Positive signal: the engine parse for this exact text has returned.
      const preview = page.getByTestId('query-preview');
      await expect(preview).toBeVisible();
      await expect(preview).toHaveAttribute('data-parsed-text', query);
      // Now — and only now — assert no error diagnostics for this text.
      await expect(page.locator('[data-testid="diagnostic"].sev-error')).toHaveCount(0);
      await expect(preview.locator('.katex').first()).toBeVisible();
      await expect(page.getByTestId('query-english')).not.toBeEmpty();
      await expect.poll(() => editorText(page)).toBe(query);
    }
  });

  test('a malformed input shows a diagnostic at the correct span', async ({ page }) => {
    await openBalkePearl(page);
    await setQueryText(page, 'p{Y(X = ) = 1}');

    // The engine reports Q003 "expected a level, found `)`" with span [8, 9):
    // the inline marker must cover exactly the `)` character.
    await expect(page.getByRole('list', { name: 'Query diagnostics' })).toContainText('Q003');
    const marker = page.locator('.cm-lintRange-error').first();
    await expect(marker).toHaveCount(1);
    await expect(marker).toHaveText(')');
    // And the preview disappears for text that does not parse.
    await expect(page.getByTestId('query-preview')).toHaveCount(0);
  });

  test('templates fill the editor and OnlyR explains itself', async ({ page }) => {
    await openBalkePearl(page);
    await expect(page.getByTestId('only-r-badge')).toContainText('OnlyR');

    await page.getByTestId('template-complier').click();
    await expect(page.getByTestId('query-editor')).toContainText('p{X(Z = 1) = 1; X(Z = 0) = 0}');
    await expect(page.getByTestId('query-preview')).toBeVisible();

    // No mediator in Balke-Pearl: CDE is disabled with a reason.
    await expect(page.getByTestId('template-cde')).toBeDisabled();
    await expect(page.getByTestId('template-cde')).toHaveAttribute('title', /mediator/);
  });

  test('constraints can be added, read back and removed', async ({ page }) => {
    await openBalkePearl(page);
    await page.getByTestId('constraint-add').click();
    const editor = page.getByTestId('constraint-editor-0');
    await expect(editor).toBeVisible();
    await expect(page.getByTestId('constraint-summary-0')).toContainText('Empty constraint.');

    await editor.click();
    await page.keyboard.type('X(Z = 1) >= X(Z = 0)');
    await expect(page.getByTestId('constraint-summary-0')).toContainText('removes defiers');

    await page.getByTestId('constraint-remove-0').click();
    await expect(editor).toHaveCount(0);
  });
});
