import { expect, test, type Page } from '@playwright/test';

/** Click an edge's stroke midpoint, waiting for a stable, non-null box first.
 *  `toBeAttached()` passes while React Flow still hides the edge (until both
 *  endpoint nodes are re-measured after an undo/add re-creates them), so a
 *  single boundingBox() snapshot races: it returns null, or a pre-fit box.
 *  Poll until the box is non-null and unchanged across polls, click, and retry
 *  the click if the inspector did not open. */
async function clickEdge(page: Page, edgeId: string, inspector: string) {
  const edge = page.locator(`.react-flow__edge[data-id="${edgeId}"]`);
  for (let attempt = 0; attempt < 5; attempt++) {
    let last: string | null = null;
    let stable: { x: number; y: number; width: number; height: number } | null = null;
    await expect
      .poll(
        async () => {
          const b = await edge.boundingBox();
          if (!b) {
            last = null;
            stable = null;
            return null;
          }
          const key = `${b.x},${b.y},${b.width},${b.height}`;
          if (key === last) stable = b;
          else last = key;
          return stable ? key : null;
        },
        { timeout: 10_000 },
      )
      .not.toBeNull();
    const box = stable!;
    // Click a point on the actual stroke (not the bbox centre, which for a
    // diagonal edge can be off the stroke and under another element): try
    // several points along the path and use the first the edge is topmost at.
    const point = await page.evaluate((sel: string) => {
      const edgeEl = document.querySelector(sel);
      const path = edgeEl?.querySelector('path');
      const svg = edgeEl?.closest('svg');
      const ctm = svg?.getScreenCTM();
      if (!edgeEl || !path || !svg || !ctm) return null;
      const len = path.getTotalLength();
      for (const f of [0.5, 0.3, 0.7, 0.2, 0.8, 0.4, 0.6]) {
        const pt = path.getPointAtLength(len * f);
        const screen = new DOMPoint(pt.x, pt.y).matrixTransform(ctm);
        const at = document.elementFromPoint(screen.x, screen.y);
        if (at && edgeEl.contains(at)) return { x: screen.x, y: screen.y };
      }
      return null;
    }, `.react-flow__edge[data-id="${edgeId}"]`);
    if (point) await page.mouse.click(point.x, point.y);
    else await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await expect(page.getByTestId(inspector))
      .toBeVisible({ timeout: 3_000 })
      .catch(() => {});
    if (
      await page
        .getByTestId(inspector)
        .isVisible()
        .catch(() => false)
    )
      return;
  }
  throw new Error(`inspector ${inspector} did not open after clicking edge`);
}

/** Draw the Balke–Pearl IV from scratch: EMPTY_PROJECT already has X → Y with a latent set. */
async function drawBalkePearl(page: Page) {
  // Start with the drawing help closed (it is open on first use).
  await page.addInitScript(() => localStorage.setItem('causaloptim2.graphHelp', 'closed'));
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

  // Every drawn variable node is inside the canvas and no two overlap: a newly
  // added node must never be placed on top of an existing one. Poll until the
  // post-add fit settles instead of measuring a mid-animation frame.
  await expect
    .poll(
      () =>
        page.evaluate(() => {
          const canvas = document.querySelector('[data-testid="graph-canvas"]');
          if (!canvas) return 'no canvas';
          const c = canvas.getBoundingClientRect();
          const boxes = [...document.querySelectorAll('.react-flow__node')].map((n) =>
            n.getBoundingClientRect(),
          );
          for (const b of boxes) {
            if (
              b.left < c.left - 1 ||
              b.right > c.right + 1 ||
              b.top < c.top - 1 ||
              b.bottom > c.bottom + 1
            )
              return `node outside canvas: ${b.left},${b.top},${b.right},${b.bottom}`;
          }
          for (let i = 0; i < boxes.length; i++) {
            for (let j = i + 1; j < boxes.length; j++) {
              const a = boxes[i] as DOMRect;
              const b = boxes[j] as DOMRect;
              if (
                a.left < b.right - 1 &&
                b.left < a.right - 1 &&
                a.top < b.bottom - 1 &&
                b.top < a.bottom - 1
              )
                return `nodes ${i} and ${j} overlap`;
            }
          }
          return null;
        }),
      { timeout: 10_000 },
    )
    .toBeNull();

  // Readable layering: Z is left of X and X left of Y, so the Z → X edge
  // cannot run through Y (the frozen-row placement this replaced did).
  await expect
    .poll(
      () =>
        page.evaluate(() => {
          const box = (id: string) =>
            document.querySelector(`.react-flow__node[data-id="${id}"]`)?.getBoundingClientRect() ??
            null;
          const z = box('Z');
          const x = box('X');
          const y = box('Y');
          if (!z || !x || !y) return null;
          return z.right <= x.left + 1 && x.right <= y.left + 1;
        }),
      { timeout: 10_000 },
    )
    .toBe(true);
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

  test('Condition 1: adding an R→L edge is diagnosed, highlighted, and one-click fixed', async ({
    page,
  }) => {
    await drawBalkePearl(page);

    // The literal AC flow: pin the automatic sides (Z left; X, Y right) as an
    // override, add W (which joins L under the override), then *add* an edge
    // from the outcome side to the conditioning side — Y (R) → W (L).
    await page.getByTestId('graph-advanced').locator('summary').click();
    await page.getByTestId('side-Z-left').click();
    await expect(page.getByTestId('side-left')).toContainText('Z');
    await expect(page.getByTestId('side-right')).toContainText('X, Y');
    await page.getByTestId('new-var-name').fill('W');
    await page.getByTestId('add-variable').click();
    await page.getByTestId('add-edge-from').selectOption('Y');
    await page.getByTestId('add-edge-to').selectOption('W');
    await page.getByTestId('add-edge').click();

    const diag = page.getByTestId('diagnostic-M101');
    await expect(diag).toBeVisible();
    await expect(diag).toContainText('Condition 1');
    await expect(diag).toContainText('Edge Y → W');

    // Offending nodes and the added edge are highlighted.
    await expect(page.locator('.graph-node-diag')).not.toHaveCount(0);
    await expect(page.locator('.react-flow__edge.edge-diag[data-id="e:Y->W"]')).toHaveCount(1);

    // One-click suggested fix (move W to the outcome side) clears M101.
    await diag.getByTestId('apply-fix').click();
    await expect(page.getByTestId('diagnostic-M101')).toHaveCount(0);
    await expect(page.locator('.react-flow__edge.edge-diag[data-id="e:Y->W"]')).toHaveCount(0);
    // The larger-than-auto override note is an info diagnostic, not an error.
    await expect(page.getByTestId('no-errors')).toContainText('No errors.');
    // The meter still equals the engine's numbers after the fix.
    await expect(page.getByTestId('size-meter')).toContainText('|q| = 40');
    await expect(page.getByTestId('size-meter')).toContainText('|p| = 16');
  });

  test('editing: rename, monotone toggle, undo, confounding group, drawn-vs-used', async ({
    page,
  }) => {
    await drawBalkePearl(page);

    // Rename X → T (the query ATE(X -> Y) references X) and undo it. The
    // rewritten query must still compile with no diagnostics.
    await page.locator('.react-flow__node[data-id="X"]').click();
    await expect(page.getByTestId('node-inspector')).toBeVisible();
    await page.getByTestId('rename-input').fill('T');
    await page.getByTestId('rename-variable').click();
    await expect(page.locator('.react-flow__node[data-id="T"]')).toHaveCount(1);
    await expect(page.getByTestId('no-errors')).toContainText('No diagnostics.');
    await page.getByTestId('undo').click();
    await expect(page.locator('.react-flow__node[data-id="X"]')).toHaveCount(1);

    // Monotone edge: select X → Y and toggle it on. The edge is perfectly
    // horizontal, so its SVG box has zero height and Playwright refuses to
    // click it. Click the stroke's midpoint with a real mouse event instead:
    // the 20px interaction stroke makes that point hit the edge.
    await clickEdge(page, 'e:X->Y', 'edge-inspector');
    await page.getByTestId('toggle-monotone').click();
    await expect(page.getByTestId('toggle-monotone')).toContainText('Monotone: on');

    // Confounding: add W ↔ Z, then merge both arcs into one latent set.
    await page.getByTestId('new-var-name').fill('W');
    await page.getByTestId('add-variable').click();
    await page.getByTestId('add-edge-from').selectOption('W');
    await page.getByTestId('add-edge-to').selectOption('Z');
    await page.getByTestId('add-confounding').click();
    await page.getByTestId('graph-advanced').locator('summary').click();
    await page.getByTestId('group-a').selectOption('0');
    await page.getByTestId('group-b').selectOption('1');
    await page.getByTestId('group-latent').click();

    // Drawn vs used: delete the merged latent set so the engine adds confounding the
    // drawing does not assert. With no latent sets drawn, W, Z and X all land on L
    // and the engine adds every pair within L.
    // Any edge of the merged set opens its inspector; use l:0:W, whose stroke
    // is not covered by the header overlay (l:0:X's bbox centre is).
    await clickEdge(page, 'l:0:W', 'latent-inspector');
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

  test('drawing by dragging: a drop anywhere on the target node adds the chosen kind', async ({
    page,
  }) => {
    await drawBalkePearl(page);
    // Read a box once it has stopped moving: the drawing refits after a drop, and again
    // when the engine's model check adds or removes confounding arcs (asynchronous, so
    // later on a slow machine). Pressing the mouse at a stale position would pan the
    // canvas instead of starting a connection.
    const settledBox = async (selector: string) => {
      let last = '';
      let box: { x: number; y: number; width: number; height: number } | null = null;
      await expect
        .poll(
          async () => {
            box = await page.locator(selector).boundingBox();
            const key = JSON.stringify(box);
            const stable = box !== null && key === last;
            last = key;
            return stable;
          },
          { intervals: [150] },
        )
        .toBe(true);
      if (!box) throw new Error(`missing ${selector}`);
      return box as { x: number; y: number; width: number; height: number };
    };
    const drag = async (from: string, handle: string, to: string, dy: (h: number) => number) => {
      const h = await settledBox(
        `.react-flow__node[data-id="${from}"] .react-flow__handle[data-handleid="${handle}"]`,
      );
      const t = await settledBox(`.react-flow__node[data-id="${to}"]`);
      await page.mouse.move(h.x + h.width / 2, h.y + h.height / 2);
      await page.mouse.down();
      await page.mouse.move(t.x + t.width / 2, t.y + dy(t.height), { steps: 12 });
      await page.mouse.up();
    };

    // Causal mode: dropping near the *top* of Y (where the confounding handle sits)
    // still adds the causal edge Z → Y, from the node the drag started at.
    await drag('Z', 'out', 'Y', () => 4);
    await expect(page.getByTestId('graph-hint')).toContainText('Added the causal edge Z → Y');
    await expect(page.locator('.react-flow__edge[data-id="e:Z->Y"]')).toHaveCount(1);
    await expect(page.locator('.react-flow__edge[data-id="l:1"]')).toHaveCount(0);
    // Z → Y puts Z on the outcome side, so the engine's check adds Z ↔ X and Z ↔ Y as
    // dotted "added" arcs, and the drawing refits around them. Wait for that before
    // the next drag.
    await expect(page.locator('.react-flow__edge[data-id="added:right:Y+Z"]')).toHaveCount(1);

    // Confounding mode: any dot works, the drop adds Z ↔ Y.
    await page.getByText('Confounding', { exact: false }).first().click();
    await expect(page.getByTestId('mode-confounding')).toBeChecked();
    await drag('Z', 'bottom', 'Y', (h) => h / 2);
    await expect(page.getByTestId('graph-hint')).toContainText('Z ↔ Y');
    await expect(page.locator('.react-flow__edge[data-id="l:1"]')).toHaveCount(1);

    // Delete removes the selected variable (and its edges) through the document; undo restores.
    await page.locator('.react-flow__node[data-id="Z"]').click();
    await page.keyboard.press('Delete');
    await expect(page.locator('.react-flow__node[data-id="Z"]')).toHaveCount(0);
    await page.getByTestId('undo').click();
    await expect(page.locator('.react-flow__node[data-id="Z"]')).toHaveCount(1);
    await expect(page.locator('.react-flow__edge[data-id="e:Z->Y"]')).toHaveCount(1);
  });

  test('panes resize with the splitters, persist, and maximize', async ({ page }) => {
    await drawBalkePearl(page);
    const graph = page.getByTestId('pane-graph');
    const before = await graph.boundingBox();
    const split = await page.getByTestId('split-columns').boundingBox();
    if (!before || !split) throw new Error('missing layout');
    await page.mouse.move(split.x + split.width / 2, split.y + split.height / 2);
    await page.mouse.down();
    await page.mouse.move(split.x + split.width / 2 + 150, split.y + split.height / 2, {
      steps: 6,
    });
    await page.mouse.up();
    await expect
      .poll(async () => (await graph.boundingBox())?.width ?? 0)
      .toBeGreaterThan(before.width + 100);

    // Keyboard: the graph/constraints splitter is a focusable separator.
    const rowSplit = page.getByTestId('split-left');
    const h0 = (await graph.boundingBox())?.height ?? 0;
    await rowSplit.focus();
    await page.keyboard.press('Shift+ArrowDown');
    await expect
      .poll(async () => (await graph.boundingBox())?.height ?? 0)
      .toBeGreaterThan(h0 + 50);

    // The layout survives a reload.
    const widened = (await graph.boundingBox())?.width ?? 0;
    await page.reload();
    await page.getByTestId('new-project').click();
    await expect
      .poll(async () => Math.round((await graph.boundingBox())?.width ?? 0))
      .toBe(Math.round(widened));

    await page.getByTestId('maximize-graph').click();
    await expect(page.getByTestId('pane-query')).toBeHidden();
    await page.getByTestId('maximize-graph').click();
    await expect(page.getByTestId('pane-query')).toBeVisible();
  });
});
