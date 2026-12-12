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
  it('offers ATE, CDE, NDE, NIE, PNS, compliers and compliers minus defiers', () => {
    expect(TEMPLATES.map((t) => t.id)).toEqual([
      'ate',
      'cde',
      'nde',
      'nie',
      'pns',
      'complier',
      'complier-defier',
    ]);
  });

  it('fills templates from the model and they parse as queries', () => {
    for (const t of TEMPLATES) {
      const doc = t.id === 'ate' || t.id === 'pns' || t.id.startsWith('complier') ? BP : MEDIATOR;
      expect(t.admissible(doc).ok, t.id).toBe(true);
      const text = t.text(doc);
      expect(isQuery(text), `${t.id}: ${text}`).toBe(true);
    }
    expect(template('ate').text(BP)).toBe('ATE(X -> Y)');
    expect(template('cde').text(MEDIATOR)).toBe('CDE(X -> Y | M = 0)');
    expect(template('nde').text(MEDIATOR)).toBe('NDE(X -> Y via M)');
    expect(template('nie').text(MEDIATOR)).toBe('NIE(X -> Y via M)');
    expect(template('pns').text(BP)).toBe('PNS(X -> Y)');
    expect(template('complier').text(BP)).toBe('p{X(Z = 1) = 1; X(Z = 0) = 0}');
    expect(template('complier-defier').text(BP)).toBe(
      'p{X(Z = 1) = 1; X(Z = 0) = 0} - p{X(Z = 1) = 0; X(Z = 0) = 1}',
    );
  });

  it('infers exposure and outcome on rj_med_nde0 (no roles)', () => {
    // corpus/cases/rj_med_nde0.cobound: variables X, Y, M in that order,
    // edges M->Y, X->M, X->Y. Declaration order alone would give
    // ATE(X -> M) and no mediator; the outcome is the sink Y and the
    // exposure its (first-declared) parent X, and M mediates X -> Y.
    const RJ_MED_NDE0: Cobound = {
      schema_version: '1.0.0',
      variables: [
        { name: 'X', levels: 2 },
        { name: 'Y', levels: 2 },
        { name: 'M', levels: 2 },
      ],
      edges: [
        { from: 'M', to: 'Y' },
        { from: 'X', to: 'M' },
        { from: 'X', to: 'Y' },
      ],
      query: 'p{Y(M(X = 0), X = 1) = 1} - p{Y(M(X = 0), X = 0) = 1}',
    };
    expect(template('ate').text(RJ_MED_NDE0)).toBe('ATE(X -> Y)');
    expect(template('pns').text(RJ_MED_NDE0)).toBe('PNS(X -> Y)');
    for (const id of ['cde', 'nde', 'nie']) {
      const admissible = template(id).admissible(RJ_MED_NDE0);
      expect(admissible.ok, id).toBe(true);
    }
    expect(template('cde').text(RJ_MED_NDE0)).toBe('CDE(X -> Y | M = 0)');
    expect(template('nde').text(RJ_MED_NDE0)).toBe('NDE(X -> Y via M)');
    expect(template('nie').text(RJ_MED_NDE0)).toBe('NIE(X -> Y via M)');
    // Same answer from the DAG alone, with no query to read roles from.
    const dagOnly: Cobound = { ...RJ_MED_NDE0, query: '' };
    expect(template('ate').text(dagOnly)).toBe('ATE(X -> Y)');
    expect(template('cde').admissible(dagOnly).ok).toBe(true);
  });

  it('does not read roles off a p{...} query (iv_complier_defier, no roles)', () => {
    // corpus/cases/iv_complier_defier.cobound: Z -> X -> Y, no roles, and
    // a complier query whose counterfactual head is the exposure X, not
    // the outcome. Reading the head as the outcome flipped the gallery
    // to Z -> X and disabled the complier templates.
    const COMPLIER_DEFIER: Cobound = {
      schema_version: '1.0.0',
      variables: [
        { name: 'Z', levels: 2 },
        { name: 'X', levels: 2 },
        { name: 'Y', levels: 2 },
      ],
      edges: [
        { from: 'X', to: 'Y' },
        { from: 'Z', to: 'X' },
      ],
      latent_sets: [{ members: ['X', 'Y'] }],
      query: 'p{X(Z = 1) = 1; X(Z = 0) = 0} - p{X(Z = 1) = 0; X(Z = 0) = 1}',
    };
    expect(template('ate').text(COMPLIER_DEFIER)).toBe('ATE(X -> Y)');
    expect(template('pns').text(COMPLIER_DEFIER)).toBe('PNS(X -> Y)');
    for (const id of ['complier', 'complier-defier']) {
      const admissible = template(id).admissible(COMPLIER_DEFIER);
      expect(admissible.ok, id).toBe(true);
    }
    expect(template('complier').text(COMPLIER_DEFIER)).toBe('p{X(Z = 1) = 1; X(Z = 0) = 0}');
    expect(template('complier-defier').text(COMPLIER_DEFIER)).toBe(
      'p{X(Z = 1) = 1; X(Z = 0) = 0} - p{X(Z = 1) = 0; X(Z = 0) = 1}',
    );
  });

  it('is idempotent on Balke-Pearl without roles: applying a template does not flip the gallery', () => {
    // Set each template's own text as the query; the gallery must still
    // infer X -> Y (from the shorthand, or the DAG for a p{...} text)
    // and keep the complier templates enabled (Z is X's instrument).
    const BP_NO_ROLES: Cobound = {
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
      query: '',
    };
    for (const t of TEMPLATES) {
      const withOwnText: Cobound = { ...BP_NO_ROLES, query: t.text(BP_NO_ROLES) };
      expect(template('ate').text(withOwnText), t.id).toBe('ATE(X -> Y)');
      expect(template('complier').admissible(withOwnText).ok, t.id).toBe(true);
      expect(template('complier-defier').admissible(withOwnText).ok, t.id).toBe(true);
    }
  });

  it('picks the most upstream parent as exposure when the mediator is declared first', () => {
    // rj_med_nde0 with variables declared M, X, Y and an empty query:
    // the parents of the outcome Y are M (declared first) and X, and M
    // is reachable from X, so the exposure is X, not M.
    const MEDIATOR_FIRST: Cobound = {
      schema_version: '1.0.0',
      variables: [
        { name: 'M', levels: 2 },
        { name: 'X', levels: 2 },
        { name: 'Y', levels: 2 },
      ],
      edges: [
        { from: 'M', to: 'Y' },
        { from: 'X', to: 'M' },
        { from: 'X', to: 'Y' },
      ],
      query: '',
    };
    expect(template('ate').text(MEDIATOR_FIRST)).toBe('ATE(X -> Y)');
    expect(template('pns').text(MEDIATOR_FIRST)).toBe('PNS(X -> Y)');
    for (const id of ['cde', 'nde', 'nie']) {
      const admissible = template(id).admissible(MEDIATOR_FIRST);
      expect(admissible.ok, id).toBe(true);
    }
    expect(template('cde').text(MEDIATOR_FIRST)).toBe('CDE(X -> Y | M = 0)');
    expect(template('nde').text(MEDIATOR_FIRST)).toBe('NDE(X -> Y via M)');
    expect(template('nie').text(MEDIATOR_FIRST)).toBe('NIE(X -> Y via M)');
  });

  it('does not pick the selection indicator as the outcome (ods_iv)', () => {
    // corpus/cases/ods_iv.cobound: Z -> X -> Y -> S with
    // observation {regime: "selection", condition: {S: 1}}. The sink is
    // the sampling indicator S, so the plain DAG fallback gave
    // ATE(Y -> S) / PNS(Y -> S) and the complier templates used X as the
    // instrument; S is downstream of the outcome, so the gallery must
    // give ATE(X -> Y) with Z as the instrument.
    const ODS_IV: Cobound = {
      schema_version: '1.0.0',
      variables: [
        { name: 'Z', levels: 2 },
        { name: 'X', levels: 2 },
        { name: 'Y', levels: 2 },
        { name: 'S', levels: 2 },
      ],
      edges: [
        { from: 'X', to: 'Y' },
        { from: 'Y', to: 'S' },
        { from: 'Z', to: 'X' },
      ],
      latent_sets: [{ members: ['S', 'X', 'Y'], name: 'Ur' }],
      observation: { regime: 'selection', condition: { S: 1 } },
      query: 'p{Y(X = 1) = 1} - p{Y(X = 0) = 1}',
    };
    expect(template('ate').text(ODS_IV)).toBe('ATE(X -> Y)');
    expect(template('pns').text(ODS_IV)).toBe('PNS(X -> Y)');
    for (const id of ['complier', 'complier-defier']) {
      const admissible = template(id).admissible(ODS_IV);
      expect(admissible.ok, id).toBe(true);
    }
    expect(template('complier').text(ODS_IV)).toBe('p{X(Z = 1) = 1; X(Z = 0) = 0}');
    expect(template('complier-defier').text(ODS_IV)).toBe(
      'p{X(Z = 1) = 1; X(Z = 0) = 0} - p{X(Z = 1) = 0; X(Z = 0) = 1}',
    );
    // The same DAG without the selection regime keeps the old answer: S is
    // an ordinary sink and would be taken as the outcome.
    const noObservation: Cobound = { ...ODS_IV };
    delete noObservation.observation;
    expect(template('ate').text(noObservation)).toBe('ATE(Y -> S)');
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
