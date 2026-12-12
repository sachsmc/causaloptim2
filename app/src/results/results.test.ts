import { describe, expect, it } from 'vitest';
import { mulberry32, parseCsv, percentile, resampleRows } from './csv';
import { empiricalProbabilities, defaultProbabilities, manualCountsAsCells } from './probs';
import { gridValues } from './SensitivityPlot';
import { formatForm } from './formatTerm';
import type { BoundResult } from '../model/types';

describe('parseCsv', () => {
  it('parses variables and integer rows', () => {
    const data = parseCsv('Z,X,Y\n0,0,0\n1,1,1\n');
    expect(data).toEqual({
      variables: ['Z', 'X', 'Y'],
      counts: false,
      rows: [
        [0, 0, 0],
        [1, 1, 1],
      ],
    });
  });

  it('marks a trailing count column as a counts table', () => {
    const data = parseCsv('Z,X,Y,count\n0,0,0,3\n');
    expect(data.variables).toEqual(['Z', 'X', 'Y']);
    expect(data.counts).toBe(true);
    expect(data.rows).toEqual([[0, 0, 0, 3]]);
  });

  it('rejects non-integer levels and wrong field counts', () => {
    expect(() => parseCsv('Z,X\n0,0.5\n')).toThrow(/not an integer level/);
    expect(() => parseCsv('Z,X\n0\n')).toThrow(/expected 2/);
    expect(() => parseCsv('Z,X\n')).toThrow(/header row/);
  });
});

describe('bootstrap helpers', () => {
  it('mulberry32 is deterministic and resampling keeps the row count', () => {
    const a = mulberry32(7);
    const b = mulberry32(7);
    expect([a(), a(), a()]).toEqual([b(), b(), b()]);
    const data = { variables: ['Z'], counts: false, rows: [[0], [1], [2]] };
    const sample = resampleRows(data, mulberry32(3));
    expect(sample.rows).toHaveLength(3);
    expect(sample.rows.every((r) => [0, 1, 2].includes(r[0] as number))).toBe(true);
  });

  it('resamples individuals from counts, weighted by count, keeping N', () => {
    // One dominant cell: most draws must land there (weighted), and the
    // resample is re-aggregated counts, not one row per cell.
    const data = {
      variables: ['Z'],
      counts: true,
      rows: [
        [0, 90],
        [1, 10],
      ],
    };
    for (const seed of [1, 2, 3, 4, 5]) {
      const sample = resampleRows(data, mulberry32(seed));
      const total = sample.rows.reduce((s, r) => s + (r[1] as number), 0);
      expect(total).toBe(100);
      const zeros = sample.rows.find((r) => r[0] === 0)?.[1] ?? 0;
      expect(zeros).toBeGreaterThan(50);
    }
  });

  it('percentile picks the requested order statistic', () => {
    expect(percentile([1, 2, 3, 4], 0.5)).toBe(3);
    expect(percentile([], 0.5)).toBeNaN();
  });
});

describe('defaultProbabilities', () => {
  it('is uniform within each conditioning stratum', () => {
    const bounds = {
      observables: {
        a: { event: { X: 0 }, given: { Z: 0 } },
        b: { event: { X: 1 }, given: { Z: 0 } },
        c: { event: { X: 0 }, given: { Z: 1 } },
      },
    } as unknown as BoundResult;
    expect(defaultProbabilities(bounds)).toEqual({ a: '1/2', b: '1/2', c: '1/1' });
  });
});

describe('gridValues', () => {
  it('spans the range inclusively with exact rationals', () => {
    expect(gridValues('0', '1', 3)).toEqual(['0', '1/2', '1']);
    expect(gridValues('1/4', '3/4', 2)).toEqual(['1/4', '3/4']);
  });
});

describe('empiricalProbabilities', () => {
  it('derives n(event, given)/n(given) from counts, mirroring the engine', () => {
    const observables = {
      a: { event: { X: 0 }, given: { Z: 0 } },
      b: { event: { X: 1 }, given: { Z: 0 } },
      c: { event: { X: 0 }, given: { Z: 1 } },
      d: { event: { X: 1 }, given: { Z: 1 } },
    };
    const table = {
      variables: ['Z', 'X'],
      counts: true,
      rows: [
        [0, 0, 30],
        [0, 1, 10],
        [1, 0, 1],
        [1, 1, 3],
      ],
    };
    expect(empiricalProbabilities(observables, table)).toEqual({
      a: '3/4',
      b: '1/4',
      c: '1/4',
      d: '3/4',
    });
  });

  it('returns null for interventional observables', () => {
    const observables = { a: { event: { X: 0 }, given: { Z: 0 }, do: { X: 0 } } };
    expect(
      empiricalProbabilities(observables, { variables: ['Z', 'X'], counts: false, rows: [[0, 0]] }),
    ).toBeNull();
  });
});

describe('manualCountsAsCells', () => {
  it('builds the engine counts input when observables are joint cells', () => {
    const observables = {
      a: { event: { X: 0 }, given: { Z: 0 } },
      b: { event: { X: 1 }, given: { Z: 0 } },
      c: { event: { X: 0 }, given: { Z: 1 } },
      d: { event: { X: 1 }, given: { Z: 1 } },
    };
    expect(manualCountsAsCells(observables, { a: '3', b: '1', c: '2', d: '4' })).toEqual({
      variables: ['X', 'Z'],
      rows: [
        [0, 0, 3],
        [1, 0, 1],
        [0, 1, 2],
        [1, 1, 4],
      ],
    });
    expect(manualCountsAsCells(observables, { a: '1/2' })).toBeNull();
  });
});

describe('formatForm with parameters', () => {
  it('renders parameter coefficients after the probability terms', () => {
    const bounds = {
      observables: { p_X_0: { event: { X: 0 }, given: {} } },
    } as unknown as BoundResult;
    const term = {
      constant: '0',
      coefficients: { p_X_0: '1' },
      parameter_coefficients: { delta: '-2' },
    };
    expect(formatForm(bounds, term, 'latex')).toContain('\\delta');
    expect(formatForm(bounds, term, 'latex')).not.toContain('\\delta_{delta}');
    expect(formatForm(bounds, term, 'text')).toContain('delta');
  });
});
