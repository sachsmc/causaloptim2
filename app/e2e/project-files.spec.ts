import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';

const EXAMPLE = new URL('../../spec/examples/balke-pearl.cobound', import.meta.url);

test.beforeEach(async ({ page }) => {
  // Force the download fallback of the web file service (headless Chromium would otherwise
  // show a native save picker).
  await page.addInitScript(() => {
    (window as unknown as Record<string, unknown>).showSaveFilePicker = undefined;
  });
});

async function openFile(
  page: import('@playwright/test').Page,
  file: { name: string; mimeType: string; buffer: Buffer },
) {
  const chooser = page.waitForEvent('filechooser');
  await page.getByTestId('open-project').click();
  await (await chooser).setFiles(file);
}

test.describe('project files (web build)', () => {
  test('a same-name project load discards an unapplied observation draft', async ({ page }) => {
    const first = JSON.parse(
      readFileSync(
        new URL('../../corpus/cases/iv_experimental_arm.cobound', import.meta.url),
        'utf8',
      ),
    );
    const second = structuredClone(first);
    second.variables.push({ name: 'W', levels: 2 });
    second.sides.left.push('W');
    const file = (doc: unknown) => ({
      name: 'same.cobound',
      mimeType: 'application/json',
      buffer: Buffer.from(JSON.stringify(doc)),
    });
    await page.goto('/');
    await openFile(page, file(first));
    await page.getByText('Observation regime: joint').click();
    await page
      .getByLabel('Observation JSON')
      .fill(JSON.stringify({ regime: 'experimental', arms: [{ do: { X: 0 }, observe: ['Y'] }] }));
    await openFile(page, file(second));
    await page.getByText('Observation regime: joint').click();
    await expect(page.getByLabel('Observation JSON')).toHaveValue(
      JSON.stringify(second.observation, null, 2),
    );
    await page.getByText('Apply observation').click();
    const download = page.waitForEvent('download');
    await page.getByTestId('save-project').click();
    const saved = JSON.parse(readFileSync(await (await download).path(), 'utf8'));
    expect(saved.observation).toEqual(second.observation);
    expect(saved.variables).toEqual(second.variables);
  });

  test('opens a .cobound file from disk', async ({ page }) => {
    await page.goto('/');
    await openFile(page, {
      name: 'balke-pearl.cobound',
      mimeType: 'application/json',
      buffer: readFileSync(EXAMPLE),
    });
    await expect(page.getByTestId('status-file')).toHaveText('balke-pearl.cobound');
    await expect(page.locator('.react-flow__node')).toHaveCount(3);
  });

  test('rejects an invalid file with an explanation and keeps the app usable', async ({ page }) => {
    await page.goto('/');
    const bad = { schema_version: '1.0.0', variables: [{ name: 'X', levels: 1 }], edges: [] };
    await openFile(page, {
      name: 'broken.cobound',
      mimeType: 'application/json',
      buffer: Buffer.from(JSON.stringify(bad)),
    });
    const dialog = page.getByRole('alertdialog');
    await expect(dialog).toContainText('broken.cobound is not a valid causaloptim2 project');
    await expect(dialog).toContainText('levels');
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    await expect(page.getByTestId('status-file')).toHaveText('No project open');
  });

  test('saves valid JSON, and the file re-opens', async ({ page }) => {
    await page.goto('/');
    await openFile(page, {
      name: 'balke-pearl.cobound',
      mimeType: 'application/json',
      buffer: readFileSync(EXAMPLE),
    });
    await page.getByTestId('query-editor').click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' ');
    await expect(page.getByTestId('save-project')).toHaveText('Save *');

    const download = page.waitForEvent('download');
    await page.getByTestId('save-project').click();
    const saved = await download;
    expect(saved.suggestedFilename()).toBe('balke-pearl.cobound');
    const path = await saved.path();
    const text = readFileSync(path, 'utf8');
    const doc = JSON.parse(text) as {
      schema_version: string;
      query: string;
      metadata: { modified: string };
    };
    expect(doc.schema_version).toBe('1.0.0');
    expect(doc.query).toContain('p{Y(X = 1) = 1}');
    expect(Date.parse(doc.metadata.modified)).not.toBeNaN();
    await expect(page.getByTestId('save-project')).toHaveText('Save');

    // Re-open the saved file.
    await page.reload();
    await openFile(page, {
      name: 'saved.cobound',
      mimeType: 'application/json',
      buffer: Buffer.from(text),
    });
    await expect(page.getByTestId('status-file')).toHaveText('saved.cobound');
  });

  test('lists recent projects and re-opens one after a reload', async ({ page }) => {
    await page.goto('/');
    await openFile(page, {
      name: 'balke-pearl.cobound',
      mimeType: 'application/json',
      buffer: readFileSync(EXAMPLE),
    });
    await page.reload();
    await expect(page.getByTestId('status-file')).toHaveText('No project open');
    await page.getByText('Recent', { exact: true }).click();
    await expect(page.getByTestId('recent-item')).toHaveCount(1);
    await page.getByTestId('recent-item').click();
    await expect(page.getByTestId('status-file')).toHaveText('balke-pearl.cobound');

    await page.getByText('Recent', { exact: true }).click();
    await page.getByTestId('clear-recent').click();
    await page.getByText('Recent', { exact: true }).click();
    await expect(page.getByText('No recent projects')).toBeVisible();
  });
});
