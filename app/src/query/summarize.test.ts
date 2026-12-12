import { describe, expect, it } from 'vitest';
import type { Cobound } from '../model/types';
import { ONLY_R_EXPLANATION, summarizeConstraint } from './summarize';

const DOC: Cobound = {
  schema_version: '1.0.0',
  variables: [
    { name: 'Z', levels: 2 },
    { name: 'X', levels: 2, role: 'exposure' },
    { name: 'Y', levels: 2, role: 'outcome' },
  ],
  edges: [
    { from: 'Z', to: 'X' },
    { from: 'X', to: 'Y' },
  ],
  parameters: [{ name: 'delta', lower: '0', upper: '1' }],
};

describe('summarizeConstraint', () => {
  it('calls a monotonicity restriction "removes defiers"', () => {
    expect(summarizeConstraint('X(Z = 1) >= X(Z = 0)', DOC)).toContain('removes defiers');
    expect(summarizeConstraint('X(Z = 1) ≥ X(Z = 0)', DOC)).toContain('removes defiers');
  });

  it('summarizes other response-type restrictions', () => {
    const summary = summarizeConstraint('X(Z = 1) == 1', DOC);
    expect(summary).toContain('Response-type restriction');
    expect(summary).toContain('removes every response-type profile');
  });

  it('summarizes probability restrictions and names parameters', () => {
    const summary = summarizeConstraint('p{X(Z = 1) = 0; X(Z = 0) = 1} <= delta', DOC);
    expect(summary).toContain('Linear restriction on counterfactual probabilities');
    expect(summary).toContain('delta');
  });

  it('explains empty and unparseable constraints', () => {
    expect(summarizeConstraint('', DOC)).toBe('Empty constraint.');
    expect(summarizeConstraint('X(Z = 1) != X(Z = 0)', DOC)).toContain('Does not parse yet');
  });

  it('states OnlyR correctly: linear in q, sharp only under Proposition 4', () => {
    expect(ONLY_R_EXPLANATION).toContain('linear functional of q');
    expect(ONLY_R_EXPLANATION).toContain('not of the observable distribution');
    expect(ONLY_R_EXPLANATION).toContain('Proposition 4');
    expect(ONLY_R_EXPLANATION).toContain('not guaranteed');
    expect(ONLY_R_EXPLANATION).not.toContain('linear functional of the observable');
  });
});
