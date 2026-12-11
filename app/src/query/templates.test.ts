import { describe, expect, it } from 'vitest';
import type { Cobound } from '../model/types';
import { isQuery } from './parse';
import { TEMPLATES } from './templates';

const BP: Cobound = {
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
  latent_sets: [{ members: ['X', 'Y'] }],
  query: 'ATE(X -> Y)',
};

const MEDIATOR: Cobound = {
  ...BP,
  variables: [...BP.variables, { name: 'M', levels: 2 }],
  edges: [...BP.edges, { from: 'X', to: 'M' }, { from: 'M', to: 'Y' }],
};

function template(id: string) {
  const t = TEMPLATES.find((t) => t.id === id);
  if (!t) throw new Error(`no template ${id}`);
  return t;
}

describe('template gallery', () => {
  it('offers ATE, CDE, NDE, NIE, PNS and the complier proportion', () => {
    expect(TEMPLATES.map((t) => t.id)).toEqual(['ate', 'cde', 'nde', 'nie', 'pns', 'complier']);
  });

  it('fills templates from the model and they parse as queries', () => {
    for (const t of TEMPLATES) {
      const doc = t.id === 'ate' || t.id === 'pns' || t.id === 'complier' ? BP : MEDIATOR;
      expect(t.admissible(doc).ok, t.id).toBe(true);
      const text = t.text(doc);
      expect(isQuery(text), `${t.id}: ${text}`).toBe(true);
    }
    expect(template('ate').text(BP)).toBe('ATE(X -> Y)');
    expect(template('cde').text(MEDIATOR)).toBe('CDE(X -> Y | M = 0)');
    expect(template('nde').text(MEDIATOR)).toBe('NDE(X -> Y via M)');
    expect(template('nie').text(MEDIATOR)).toBe('NIE(X -> Y via M)');
    expect(template('pns').text(BP)).toBe('PNS(X -> Y)');
    expect(template('complier').text(BP)).toBe(
      'p{X(Z = 1) = 1; X(Z = 0) = 0} - p{X(Z = 1) = 0; X(Z = 0) = 1}',
    );
  });

  it('disables inadmissible templates with a reason', () => {
    // No mediator in the Balke-Pearl model.
    for (const id of ['cde', 'nde', 'nie']) {
      const admissible = template(id).admissible(BP);
      expect(admissible.ok, id).toBe(false);
      if (!admissible.ok) expect(admissible.reason).toContain('mediator');
    }
    // No instrument without an edge into the exposure.
    const noInstrument: Cobound = {
      ...BP,
      edges: [{ from: 'X', to: 'Y' }],
    };
    const admissible = template('complier').admissible(noInstrument);
    expect(admissible.ok).toBe(false);
    if (!admissible.ok) expect(admissible.reason).toContain('instrument');
  });
});
