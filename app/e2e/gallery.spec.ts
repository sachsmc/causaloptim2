import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';

// Card A6 acceptance: every example in the gallery loads in one click, solves,
// and the evaluated bounds equal the corpus expected values — the exact
// rational lower/upper at every feasible corpus sample point
// (corpus/cases/<id>.expected.json, `sample_points`), together with the
// sharpness label from corpus/sharpness-labels.json ('sharp' for all of these).
// med_total is point-identified (lower == upper at all 20 points), which also
// exercises the point-identified display.

interface Expected {
  title: string;
  parameters: { symbol: string }[];
  sample_points: {
    p: string[];
    lower: string;
    upper: string;
    satisfies_observable_constraints: boolean;
  }[];
}

const GALLERY_IDS = [
  'iv_ate',
  'med_cde',
  'med_nde',
  'med_cde_mono',
  'two_ivs',
  'ods_iv',
  'mr_ternary_iv',
  'iv_monotone',
  'med_total',
  'ods_case_control',
  'hyperarc_iv',
  'iv_z4',
];

function expectedFor(id: string): Expected {
  return JSON.parse(
    readFileSync(new URL(`../../corpus/cases/${id}.expected.json`, import.meta.url), 'utf8'),
  ) as Expected;
}

function corpusDoc(id: string): { query: string } {
  return JSON.parse(
    readFileSync(new URL(`../../corpus/cases/${id}.cobound`, import.meta.url), 'utf8'),
  ) as { query: string };
}

async function openGalleryCase(page: Page, id: string) {
  await page.goto('/');
  await page.addInitScript(() => {
    (window as unknown as Record<string, unknown>).showSaveFilePicker = undefined;
  });
  await page.getByTestId('open-gallery').click();
  await expect(page.getByTestId('gallery-panel')).toBeVisible();
  await expect(page.locator('.gallery-item')).toHaveCount(GALLERY_IDS.length);
  await page.getByTestId(`gallery-load-${id}`).click();
  await expect(page.getByTestId('status-file')).toHaveText(`${id}.cobound`);
}

async function editorText(page: Page): Promise<string> {
  return page.getByTestId('query-editor').evaluate((el) => {
    const v = el.closest('.cm-editor');
    return [...v!.querySelectorAll('.cm-line')].map((l) => l.textContent).join('\n');
  });
}

test.describe('example gallery (A6)', () => {
  for (const id of GALLERY_IDS) {
    test(`gallery: ${id} loads, solves and matches the corpus values at all 20 points`, async ({
      page,
    }) => {
      // Generous: the heavy two_ivs/iv_z4 solves plus 20 fill+evaluate
      // cycles each take minutes, and parallel workers contend for the CPU.
      test.setTimeout(1_800_000);
      const expected = expectedFor(id);
      const points = expected.sample_points.filter((p) => p.satisfies_observable_constraints);
      expect(points.length).toBe(20);

      await openGalleryCase(page, id);

      await page.getByTestId('solve').click();
      await expect(page.getByTestId('bounds')).toBeVisible({ timeout: 180_000 });
      await expect(page.getByTestId('sharpness')).toHaveText('sharp');

      // Filling each feasible corpus sample point: the evaluated bounds must
      // equal the exact rationals the corpus records for that point.
      for (const point of points) {
        for (const [i, param] of expected.parameters.entries()) {
          await page.getByTestId(`prob-${param.symbol}`).fill(point.p[i]!);
        }
        await page.getByTestId('evaluate-data').click();
        await expect(page.getByTestId('evaluation-result')).toBeVisible();
        await expect(page.getByTestId('eval-lower')).toHaveText(point.lower);
        await expect(page.getByTestId('eval-upper')).toHaveText(point.upper);
        await expect(page.getByTestId('evaluation-valid')).toBeVisible();
      }
    });
  }

  test('share link reopens the same project from the URL hash', async ({ page }) => {
    test.setTimeout(180_000);
    await openGalleryCase(page, 'iv_ate');
    const query = corpusDoc('iv_ate').query;
    await expect(page.getByTestId('query-editor')).toContainText(query);
    await page.getByTestId('share-link').click();
    await expect.poll(() => page.evaluate(() => window.location.hash)).toMatch(/^#\/p\//);
    await page.reload();
    await expect(page.getByTestId('status-file')).toHaveText('shared.cobound');
    // The reopened project is the same one: same query text, and the
    // evaluated bounds equal the corpus values for its first sample point.
    await expect(page.getByTestId('query-editor')).toContainText(query);
    expect((await editorText(page)).trim()).toBe(query.trim());
    const expected = expectedFor('iv_ate');
    const point = expected.sample_points.find((p) => p.satisfies_observable_constraints)!;
    await page.getByTestId('solve').click();
    await expect(page.getByTestId('bounds')).toBeVisible({ timeout: 180_000 });
    for (const [i, param] of expected.parameters.entries()) {
      await page.getByTestId(`prob-${param.symbol}`).fill(point.p[i]!);
    }
    await page.getByTestId('evaluate-data').click();
    await expect(page.getByTestId('evaluation-result')).toBeVisible();
    await expect(page.getByTestId('eval-lower')).toHaveText(point.lower);
    await expect(page.getByTestId('eval-upper')).toHaveText(point.upper);
  });

  test('a damaged share link shows a notice', async ({ page }) => {
    test.setTimeout(60_000);
    await page.goto('/#/p/garbage%%%');
    await expect(page.getByTestId('status-notice')).toContainText(/damaged| cannot be decoded/);
  });
});
