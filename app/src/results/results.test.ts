import { describe, expect, it } from 'vitest';
import { mulberry32, parseCsv, percentile, resampleRows } from './csv';
import { defaultProbabilities } from './probs';
import { gridValues } from './SensitivityPlot';
import { formatForm } from './formatTerm';
import type { BoundResult } from '../model/types';

describe('parseCsv', () => {
  it('parses variables and integer rows', () => {
    const data = parseCsv('Z,X,Y\n0,0,0\n1,1,1\n');
    expect(data).toEqual({
      variables: ['Z', 'X', 'Y'],
      rows: [
        [0, 0, 0],
        [1, 1, 1],
      ],
    });
  });

  it('keeps a trailing count column as the row weight', () => {
    const data = parseCsv('Z,X,Y,count\n0,0,0,3\n');
    expect(data.variables).toEqual(['Z', 'X', 'Y']);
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
    const data = { variables: ['Z'], rows: [[0], [1], [2]] };
    const sample = resampleRows(data, mulberry32(3));
    expect(sample.rows).toHaveLength(3);
    expect(sample.rows.every((r) => [0, 1, 2].includes(r[0] as number))).toBe(true);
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
    expect(formatForm(bounds, term, 'latex')).toContain('\\delta_{delta}');
    expect(formatForm(bounds, term, 'text')).toContain('delta');
  });
});
