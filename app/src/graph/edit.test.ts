import { describe, expect, it } from 'vitest';
import type { Cobound } from '../model/types';
import {
  addEdge,
  addLatentArc,
  addVariable,
  clearSidesOverride,
  deleteVariable,
  isValidVariableName,
  leftMoveClosure,
  mergeLatentSets,
  removeEdge,
  removeLatentArc,
  renameVariable,
  rightClosure,
  setLevels,
  setSidesOverride,
  toggleMonotone,
} from './edit';

function bp(): Cobound {
  return {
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
  };
}

describe('variables', () => {
  it('adds, rejects duplicates/invalid names, and renames everywhere', () => {
    const d0 = bp();
    expect(addVariable(d0, 'Z')).toBe(d0);
    expect(isValidVariableName('1bad', d0)).toBe(false);
    const step1 = addVariable(d0, 'W', 3);
    expect(step1.variables.map((v) => v.name)).toEqual(['Z', 'X', 'Y', 'W']);
    expect(step1.variables[3]?.levels).toBe(3);
    expect(d0.variables).toHaveLength(3); // input untouched
    const renamed = renameVariable({ ...d0, sides: { left: ['Z'], right: ['X', 'Y'] } }, 'X', 'A');
    expect(renamed.variables.map((v) => v.name)).toEqual(['Z', 'A', 'Y']);
    expect(renamed.edges).toEqual([
      { from: 'Z', to: 'A' },
      { from: 'A', to: 'Y' },
    ]);
    expect(renamed.latent_sets).toEqual([{ members: ['A', 'Y'] }]);
    expect(renamed.sides).toEqual({ left: ['Z'], right: ['A', 'Y'] });
    expect(renameVariable(d0, 'X', 'Z')).toBe(d0);
  });

  it('places a new variable clear of the drawn (auto-laid-out) positions', () => {
    const d0 = bp(); // no saved layout: Z, X, Y are auto-laid-out at depths 0, 1, 2
    const step1 = addVariable(d0, 'W');
    const nodes = step1.layout?.nodes ?? {};
    // Existing positions are materialised, and W sits in a free slot — the old
    // `n * 170, 0` placement put W (or Z) exactly on top of Y.
    const positions = Object.values(nodes);
    const unique = new Set(positions.map((p) => `${p.x},${p.y}`));
    expect(unique.size).toBe(positions.length);
    expect(nodes).toMatchObject({
      Z: { x: 0, y: 0 },
      X: { x: 170, y: 0 },
      Y: { x: 340, y: 0 },
    });
    expect(nodes.W).toEqual({ x: 510, y: 0 });
  });

  it('adds a new variable to the left side of an existing sides override', () => {
    const d = { ...bp(), sides: { left: ['Z'], right: ['X', 'Y'] } };
    expect(addVariable(d, 'W').sides).toEqual({ left: ['Z', 'W'], right: ['X', 'Y'] });
    expect(addVariable(bp(), 'W').sides).toBeUndefined();
  });

  it('renames in query and constraints without touching keywords or longer names', () => {
    const d: Cobound = {
      ...bp(),
      variables: [...bp().variables, { name: 'XB', levels: 2 }],
      query: 'ATE(X -> Y)',
      constraints: ['p{Y(X = 1) = 1} >= 0', 'p{XB = 1} == 1'],
    };
    const renamed = renameVariable(d, 'X', 'T');
    expect(renamed.query).toBe('ATE(T -> Y)');
    expect(renamed.constraints).toEqual(['p{Y(T = 1) = 1} >= 0', 'p{XB = 1} == 1']);
    // A doc without query/constraints stays without them.
    const noQuery: Cobound = { ...bp(), query: undefined };
    expect(renameVariable(noQuery, 'X', 'T').query).toBeUndefined();
  });

  it('deletes a variable with its edges, latents, monotone entries, sides and layout', () => {
    const d = {
      ...bp(),
      monotone_edges: [{ from: 'Z', to: 'X' }] as Cobound['monotone_edges'],
      sides: { left: ['Z'], right: ['X', 'Y'] },
      layout: { nodes: { X: { x: 1, y: 2 } } },
    };
    const next = deleteVariable(d, 'X');
    expect(next.variables.map((v) => v.name)).toEqual(['Z', 'Y']);
    expect(next.edges).toEqual([]);
    expect(next.monotone_edges).toEqual([]);
    expect(next.latent_sets).toEqual([]); // {X, Y} drops below two members
    expect(next.sides).toEqual({ left: ['Z'], right: ['Y'] });
    expect(next.layout?.nodes).not.toHaveProperty('X');
  });

  it('sets levels 2–k and drops stale labels', () => {
    const d: Cobound = {
      schema_version: '1.0.0',
      variables: [{ name: 'X', levels: 2, labels: ['a', 'b'] }],
      edges: [],
    };
    expect(setLevels(d, 'X', 1)).toBe(d);
    const next = setLevels(d, 'X', 3);
    expect(next.variables[0]?.levels).toBe(3);
    expect(next.variables[0]?.labels).toBeUndefined();
    expect(setLevels(d, 'X', 2)).toBe(d);
  });
});

describe('edges and confounding', () => {
  it('adds/removes directed edges and toggles monotone markers', () => {
    const d = bp();
    expect(addEdge(d, 'Z', 'X')).toBe(d);
    expect(addEdge(d, 'Z', 'Z')).toBe(d);
    expect(addEdge(d, 'Z', 'Y').edges).toHaveLength(3);
    const mono = toggleMonotone(d, 'Z', 'X');
    expect(mono.monotone_edges).toEqual([{ from: 'Z', to: 'X', direction: 'increasing' }]);
    expect(toggleMonotone(mono, 'Z', 'X').monotone_edges).toEqual([]);
    expect(toggleMonotone(d, 'Z', 'Y')).toBe(d); // not an edge
    const gone = removeEdge(mono, 'Z', 'X');
    expect(gone.edges).toEqual([{ from: 'X', to: 'Y' }]);
    expect(gone.monotone_edges).toEqual([]);
  });

  it('adds a bidirected arc as a size-2 latent set and groups arcs into one latent', () => {
    const d = addLatentArc(bp(), 'Z', 'X');
    expect(d.latent_sets).toEqual([{ members: ['X', 'Y'] }, { members: ['Z', 'X'] }]);
    expect(addLatentArc(d, 'X', 'Y')).toBe(d); // already confounded
    const withThird = addLatentArc(d, 'Z', 'Y');
    const merged = mergeLatentSets(withThird, [0, 1, 2]);
    expect(merged.latent_sets).toEqual([{ members: ['X', 'Y', 'Z'] }]);
    expect(removeLatentArc(withThird, 'Z', 'Y').latent_sets).toHaveLength(2);
  });
});

describe('sides and closure', () => {
  it('sets/clears the override only for a valid partition', () => {
    const d = bp();
    expect(setSidesOverride(d, ['Z', 'X'], ['Y']).sides).toEqual({
      left: ['Z', 'X'],
      right: ['Y'],
    });
    expect(setSidesOverride(d, ['Z'], ['Y', 'W'])).toBe(d);
    expect(setSidesOverride(d, ['Z', 'Y'], ['Y'])).toBe(d);
    const withSides = setSidesOverride(d, ['Z'], ['X', 'Y']);
    expect(clearSidesOverride(withSides).sides).toBeUndefined();
  });

  it('rightClosure follows children and shared latents', () => {
    expect([...rightClosure(bp(), new Set(['Y']))].sort()).toEqual(['X', 'Y']);
    expect([...rightClosure(bp(), new Set(['Z']))].sort()).toEqual(['X', 'Y', 'Z']);
    expect([...leftMoveClosure(bp(), 'X', new Set(['X', 'Y', 'Z']))].sort()).toEqual([
      'X',
      'Y',
      'Z',
    ]);
  });
});
