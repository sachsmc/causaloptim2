import { describe, expect, it } from 'vitest';
import { evaluateParameterGrid, evaluateWithParameters } from '../engine/mock/evaluate';
import type { BoundResult } from '../model/types';

// A minimal schema 1.2 result: lower = p - δ, upper = p + δ over one observable.
const bounds = {
  schema_version: '1.2.0',
  query: 'p[X=0]',
  observables: { p_X_0: { event: { X: 0 }, given: {} } },
  parameters: { delta: { lower: '0', upper: '1' } },
  joint_domain: [],
  lower: {
    kind: 'max',
    terms: [
      { constant: '0', coefficients: { p_X_0: '1' }, parameter_coefficients: { delta: '-1' } },
    ],
  },
  upper: {
    kind: 'min',
    terms: [
      { constant: '0', coefficients: { p_X_0: '1' }, parameter_coefficients: { delta: '1' } },
    ],
  },
  sharpness: { label: 'sharp', reasons: [] },
  provenance: { engine: 'test', engine_version: '0', model_hash: 'sha256:' + '0'.repeat(64) },
} as unknown as BoundResult;

describe('mock evaluate_with_parameters / grid (X2 contract)', () => {
  it('evaluates a single point exactly', () => {
    const row = evaluateWithParameters(bounds, { p_X_0: '1/2' }, { delta: '1/4' }, true);
    expect(row.lower).toBe('1/4');
    expect(row.upper).toBe('3/4');
    expect(row.lower_active).toEqual([0]);
  });

  it('rejects missing/unknown parameters and out-of-range points', () => {
    expect(() => evaluateWithParameters(bounds, { p_X_0: '1/2' }, {}, true)).toThrow(
      'missing or unknown parameter',
    );
    expect(() => evaluateWithParameters(bounds, { p_X_0: '1/2' }, { delta: '2' }, true)).toThrow(
      'infeasible joint point',
    );
  });

  it('returns per-point errors in input order, never bounds for bad points', () => {
    const grid = evaluateParameterGrid(
      bounds,
      { p_X_0: '1/2' },
      [{ delta: '0' }, { delta: '5' }, { delta: '1' }],
      true,
    );
    expect(grid.points.map((p) => p.index)).toEqual([0, 1, 2]);
    expect(grid.points[0]?.result?.lower).toBe('1/2');
    expect(grid.points[1]?.result).toBeNull();
    expect(grid.points[1]?.error?.code).toBe('infeasible');
    expect(grid.points[2]?.result?.upper).toBe('3/2');
  });
});
