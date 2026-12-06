import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { EXAMPLES } from '../engine/mock';
import type { Cobound } from '../model/types';
import { parseCobound, serializeCobound, validateCobound } from './validate';

describe('.cobound validation (ajv, draft 2020-12 + spec/README.md §5)', () => {
  it.each(EXAMPLES.map((e) => [e.id, e.text] as const))('accepts the example %s', (_id, text) => {
    const out = parseCobound(text);
    expect(out.ok, out.ok ? '' : JSON.stringify(out.errors)).toBe(true);
  });

  const base = (): Cobound => structuredClone(EXAMPLES.find((e) => e.id === 'balke-pearl')!.model);

  it('rejects text that is not JSON', () => {
    const out = parseCobound('{ nope');
    expect(out).toMatchObject({ ok: false, errors: [{ kind: 'json' }] });
  });

  it('rejects unknown top-level fields (schema)', () => {
    const errors = validateCobound({ ...base(), surprise: 1 });
    expect(errors.some((e) => e.kind === 'schema')).toBe(true);
  });

  it('rejects a missing required field and a bad level count (schema)', () => {
    const noEdges = base() as Partial<Cobound>;
    delete noEdges.edges;
    expect(validateCobound(noEdges).some((e) => e.kind === 'schema')).toBe(true);
    const m = base();
    m.variables[0] = { name: 'Z', levels: 1 };
    expect(validateCobound(m).some((e) => e.kind === 'schema')).toBe(true);
  });

  it('rejects reserved variable names (schema)', () => {
    const m = base();
    m.variables[0] = { name: 'ATE', levels: 2 };
    expect(validateCobound(m).length).toBeGreaterThan(0);
  });

  it('rejects checks beyond JSON Schema: cycle, duplicates, labels, sides, monotone edges', () => {
    const cyc = base();
    cyc.edges.push({ from: 'Y', to: 'Z' });
    expect(validateCobound(cyc)).toContainEqual(
      expect.objectContaining({ kind: 'model', message: 'the directed graph has a cycle' }),
    );

    const dup = base();
    dup.variables.push({ name: 'Z', levels: 2 });
    expect(validateCobound(dup).map((e) => e.message)).toContain('duplicate variable name Z');

    const labels = base();
    labels.variables[1] = { name: 'X', levels: 2, labels: ['a', 'b', 'c'] };
    expect(validateCobound(labels)[0]?.path).toBe('/variables/1/labels');

    const sides = base();
    sides.sides = { left: ['Z'], right: ['X'] };
    expect(validateCobound(sides).map((e) => e.path)).toContain('/sides');

    const mono = base();
    mono.monotone_edges = [{ from: 'Z', to: 'Y' }];
    expect(validateCobound(mono).map((e) => e.path)).toContain('/monotone_edges/0');

    const undeclared = base();
    undeclared.edges.push({ from: 'Z', to: 'W' });
    undeclared.latent_sets = [{ members: ['X', 'W'] }];
    const msgs = validateCobound(undeclared).map((e) => e.message);
    expect(msgs.some((s) => s.includes('undeclared'))).toBe(true);
  });

  it('checks parameter ranges and reduced rationals', () => {
    const m = EXAMPLES.find((e) => e.id === 'iv-defiers-delta')!.model;
    const bad = structuredClone(m);
    bad.parameters = [{ name: 'delta', lower: '0', upper: '1/10', default: '1/5' }];
    expect(
      validateCobound(bad)
        .map((e) => e.message)
        .join(),
    ).toMatch(/lower <= default <= upper/);
    const unreduced = structuredClone(m);
    unreduced.parameters = [{ name: 'delta', lower: '0', upper: '2/4' }];
    expect(validateCobound(unreduced).length).toBeGreaterThan(0);
  });

  it('rejects a newer minor schema version with an upgrade message', () => {
    const errors = validateCobound({ ...base(), schema_version: '1.2.0', futureField: true });
    expect(errors).toHaveLength(1);
    expect(errors[0]).toMatchObject({ kind: 'version' });
    expect(errors[0]?.message).toMatch(/Upgrade/);
  });

  it('checks selection-regime conditions', () => {
    const m = EXAMPLES.find((e) => e.id === 'ods-iv')!.model;
    const bad = structuredClone(m);
    bad.observation = { regime: 'selection', condition: { S: 5 } };
    expect(validateCobound(bad).map((e) => e.path)).toContain('/observation/condition');
  });

  it('round-trips through serialize and parse, keeping metadata, layout and extensions', () => {
    const m = base();
    m.extensions = { 'x-test': { a: 1 } };
    const text = serializeCobound(m);
    expect(text.endsWith('\n')).toBe(true);
    expect(text).toContain('\n  "variables"');
    const out = parseCobound(text);
    expect(out.ok && out.doc).toEqual(m);
  });

  it.each(['iv_bivariate', 'iv_experimental_arm', 'iv_missing_cell', 'iv_missing_x1_z1'])(
    'round-trips the X1 corpus project %s without losing any object fields',
    (id) => {
      const text = readFileSync(`../corpus/cases/${id}.cobound`, 'utf8');
      const original: unknown = JSON.parse(text);
      const parsed = parseCobound(text);
      expect(parsed.ok, parsed.ok ? '' : JSON.stringify(parsed.errors)).toBe(true);
      if (!parsed.ok) return;
      expect(parsed.doc).toEqual(original);
      const serialized = serializeCobound(parsed.doc);
      expect(JSON.parse(serialized)).toEqual(original);
      const reopened = parseCobound(serialized);
      expect(reopened).toEqual({ ok: true, doc: original });
    },
  );
});
