import { describe, expect, it } from 'vitest';
import type { Cobound } from '../model/types';
import { arcHeight, bendFor, drawingBounds } from './edges';
import { deleteElements } from './GraphPane';

describe('edge routing', () => {
  it('bows a causal edge only when it would cross another node', () => {
    const z = { x: 0, y: 0 };
    const x = { x: 170, y: 0 };
    const y = { x: 340, y: 0 };
    expect(bendFor(z, y, [x])).toBeGreaterThan(0);
    expect(bendFor(z, x, [y])).toBe(0);
    expect(bendFor(z, y, [{ x: 170, y: 90 }])).toBe(0);
  });

  it('includes confounding arcs and bowed edges in the drawing bounds', () => {
    const nodes = [
      { id: 'X', position: { x: 0, y: 0 }, measured: { width: 60, height: 40 } },
      { id: 'Y', position: { x: 200, y: 0 }, measured: { width: 60, height: 40 } },
    ];
    expect(drawingBounds(nodes, [])).toEqual({ x: 0, y: 0, width: 260, height: 40 });
    const withArc = drawingBounds(nodes, [
      { source: 'X', target: 'Y', type: 'arc', data: { dir: 'up' } },
    ]);
    expect(withArc?.y).toBeCloseTo(-arcHeight(200));
    const withBend = drawingBounds(nodes, [
      { source: 'X', target: 'Y', type: 'causal', data: { bend: 46 } },
    ]);
    expect(withBend?.height).toBeCloseTo(20 + 46);
    expect(drawingBounds([], [])).toBeNull();
  });
});

describe('deleteElements (Delete key)', () => {
  const doc: Cobound = {
    schema_version: '1.0.0',
    variables: [
      { name: 'Z', levels: 2 },
      { name: 'X', levels: 2 },
      { name: 'Y', levels: 2 },
    ],
    edges: [
      { from: 'Z', to: 'X' },
      { from: 'X', to: 'Y' },
    ],
    latent_sets: [{ members: ['X', 'Y'] }, { members: ['Z', 'X'] }],
    query: 'ATE(X -> Y)',
  };

  it('removes selected edges and confounding arcs as one change', () => {
    const next = deleteElements(
      doc,
      [],
      [
        { id: 'e:Z->X', source: 'Z', target: 'X' },
        { id: 'l:1', source: 'Z', target: 'X' },
      ],
    );
    expect(next.edges).toEqual([{ from: 'X', to: 'Y' }]);
    expect(next.latent_sets).toEqual([{ members: ['X', 'Y'] }]);
  });

  it('removes a selected variable with its edges', () => {
    const next = deleteElements(doc, ['Z'], [{ id: 'e:Z->X', source: 'Z', target: 'X' }]);
    expect(next.variables.map((v) => v.name)).toEqual(['X', 'Y']);
    expect(next.edges).toEqual([{ from: 'X', to: 'Y' }]);
  });

  it('ignores engine-added confounding, which is not part of the drawing', () => {
    const next = deleteElements(doc, [], [{ id: 'added:right:X+Y', source: 'X', target: 'Y' }]);
    expect(next).toBe(doc);
  });
});
