import { expect, test, type Page } from '@playwright/test';

// Card A3 acceptance: 10 corpus queries typed into the editor show no
// diagnostics and render a KaTeX preview; a malformed input shows a
// diagnostic at the correct span. Runs against the production build with
// the real WASM engine (spec/api.md §12 `parse`, UTF-16 spans).

const CORPUS_QUERIES = [
  'p{Y(X = 1) = 1} - p{Y(X = 0) = 1}',
  'ATE(X -> Y)',
  'p{Y(X = 1) = 1}',
  'p{X(Z = 1) = 1; X(Z = 0) = 0}',
  'p{X(Z = 1) = 1; X(Z = 0) = 0} - p{X(Z = 1) = 0; X(Z = 0) = 1}',
  '2*p{Y(X = 1) = 1} - p{Y(X = 0) = 1}',
  '1/2*p{Y(X = 1) = 1} + 1/2*p{Y(X = 0) = 1}',
  'PNS(X -> Y)',
  '(p{Y(X = 1) = 1} - p{Y(X = 0) = 1})',
  'p{Y(X(Z = 1)) = 1} - p{Y(X(Z = 0)) = 1}',
];

async function openBalkePearl(page: Page) {
  await page.goto('/');
  await page.getByText('Examples', { exact: true }).click();
  await page.getByTestId('example-balke-pearl').click();
  await expect(page.getByTestId('query-editor')).toBeVisible();
}

async function setQueryText(page: Page, text: string) {
  await page.getByTestId('query-editor').click();
  await page.keyboard.press('Control+a');
  await page.keyboard.press('Backspace');
  await page.keyboard.type(text);
}

test.describe('query editor (A3)', () => {
  test('10 corpus queries show no diagnostics and render a preview', async ({ page }) => {
    await openBalkePearl(page);

    for (const query of CORPUS_QUERIES) {
      await setQueryText(page, query);
      // The preview is built from the Lezer tree and updates immediately.
      await expect(page.getByTestId('query-preview')).toBeVisible();
      await expect(page.locator('.katex').first()).toBeVisible();
      await expect(page.getByTestId('query-english')).not.toBeEmpty();
      // Engine diagnostics are debounced (250 ms) — give the parse time to
      // land, then assert there are no error diagnostics for this text.
      await page.waitForTimeout(700);
      await expect(page.locator('[data-testid="diagnostic"].sev-error')).toHaveCount(0);
      await expect(page.getByTestId('query-editor')).toContainText(query.slice(0, 10));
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
