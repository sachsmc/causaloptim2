import { describe, expect, it } from 'vitest';
import { checkModelStructure } from './checks';
import type { Cobound, Observation } from './types';

const check = (observation?: Observation) => {
  const doc: Cobound = {
    schema_version: '1.1.0',
    variables: [
      { name: 'X', levels: 2 },
      { name: 'Y', levels: 3 },
      { name: 'Z', levels: 2 },
    ],
    edges: [],
    observation,
  };
  return checkModelStructure(doc);
};

describe('observation structural checks', () => {
  it('accepts default, selection, missing cells, marginal tables and arms', () => {
    expect(check()).toEqual([]);
    expect(check({ regime: 'selection', condition: { Z: 1 } })).toEqual([]);
    expect(check({ regime: 'missing_cells', cells: [{ Y: 2 }] })).toEqual([]);
    expect(
      check({
        regime: 'marginal',
        tables: [{ variables: ['X'], condition: { Y: 2 }, missing_cells: [{ Y: 2, X: 0 }] }],
        arms: [{ do: { X: 1 }, observe: ['Y'] }],
      }),
    ).toEqual([]);
    expect(
      check({ regime: 'experimental', arms: [{ do: { Z: 0 }, observe: ['X', 'Y'] }] }),
    ).toEqual([]);
  });

  it('checks selection and missing-cell assignments', () => {
    expect(check({ regime: 'selection', condition: { W: 0, X: 2 } })).toEqual([
      { path: '/observation/condition', message: 'variable W is undeclared' },
      { path: '/observation/condition', message: 'X = 2 is out of range' },
    ]);
    expect(check({ regime: 'missing_cells', cells: [{ W: 0 }, { Y: 3 }] })).toEqual([
      { path: '/observation/cells/0', message: 'variable W is undeclared' },
      { path: '/observation/cells/1', message: 'Y = 3 is out of range' },
    ]);
  });

  it('checks table variables, conditions and missing patterns including table membership', () => {
    expect(
      check({
        regime: 'marginal',
        tables: [
          {
            variables: ['X', 'W'],
            condition: { Y: 3, Q: 0 },
            missing_cells: [{ Y: 2, Z: 0 }, { W: 0 }, { X: 2 }],
          },
        ],
      }),
    ).toEqual([
      { path: '/observation/tables/0/variables', message: 'variable W is undeclared' },
      { path: '/observation/tables/0/condition', message: 'Y = 3 is out of range' },
      { path: '/observation/tables/0/condition', message: 'variable Q is undeclared' },
      {
        path: '/observation/tables/0/missing_cells/0',
        message: 'Z is not a variable of the table',
      },
      { path: '/observation/tables/0/missing_cells/1', message: 'variable W is undeclared' },
      { path: '/observation/tables/0/missing_cells/2', message: 'X = 2 is out of range' },
    ]);
  });

  it('checks intervention assignments and observed variables in every arm', () => {
    expect(
      check({
        regime: 'joint',
        arms: [
          { do: { X: 2, W: 0 }, observe: ['X', 'Q'] },
          { do: { Y: 0 }, observe: ['Y'] },
        ],
      }),
    ).toEqual([
      { path: '/observation/arms/0/do', message: 'X = 2 is out of range' },
      { path: '/observation/arms/0/do', message: 'variable W is undeclared' },
      { path: '/observation/arms/0/observe', message: 'X is both set and observed' },
      { path: '/observation/arms/0/observe', message: 'observed variable Q is undeclared' },
      { path: '/observation/arms/1/observe', message: 'Y is both set and observed' },
    ]);
  });
});
