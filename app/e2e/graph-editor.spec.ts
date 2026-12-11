import { expect, test, type Page } from '@playwright/test';

/** Draw the Balke–Pearl IV from scratch: EMPTY_PROJECT already has X → Y with a latent set. */
async function drawBalkePearl(page: Page) {
  await page.goto('/');
  await page.getByTestId('new-project').click();
  await expect(page.getByTestId('graph-canvas')).toBeVisible();
  await page.getByTestId('new-var-name').fill('Z');
  await page.getByTestId('add-variable').click();
  await page.getByTestId('add-edge-from').selectOption('Z');
  await page.getByTestId('add-edge-to').selectOption('X');
  await page.getByTestId('add-edge').click();
  await expect(page.getByTestId('size-meter')).toContainText('|q| = 16');
  await expect(page.getByTestId('size-meter')).toContainText('|p| = 8');
}

test.describe('graph editor (WASM engine)', () => {
  test('draws Balke–Pearl from scratch: sides, shading, no errors, size meter', async ({
    page,
  }) => {
    await drawBalkePearl(page);

    // The size meter shows the engine's compile numbers (same numbers as the
    // constraints pane's compile summary).
    await expect(page.getByTestId('size-meter')).toContainText(
      '|q| = 16 response types · |p| = 8 observables',
    );
    await expect(page.getByTestId('compile-summary')).toContainText('16 response types');
    await expect(page.getByTestId('compile-summary')).toContainText('8 observables');

    // Automatic sides: Z on the conditioning side, X and Y on the outcome side.
    await expect(page.getByTestId('side-left')).toContainText('Z');
    await expect(page.getByTestId('side-right')).toContainText('X, Y');
    await expect(page.locator('.graph-node.side-left')).toHaveCount(1);
    await expect(page.locator('.graph-node.side-left')).toContainText('Z');
    await expect(page.locator('.graph-node.side-right')).toHaveCount(2);

    // No diagnostics for the admissible graph.
    await expect(page.getByTestId('no-errors')).toContainText('No diagnostics.');
  });

  test('Condition 1: an R→L edge is diagnosed, highlighted, and one-click fixed', async ({
    page,
  }) => {
    await drawBalkePearl(page);

    // Side override: move Z to the outcome side, then X to the conditioning side so the
    // existing edge Z → X runs from R to L.
    await page.getByTestId('side-Z-right').click();
    await expect(page.getByTestId('side-left')).toContainText('—');
    await page.getByTestId('side-X-left').click();

    const diag = page.getByTestId('diagnostic-M101');
    await expect(diag).toBeVisible();
    await expect(diag).toContainText('Condition 1');
    await expect(diag).toContainText('Edge Z → X');

    // Offending node and edge highlight (Condition 2 also fires: {X, Y} spans the sides).
    await expect(page.locator('.graph-node-diag')).not.toHaveCount(0);
    await expect(page.locator('.edge-diag')).not.toHaveCount(0);
    await expect(page.locator('.edge-diag').first()).toBeAttached();
    await expect(page.getByTestId('diagnostic-M102')).toBeVisible();

    // One-click suggested fix clears both diagnostics (moving X right closes over Y).
    await page.getByTestId('diagnostic-M101').getByTestId('apply-fix').click();
    await expect(page.getByTestId('diagnostic-M101')).toHaveCount(0);
    await expect(page.getByTestId('diagnostic-M102')).toHaveCount(0);
    // The larger-than-auto override note is an info diagnostic, not an error.
    await expect(page.getByTestId('no-errors')).toContainText('No errors.');
  });

  test('editing: rename, monotone toggle, undo, confounding group, drawn-vs-used', async ({
    page,
  }) => {
    await drawBalkePearl(page);

    // Rename Z → A (the query does not mention Z) and undo it.
    await page.locator('.react-flow__node[data-id="Z"]').click();
    await expect(page.getByTestId('node-inspector')).toBeVisible();
    await page.getByTestId('rename-input').fill('A');
    await page.getByTestId('rename-variable').click();
    await expect(page.locator('.react-flow__node[data-id="A"]')).toHaveCount(1);
    await page.getByTestId('undo').click();
    await expect(page.locator('.react-flow__node[data-id="Z"]')).toHaveCount(1);

    // Monotone edge: select X → Y and toggle it on. The SVG path has no fill and a
    // near-zero-height bbox for horizontal edges, so Playwright calls it "not
    // visible"; a force click at its centre lands on the stroke (interactionWidth 20).
    await page
      .locator('.react-flow__edge[data-id="e:X->Y"] .react-flow__edge-path')
      .click({ force: true });
    await expect(page.getByTestId('edge-inspector')).toBeVisible();
    await page.getByTestId('toggle-monotone').click();
    await expect(page.getByTestId('toggle-monotone')).toContainText('Monotone: on');

    // Confounding: add W ↔ Z, then merge both arcs into one latent set.
    await page.getByTestId('new-var-name').fill('W');
    await page.getByTestId('add-variable').click();
    await page.getByTestId('confounding-a').selectOption('W');
    await page.getByTestId('confounding-b').selectOption('Z');
    await page.getByTestId('add-confounding').click();
    await page.getByTestId('group-a').selectOption('0');
    await page.getByTestId('group-b').selectOption('1');
    await page.getByTestId('group-latent').click();

    // Drawn vs used: delete the merged latent set so the engine adds confounding the
    // drawing does not assert. With no latent sets drawn, W, Z and X all land on L
    // and the engine adds every pair within L.
    await page
      .locator('.react-flow__edge[data-id="l:0:X"] .react-flow__edge-path')
      .click({ force: true });
    await expect(page.getByTestId('latent-inspector')).toBeVisible();
    await page.getByTestId('delete-latent').click();
    await expect(page.getByTestId('added-confounding')).toBeVisible();
    await expect(page.getByTestId('added-confounding')).toContainText('{X, Z}');

    // Auto-layout and undo still work: one undo reverts the layout, a second
    // undo restores the deleted latent set and clears the added confounding.
    await page.getByTestId('auto-layout').click();
    await page.getByTestId('undo').click();
    await expect(page.getByTestId('added-confounding')).toBeVisible();
    await page.getByTestId('undo').click();
    await expect(page.getByTestId('added-confounding')).toHaveCount(0);
  });
});
