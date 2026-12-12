import { describe, expect, it } from 'vitest';
import type { Diagnostic } from '../engine';
import type { Cobound } from '../model/types';
import { applyFix, offendingEdge, offendingLatentIndex, parseFix } from './fixes';

function doc(): Cobound {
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
    sides: { left: ['X'], right: ['Z', 'Y'] },
    query: 'ATE(X -> Y)',
  };
}

const diag = (extra: Partial<Diagnostic> = {}): Diagnostic => ({
  code: 'M101',
  severity: 'error',
  message: 'Edge Z → X goes from the outcome side to the conditioning side (Condition 1: …)',
  span: null,
  path: '/edges/0',
  fix: 'Move X to the outcome side.',
  theorem: null,
  ...extra,
});

describe('parseFix', () => {
  it('parses the engine sentences', () => {
    expect(parseFix('Move X to the outcome side.', doc())).toEqual({
      kind: 'move-right',
      variables: ['X'],
    });
    expect(
      parseFix('Move Z to the outcome side (Conditions 1–2 then also move W).', {
        ...doc(),
        variables: [...doc().variables, { name: 'W', levels: 2 }],
      }),
    ).toEqual({ kind: 'move-right', variables: ['Z', 'W'] });
    expect(parseFix('Delete edge Z → X.', doc())).toEqual({
      kind: 'delete-edge',
      from: 'Z',
      to: 'X',
    });
    expect(
      parseFix(
        'Remove X from latent set U (assume no unmeasured confounding between X and Y).',
        doc(),
      ),
    ).toEqual({
      kind: 'remove-from-latent',
      variables: ['X'],
    });
    expect(parseFix('Remove the sides override and use the automatic assignment.', doc())).toEqual({
      kind: 'clear-sides',
    });
    expect(parseFix(null, doc())).toBeNull();
  });
});

describe('applyFix', () => {
  it('Condition 1: moving the head right closes over children and shared latents', () => {
    // Partition {left:[X], right:[Z,Y]}: Z→X violates Condition 1.
    const next = applyFix(doc(), diag(), { left: ['X'], right: ['Z', 'Y'] });
    expect(next?.sides).toEqual({ left: [], right: ['X', 'Y', 'Z'] });
  });

  it('Condition 1 with a forced extra variable (Z confounded with W)', () => {
    const d: Cobound = {
      schema_version: '1.0.0',
      variables: [
        { name: 'Y', levels: 2 },
        { name: 'Z', levels: 2 },
        { name: 'W', levels: 2 },
      ],
      edges: [{ from: 'Y', to: 'Z' }],
      latent_sets: [{ members: ['Z', 'W'] }],
      sides: { left: ['Z', 'W'], right: ['Y'] },
    };
    const next = applyFix(
      d,
      diag({
        message: 'Edge Y → Z goes from the outcome side to the conditioning side …',
        path: '/edges/0',
        fix: 'Move Z to the outcome side (Conditions 1–2 then also move W).',
      }),
      { left: ['Z', 'W'], right: ['Y'] },
    );
    expect(next?.sides).toEqual({ left: [], right: ['W', 'Y', 'Z'] });
  });

  it('deleting the offending edge and clearing automatic sides', () => {
    const del = applyFix(doc(), diag({ fix: 'Delete edge Z → X.' }), {
      left: ['X'],
      right: ['Z', 'Y'],
    });
    expect(del?.edges).toEqual([{ from: 'X', to: 'Y' }]);
    const auto = applyFix(
      doc(),
      diag({ fix: 'Remove the sides override and use the automatic assignment.' }),
      { left: ['X'], right: ['Z', 'Y'] },
    );
    expect(auto?.sides).toBeUndefined();
  });

  it('Condition 2: removing the left member from the latent set', () => {
    const d: Cobound = {
      ...doc(),
      sides: { left: ['Z', 'X'], right: ['Y'] },
    };
    const next = applyFix(
      d,
      diag({
        code: 'M102',
        message: 'Latent set U confounds X on the conditioning side with Y on the outcome side …',
        path: '/latent_sets/0',
        fix: 'Remove X from latent set U (assume no unmeasured confounding between X and Y).',
      }),
      { left: ['Z', 'X'], right: ['Y'] },
    );
    expect(next?.latent_sets).toEqual([]);
  });

  it('moving to the left removes the forced closure from the right side', () => {
    const next = applyFix(doc(), diag({ fix: 'Move Z to the conditioning side.' }), {
      left: ['X'],
      right: ['Z', 'Y'],
    });
    // Z alone: no parents, no shared latents, so only Z moves.
    expect(next?.sides).toEqual({ left: ['Z', 'X'], right: ['Y'] });
  });

  it('returns null when there is nothing to apply', () => {
    expect(applyFix(doc(), diag({ fix: null }), null)).toBeNull();
    expect(applyFix(doc(), diag({ fix: 'Something unusual.' }), null)).toBeNull();
  });
});

describe('highlight helpers', () => {
  it('reads the offending edge/latent from the path, then the payload', () => {
    expect(offendingEdge(doc(), diag())).toEqual({ from: 'Z', to: 'X' });
    expect(offendingEdge(doc(), diag({ path: '/query', edges: [{ from: 'X', to: 'Y' }] }))).toEqual(
      {
        from: 'X',
        to: 'Y',
      },
    );
    expect(offendingLatentIndex(diag({ code: 'M102', path: '/latent_sets/2' }))).toBe(2);
  });
});
