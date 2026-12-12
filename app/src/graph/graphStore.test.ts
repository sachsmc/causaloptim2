import { beforeEach, describe, expect, it } from 'vitest';
import { useProject } from '../project/store';
import { useGraphHistory } from './graphStore';

beforeEach(() => {
  useProject.setState({ doc: null, target: null, dirty: false, openErrors: null, revision: 0 });
  useGraphHistory.getState().reset();
  useProject.getState().openText(
    'bp.cobound',
    JSON.stringify({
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
      latent_sets: [{ members: ['X', 'Y'] }],
      query: 'ATE(X -> Y)',
    }),
  );
  useGraphHistory.getState().reset();
});

describe('graph history', () => {
  it('commits edits through the project store (dirty + revision for live compile)', () => {
    const revision = useProject.getState().revision;
    useGraphHistory.getState().addVariable('W', 3);
    const s = useProject.getState();
    expect(s.doc?.variables.map((v) => v.name)).toEqual(['Z', 'X', 'Y', 'W']);
    expect(s.doc?.variables[3]?.levels).toBe(3);
    expect(s.dirty).toBe(true);
    expect(s.revision).toBe(revision + 1);
    expect(useGraphHistory.getState().canUndo).toBe(true);
    expect(useGraphHistory.getState().canRedo).toBe(false);
  });

  it('ignores invalid edits without touching history', () => {
    useGraphHistory.getState().addVariable('W');
    useGraphHistory.getState().addVariable('W');
    useGraphHistory.getState().addEdge('Z', 'Z');
    expect(useGraphHistory.getState().past).toHaveLength(1);
    expect(useProject.getState().doc?.variables.map((v) => v.name)).toEqual(['Z', 'X', 'Y', 'W']);
  });

  it('undo/redo round-trip across edits', () => {
    const h = useGraphHistory.getState();
    h.addVariable('W');
    h.addEdge('Z', 'Y');
    h.toggleMonotone('Z', 'Y');
    expect(useProject.getState().doc?.monotone_edges).toEqual([
      { from: 'Z', to: 'Y', direction: 'increasing' },
    ]);
    h.undo();
    expect(useProject.getState().doc?.monotone_edges).toBeUndefined();
    h.undo();
    expect(useProject.getState().doc?.edges).toHaveLength(2);
    h.redo();
    h.redo();
    expect(useProject.getState().doc?.monotone_edges).toEqual([
      { from: 'Z', to: 'Y', direction: 'increasing' },
    ]);
    expect(useGraphHistory.getState().canRedo).toBe(false);
    h.undo();
    h.addVariable('V');
    expect(useGraphHistory.getState().canRedo).toBe(false); // a new edit clears the future
  });

  it('undo neither reverts query/constraint text edited after a graph edit, nor loses a rename delta', () => {
    const h = useGraphHistory.getState();
    const p = useProject.getState();
    p.setQuery('p{Y(X = 1) = 1}');
    p.setConstraints(['p{X = 1} >= 0']);
    h.addVariable('W');
    // Text edits made after the graph edit.
    p.setQuery('p{Y(X = 1) = 1} - p{Y(X = 0) = 1}');
    p.setConstraints(['p{X = 1} >= 0', 'p{Y = 1} <= 1']);
    h.undo();
    let s = useProject.getState();
    expect(s.doc?.variables.map((v) => v.name)).toEqual(['Z', 'X', 'Y']); // W gone
    expect(s.doc?.query).toBe('p{Y(X = 1) = 1} - p{Y(X = 0) = 1}'); // text kept
    expect(s.doc?.constraints).toEqual(['p{X = 1} >= 0', 'p{Y = 1} <= 1']);
    h.redo();
    s = useProject.getState();
    expect(s.doc?.variables.map((v) => v.name)).toEqual(['Z', 'X', 'Y', 'W']);
    expect(s.doc?.query).toBe('p{Y(X = 1) = 1} - p{Y(X = 0) = 1}');

    // Undoing a rename rewrites the text back (no dangling T reference).
    h.renameVariable('X', 'T');
    s = useProject.getState();
    expect(s.doc?.query).toBe('p{Y(T = 1) = 1} - p{Y(T = 0) = 1}');
    expect(s.doc?.constraints?.[0]).toBe('p{T = 1} >= 0');
    h.undo();
    s = useProject.getState();
    expect(s.doc?.variables.map((v) => v.name)).toEqual(['Z', 'X', 'Y', 'W']);
    expect(s.doc?.query).toBe('p{Y(X = 1) = 1} - p{Y(X = 0) = 1}');
    expect(s.doc?.constraints?.[0]).toBe('p{X = 1} >= 0');
    h.redo();
    expect(useProject.getState().doc?.query).toBe('p{Y(T = 1) = 1} - p{Y(T = 0) = 1}');
  });

  it('auto-layout unpins dragged nodes (undragged stay on auto-layout)', () => {
    const h = useGraphHistory.getState();
    h.setNodePosition('Z', 999, 888);
    expect(useProject.getState().doc?.layout?.nodes).toEqual({ Z: { x: 999, y: 888 } });
    h.autoLayout();
    // No saved positions: graphOf re-layers every node on each render.
    expect(useProject.getState().doc?.layout?.nodes).toEqual({});
    h.undo();
    expect(useProject.getState().doc?.layout?.nodes).toEqual({ Z: { x: 999, y: 888 } });
  });

  it('side override, monotone and latent grouping go through history', () => {
    const h = useGraphHistory.getState();
    h.setSidesOverride(['X'], ['Z', 'Y']);
    expect(useProject.getState().doc?.sides).toEqual({ left: ['X'], right: ['Z', 'Y'] });
    h.clearSidesOverride();
    expect(useProject.getState().doc?.sides).toBeUndefined();
    h.undo();
    expect(useProject.getState().doc?.sides).toEqual({ left: ['X'], right: ['Z', 'Y'] });
  });
});
