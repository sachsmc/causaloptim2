// Role detection, base derivation and request building for the covariate
// workflow (V3, proposal §6).
import { describe, expect, it } from 'vitest';
import type { Cobound } from '../model/types';
import { baseOf, buildCovariateRequest, roleOf } from './model';

const base: Cobound = {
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
  query: 'p{Y(X = 1) = 1} - p{Y(X = 0) = 1}',
};

const augmented: Cobound = {
  ...base,
  variables: [{ name: 'S', levels: 2 }, ...base.variables],
  edges: [{ from: 'S', to: 'X' }, { from: 'S', to: 'Y' }, ...base.edges],
  latent_sets: [{ members: ['S', 'X', 'Y'] }],
};

describe('covariate model', () => {
  it('derives the role from the model', () => {
    expect(roleOf(augmented, 'S')).toBe('placed');
    expect(roleOf(base, 'S')).toBe('ancillary');
  });

  it('derives the base model by deleting S', () => {
    const b = baseOf(augmented, 'S');
    expect(b.variables.map((v) => v.name)).toEqual(['Z', 'X', 'Y']);
    expect(b.edges).toEqual(base.edges);
    expect(b.latent_sets).toEqual([{ members: ['X', 'Y'] }]);
  });

  it('builds a placed request with an explicit base', () => {
    const req = buildCovariateRequest(augmented, { covariate: 'S', samples: 20, seed: 3 });
    expect(req.covariate).toBe('S');
    expect(req.levels).toBeUndefined();
    expect((req.base as Cobound).variables.map((v) => v.name)).toEqual(['Z', 'X', 'Y']);
    expect(req.exact).toBe(true);
  });

  it('builds an ancillary request with levels', () => {
    const req = buildCovariateRequest(base, { covariate: 'S', levels: 3, role: 'ancillary' });
    expect(req.levels).toBe(3);
    expect(req.base).toBeUndefined();
  });

  it('routes an ancillary role with S in the DAG to the base model with resolved levels', () => {
    // S is in the model but the user chose ancillary: the request must carry
    // the S-deleted model, otherwise the engine runs the placed analysis.
    const req = buildCovariateRequest(augmented, { covariate: 'S', role: 'ancillary' });
    expect(req.levels).toBe(2); // resolved from the DAG, not undefined
    expect((req.model as Cobound).variables.map((v) => v.name)).toEqual(['Z', 'X', 'Y']);
    expect((req.model as Cobound).edges).toEqual(base.edges);
    expect(req.base).toBeUndefined();
  });

  it('keeps an explicit ancillary levels override with S in the DAG', () => {
    const req = buildCovariateRequest(augmented, {
      covariate: 'S',
      levels: 4,
      role: 'ancillary',
    });
    expect(req.levels).toBe(4);
    expect((req.model as Cobound).variables.map((v) => v.name)).toEqual(['Z', 'X', 'Y']);
  });

  it('rejects a placed role with S absent and a CSV without an S column', () => {
    expect(() => buildCovariateRequest(base, { covariate: 'S', role: 'placed' })).toThrow(
      /not in the DAG/,
    );
    expect(() =>
      buildCovariateRequest(base, {
        covariate: 'S',
        levels: 2,
        role: 'ancillary',
        data: { variables: ['Z', 'X', 'Y'], counts: false, rows: [[0, 0, 0]] },
      }),
    ).toThrow(/no S column/);
  });

  it('sends a counts CSV through the counts input', () => {
    const req = buildCovariateRequest(base, {
      covariate: 'S',
      levels: 2,
      role: 'ancillary',
      data: {
        variables: ['S', 'Z', 'X', 'Y'],
        counts: true,
        rows: [[0, 0, 0, 0, 10]],
      },
    });
    expect(req.data).toEqual({
      counts: { variables: ['S', 'Z', 'X', 'Y'], rows: [[0, 0, 0, 0, 10]] },
    });
  });
});
