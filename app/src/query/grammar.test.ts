// Lezer grammar vs spec/syntax-inventory.md (card A3 acceptance criterion):
// every string in the inventory parses from the start symbol the inventory
// says it should, and every negative string parses from neither.
import { describe, expect, it } from 'vitest';
import annotations from '../../../spec/tools/inventory-annotations.json';
import { isConstraint, isQuery, parseInput } from './parse';

interface Row {
  expect: string;
  as?: string;
  instance?: string;
  ascii?: string;
}

const rows = annotations.strings as Record<string, Row>;

// Typeset/schematic rows are stored in their printed form; the annotation
// gives the ASCII/instance form that was actually parsed (see the
// inventory's "How to read this table"). One typeset row (a LaTeX `\geq`
// in prose) has no `ascii` field: its ASCII form is the code block on the
// same line of the source, given in the note.
const ASCII_OVERRIDES: Record<string, string> = {
  'X(Z = 1) $\\geq$ X(Z = 0)': 'X(Z = 1) >= X(Z = 0)',
};

function surfaceForm(text: string, row: Row): string {
  if (row.instance) return row.instance;
  if (row.ascii) return row.ascii;
  return ASCII_OVERRIDES[text] ?? text;
}

describe('Lezer grammar parses spec/syntax-inventory.md', () => {
  it('covers every distinct inventory string', () => {
    expect(Object.keys(rows).length).toBeGreaterThan(0);
    // 65 distinct strings in the generated inventory (172 rows).
    expect(Object.keys(rows)).toHaveLength(65);
  });

  for (const [text, row] of Object.entries(rows)) {
    const kind = row.expect === 'schematic' || row.expect === 'typeset' ? row.as : row.expect;
    const surface = surfaceForm(text, row);

    if (kind === 'query') {
      it(`parses query: ${JSON.stringify(surface)}`, () => {
        expect(isQuery(surface), parseInput(surface).tree.toString()).toBe(true);
      });
    } else if (kind === 'constraint') {
      it(`parses constraint: ${JSON.stringify(surface)}`, () => {
        expect(isConstraint(surface), parseInput(surface).tree.toString()).toBe(true);
      });
    } else {
      it(`rejects: ${JSON.stringify(text)}`, () => {
        expect(isQuery(text)).toBe(false);
        expect(isConstraint(text)).toBe(false);
      });
    }
  }

  it('distinguishes queries from constraints', () => {
    expect(isQuery('p{Y(X = 1) = 1} - p{Y(X = 0) = 1}')).toBe(true);
    expect(isConstraint('p{Y(X = 1) = 1} - p{Y(X = 0) = 1}')).toBe(false);
    expect(isConstraint('X(Z = 1) >= X(Z = 0)')).toBe(true);
    expect(isQuery('X(Z = 1) >= X(Z = 0)')).toBe(false);
    expect(isConstraint('p{X(Z = 1) = 0; X(Z = 0) = 1} <= 1/2')).toBe(true);
  });

  it('accepts the EBNF additions beyond the 1.x inventory', () => {
    for (const q of [
      'ATE(X -> Y)',
      'CDE(X -> Y | M = 0)',
      'NDE(X -> Y via M)',
      'NIE(X -> Y via M1, M2; ref = 1)',
      'PNS(X -> Y; level0 = 0)',
      '2*ATE(X -> Y)',
      '-p{Y(X = 1) = 1} + p{Y(X = 0) = 1}',
      '(p{Y(X = 1) = 1} - p{Y(X = 0) = 1})',
      '0.5*p{Y(X = 1) = 1}',
      'p{Y(X = 1) = 1} + 1',
    ]) {
      expect(isQuery(q), q).toBe(true);
    }
    expect(isConstraint('X(Z = 1) ≥ X(Z = 0)')).toBe(true);
    expect(isConstraint('Y(X = 1, M = M) >= Y(X = 0, M = M)')).toBe(true);
  });

  it('rejects malformed inputs with error nodes at the bad span', () => {
    for (const bad of [
      'p{Y(X = ) = 1}',
      'p{{bad_query=+(()}',
      '{Y (X = 1) = 1}',
      'X(Z = 1) != X(Z = 0)',
    ]) {
      const parsed = parseInput(bad);
      expect(parsed.ok, bad).toBe(false);
      expect(parsed.errors.length, bad).toBeGreaterThan(0);
    }
  });

  it('does not reserve the shorthand option names as identifiers', () => {
    // treat / control / level / level0 / ref are contextual in the EBNF
    // (option position only); the engine accepts them as variable names.
    for (const name of ['treat', 'control', 'level', 'level0', 'ref']) {
      const q = `ATE(${name} -> Y)`;
      expect(isQuery(q), q).toBe(true);
      expect(isQuery(`p{Y(${name} = 1) = 1}`), name).toBe(true);
      expect(isConstraint(`${name}(Z = 1) >= ${name}(Z = 0)`), name).toBe(true);
      expect(isQuery(`ATE(X -> Y; ${name} = 0)`), name).toBe(true);
    }
    expect(isQuery('ATE(treat -> Y; treat = 1, control = 0)')).toBe(true);
    expect(isQuery('ATE(X -> Y; level = 0)')).toBe(true);
    // The genuinely reserved words still cannot be variable names.
    for (const name of ['p', 'via', 'ATE', 'CDE', 'NDE', 'NIE', 'PNS']) {
      expect(isQuery(`ATE(${name} -> Y)`), name).toBe(false);
    }
  });
});
