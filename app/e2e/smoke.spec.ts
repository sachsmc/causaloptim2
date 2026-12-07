import { expect, test } from '@playwright/test';

test.describe('shell smoke test (web build)', () => {
  test('renders the layout, the WASM engine and the theme switch', async ({ page }) => {
    await page.goto('/');
    await expect(page).toHaveTitle('causaloptim2');
    await expect(page.getByRole('heading', { level: 1, name: 'causaloptim2' })).toBeVisible();
    for (const name of ['Graph', 'Query', 'Constraints', 'Results']) {
      await expect(page.getByRole('region', { name })).toBeVisible();
    }
    await expect(page.getByTestId('status-engine')).toHaveText('Engine: wasm');
    await expect(page.getByTestId('status-file')).toHaveText('No project open');

    await page.getByTestId('theme-select').selectOption('dark');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await page.getByTestId('theme-select').selectOption('light');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  });

  test('opens the Balke-Pearl example and solves it in a real WASM worker', async ({ page }) => {
    const workers: string[] = [];
    const wasmStatuses: number[] = [];
    page.on('worker', (worker) => workers.push(worker.url()));
    page.on('response', (response) => {
      if (new URL(response.url()).pathname.endsWith('.wasm')) wasmStatuses.push(response.status());
    });
    await page.goto('/');
    await page.getByText('Examples', { exact: true }).click();
    await page.getByTestId('example-balke-pearl').click();

    // Graph: React Flow draws the three variables.
    await expect(page.locator('.react-flow__node')).toHaveCount(3);
    await expect(page.getByTestId('compile-summary')).toContainText('16 response types');
    await expect(page.getByTestId('query-editor')).toContainText('p{Y(X = 1) = 1}');

    await page.getByTestId('solve').click();
    await expect(page.getByTestId('sharpness')).toHaveText('sharp');
    await expect(page.getByTestId('lower-terms').getByRole('listitem')).toHaveCount(8);
    await expect(page.getByTestId('upper-terms').getByRole('listitem')).toHaveCount(8);
    await expect(page.locator('.katex').first()).toBeVisible();

    await page.getByTestId('toggle-explain').click();
    await expect(page.getByRole('region', { name: 'Explain' })).toBeVisible();
    await expect(page.getByTestId('response-types').getByRole('row')).toHaveCount(17);
    expect(workers.length).toBeGreaterThan(0);
    expect(wasmStatuses).toContain(200);
  });

  test('editing the query marks the project as changed and reports unknown variables', async ({
    page,
  }) => {
    await page.goto('/');
    await page.getByText('Examples', { exact: true }).click();
    await page.getByTestId('example-balke-pearl').click();
    await page.getByTestId('query-editor').click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' + p{W = 1');
    await expect(page.getByTestId('status-file')).toContainText('unsaved changes');
    await expect(page.getByRole('list', { name: 'Query diagnostics' })).toContainText('Q101');
  });
});
