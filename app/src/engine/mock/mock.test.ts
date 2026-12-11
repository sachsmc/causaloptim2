import { describe, expect, it } from 'vitest';
import Ajv2020 from 'ajv/dist/2020.js';
import addFormats from 'ajv-formats';
import boundSchema from '../../../../spec/bound-result.schema.json';
import coboundSchema from '../../../../spec/cobound.schema.json';
import { EXAMPLES, createMockEngine } from './index';
import type { Cobound } from '../../model/types';
import type { ProgressMessage } from '../types';
import { symbolText } from '../../results/formatTerm';

const engine = createMockEngine({ stepDelayMs: 0 });
const balkePearl = EXAMPLES.find((e) => e.id === 'balke-pearl');

function bp(): Cobound {
  if (!balkePearl) throw new Error('balke-pearl example missing');
  return structuredClone(balkePearl.model);
}

describe('mock engine: canned data', () => {
  it('loads the nine example projects and the one full result from spec/examples', () => {
    expect(EXAMPLES).toHaveLength(9);
    expect(EXAMPLES.filter((e) => e.result).map((e) => e.id)).toEqual(['balke-pearl']);
  });

  it('the canned bound result satisfies bound-result.schema.json', () => {
    const ajv = new Ajv2020({ allErrors: true, strict: false });
    addFormats(ajv);
    ajv.addSchema(coboundSchema);
    const validate = ajv.compile(boundSchema);
    expect(validate(balkePearl?.result), JSON.stringify(validate.errors)).toBe(true);
  });
});

describe('mock engine: envelope and version', () => {
  it('answers version with api_version 1', async () => {
    const res = await engine.version();
    expect(res.ok).toBe(true);
    expect(res.api_version).toBe('1');
    expect(res.result?.engine_version).toMatch(/^mock/);
    expect(engine.kind).toBe('mock');
  });
});

describe('mock engine: compile / solve', () => {
  it('compile returns the canned sides and sizes for Balke-Pearl', async () => {
    const res = await engine.compile(bp());
    expect(res.ok).toBe(true);
    expect(res.result?.sides).toEqual({ left: ['Z'], right: ['X', 'Y'] });
    expect(res.result?.sizes).toEqual({ n_response_types: 16, n_observables: 8 });
    expect(res.diagnostics.map((d) => d.code)).toContain('X900');
  });

  it('compile estimates (and says so) for models without canned data', async () => {
    const m = EXAMPLES.find((e) => e.id === 'iv-monotone')?.model as Cobound;
    const res = await engine.compile(m);
    expect(res.ok).toBe(true);
    expect(res.diagnostics.map((d) => d.code)).toContain('X901');
  });

  it('compile rejects a cyclic graph with M100 diagnostics carrying a path', async () => {
    const m = bp();
    m.edges.push({ from: 'Y', to: 'Z' });
    const res = await engine.compile(m);
    expect(res.ok).toBe(false);
    expect(res.diagnostics[0]).toMatchObject({ code: 'M100', severity: 'error', path: '/edges' });
  });

  it('solve returns the Balke-Pearl result: 8 lower and 8 upper terms, 4 IV constraints', async () => {
    const progress: ProgressMessage[] = [];
    const res = await engine.solve(bp(), {}, { onProgress: (p) => progress.push(p) });
    expect(res.ok).toBe(true);
    expect(res.result?.lower.terms).toHaveLength(8);
    expect(res.result?.upper.terms).toHaveLength(8);
    expect(res.result?.observable_constraints).toHaveLength(4);
    expect(res.result?.sharpness.label).toBe('sharp');
    expect(progress.map((p) => p.phase)).toEqual(['construct', 'enumerate', 'prune', 'prune']);
    expect(progress.at(-1)?.fraction).toBe(1);
  });

  it('solve reports X902 for examples without a canned result', async () => {
    const m = EXAMPLES.find((e) => e.id === 'two-ivs')?.model as Cobound;
    const res = await engine.solve(m);
    expect(res.ok).toBe(false);
    expect(res.diagnostics[0]?.code).toBe('X902');
  });

  it('solve needs a query', async () => {
    const m = bp();
    delete m.query;
    const res = await engine.solve(m);
    expect(res.ok).toBe(false);
    expect(res.diagnostics[0]?.code).toBe('M102');
  });

  it('solve can be cancelled through the AbortSignal', async () => {
    const slow = createMockEngine({ stepDelayMs: 200 });
    const controller = new AbortController();
    const pending = slow.solve(bp(), {}, { signal: controller.signal });
    setTimeout(() => controller.abort(), 20);
    const res = await pending;
    expect(res.ok).toBe(false);
    expect(res.diagnostics[0]?.message).toMatch(/cancelled/);
  });
});

describe('mock engine: evaluate', () => {
  const result = balkePearl?.result;
  if (!result) throw new Error('missing result');
  // Uniform joint over (X, Y) given each Z: every p[X=x,Y=y|Z=z] = 1/4.
  const uniform = Object.fromEntries(Object.keys(result.observables).map((k) => [k, '1/4']));

  it('evaluates exactly at the uniform distribution (hand-checked)', async () => {
    // Hand-checked at p = 1/4 everywhere: the eight lower terms are -1/2, -1/2, -3/4, -1/2,
    // -1/2, -3/4, -3/4, -1/2 (max -1/2) and the eight upper terms 1/2, 3/4, 3/4, 1/2, 1/2,
    // 3/4, 3/4, 1/2 (min 1/2). The IV inequalities hold (each left side is 1/2 or 1).
    const res = await engine.evaluate(result, { probabilities: uniform }, true);
    expect(res.ok).toBe(true);
    const row = res.result?.rows[0];
    expect(row?.valid).toBe(true);
    expect(row?.violations).toEqual([]);
    // Upper bound is the minimum over the eight terms.
    expect(row?.upper).toBe('1/2');
    expect(row?.lower).toBe('-1/2');
  });

  it('accepts display-form keys, numbers and arrays of scenarios', async () => {
    const display = Object.fromEntries(
      Object.values(result.observables).map((o) => [o.display as string, 0.25]),
    );
    const res = await engine.evaluate(result, { probabilities: [display, uniform] }, false);
    expect(res.ok).toBe(true);
    expect(res.result?.rows).toHaveLength(2);
    expect(res.result?.rows[0]?.lower).toBeCloseTo(-0.5);
    expect(res.result?.rows[0]?.upper).toBeCloseTo(0.5);
  });

  it('flags violated IV inequalities', async () => {
    // p[X=1,Y=0|Z=1] = 1 and all others 0 violates the first IV inequality.
    const bad = {
      ...Object.fromEntries(Object.keys(result.observables).map((k) => [k, 0])),
      p_X_1_Y_0__Z_1: 1,
    };
    const res = await engine.evaluate(result, { probabilities: bad });
    expect(res.result?.rows[0]?.valid).toBe(false);
    expect(res.result?.rows[0]?.violations.length).toBeGreaterThan(0);
  });

  it('evaluates individual-level rows', async () => {
    const rows: number[][] = [];
    for (const z of [0, 1]) for (const x of [0, 1]) for (const y of [0, 1]) rows.push([z, x, y]);
    const res = await engine.evaluate(result, { rows: { variables: ['Z', 'X', 'Y'], rows } }, true);
    expect(res.ok).toBe(true);
    expect(res.result?.rows[0]?.upper).toBe('1/2');
  });

  it('evaluates observational and experimental probabilities by identifier or canonical display', async () => {
    const mixed = {
      ...result,
      schema_version: '1.1.0',
      observables: {
        p_Y_1__do_1: { event: { Y: 1 }, given: { do: 1 } },
        p_Y_1__do_X_1: { event: { Y: 1 }, given: {}, do: { X: 1 } },
        p_M_0_Y_1__Z_0__do_X_0_doX_1: {
          event: { Y: 1, M: 0 },
          given: { Z: 0 },
          do: { doX: 1, X: 0 },
        },
      },
      lower: {
        kind: 'max' as const,
        terms: [
          {
            constant: '0',
            coefficients: {
              p_Y_1__do_1: '1',
              p_Y_1__do_X_1: '-1',
              p_M_0_Y_1__Z_0__do_X_0_doX_1: '1',
            },
          },
        ],
      },
      upper: { kind: 'min' as const, terms: [{ constant: '1', coefficients: {} }] },
      observable_constraints: [],
    };
    const scenarios: Record<string, string>[] = [
      { p_Y_1__do_1: '1/2', p_Y_1__do_X_1: '1/4', p_M_0_Y_1__Z_0__do_X_0_doX_1: '1/8' },
      { 'p[Y=1|do=1]': '1/2', 'p[Y=1|do(X=1)]': '1/4', 'p[M=0,Y=1|Z=0,do(X=0,doX=1)]': '1/8' },
    ];
    const evaluated = await engine.evaluate(mixed, { probabilities: scenarios }, true);
    expect(evaluated.ok).toBe(true);
    expect(evaluated.result?.rows.map((row) => row.lower)).toEqual(['3/8', '3/8']);
    const exported = await engine.export({ bounds: mixed }, 'json');
    expect(JSON.parse(exported.result?.text ?? '{}')).toEqual(mixed);
  });

  it('rejects rows and counts when experimental arm membership is unavailable', async () => {
    const mixed = {
      ...result,
      schema_version: '1.1.0',
      observables: { p_Y_1__do_X_1: { event: { Y: 1 }, given: {}, do: { X: 1 } } },
    };
    for (const input of [
      { rows: { variables: ['X', 'Y'], rows: [[1, 1]] } },
      { counts: { variables: ['X', 'Y'], rows: [[1, 1, 3]] } },
    ]) {
      const res = await engine.evaluate(mixed, input);
      expect(res.ok).toBe(false);
      expect(res.diagnostics[0]?.message).toMatch(
        /interventional observable.*provide probabilities by arm/,
      );
    }
  });

  it('reports unknown observables', async () => {
    const res = await engine.evaluate(result, { probabilities: { nope: 1 } });
    expect(res.ok).toBe(false);
    expect(res.diagnostics[0]?.message).toMatch(/unknown observable/);
  });
});

describe('mock engine: export, parse, check, explain', () => {
  const result = balkePearl?.result;
  if (!result) throw new Error('missing result');

  it('preserves interventions in result terms and textual exports without display', async () => {
    const mixed = {
      ...result,
      schema_version: '1.1.0',
      observables: {
        p_Y_0__do_X_1: { event: { Y: 0 }, given: {}, do: { X: 1 } },
        p_Y_1__Z_0__do_X_1: { event: { Y: 1 }, given: { Z: 0 }, do: { X: 1 } },
      },
      lower: {
        kind: 'max' as const,
        terms: [{ constant: '0', coefficients: { p_Y_0__do_X_1: '1', p_Y_1__Z_0__do_X_1: '1' } }],
      },
    };
    expect(symbolText(mixed, 'p_Y_0__do_X_1', 'latex')).toBe('P(Y=0 \\mid \\mathrm{do}(X=1))');
    expect(symbolText(mixed, 'p_Y_1__Z_0__do_X_1', 'text')).toBe('p[Y=1|Z=0,do(X=1)]');
    for (const format of ['latex', 'markdown', 'text'] as const) {
      const exported = await engine.export({ bounds: mixed }, format);
      expect(exported.ok).toBe(true);
      const text = exported.result?.text ?? '';
      expect(text).toContain(
        format === 'text' ? 'p[Y=0|do(X=1)]' : 'P(Y=0 \\mid \\mathrm{do}(X=1))',
      );
      expect(text).toContain(
        format === 'text' ? 'p[Y=1|Z=0,do(X=1)]' : 'P(Y=1 \\mid Z=0,\\mathrm{do}(X=1))',
      );
    }
  });

  it('exports latex, markdown, text and json; rejects other formats', async () => {
    const tex = await engine.export({ bounds: result }, 'latex');
    expect(tex.result?.text).toContain('\\max');
    expect(tex.result?.text).toContain('P(X=0,Y=0 \\mid Z=0)');
    const md = await engine.export({ bounds: result }, 'markdown');
    expect(md.result?.mime).toBe('text/markdown');
    const txt = await engine.export({ bounds: result }, 'text');
    expect(txt.result?.text).toContain('lower = max(');
    const json = await engine.export({ bounds: result }, 'json');
    expect(JSON.parse(json.result?.text ?? '{}')).toEqual(result);
    const stan = await engine.export({ bounds: result }, 'stan');
    expect(stan.ok).toBe(false);
    expect(stan.diagnostics[0]?.code).toBe('X903');
  });

  it('parse gives spans for unbalanced brackets and unknown variables', async () => {
    const m = bp();
    const unbalanced = await engine.parse('p{Y(X = 1) = 1', 'query', m);
    expect(unbalanced.result?.diagnostics[0]).toMatchObject({
      code: 'Q100',
      span: { start: 1, end: 2 },
    });
    const unknown = await engine.parse('p{W(X = 1) = 1}', 'query', m);
    expect(unknown.result?.diagnostics[0]).toMatchObject({
      code: 'Q101',
      span: { start: 2, end: 3 },
    });
    const good = await engine.parse('ATE(X  ->  Y)', 'query', m);
    expect(good.result?.canonical).toBe('ATE(X -> Y)');
  });

  it('check reports structural errors with JSON pointers', async () => {
    const m = bp();
    m.variables[1] = { ...(m.variables[1] as Cobound['variables'][number]), labels: ['only one'] };
    const res = await engine.check(m);
    expect(res.result?.diagnostics[0]?.path).toBe('/variables/1/labels');
  });

  it('explain_data lists 16 response types for Balke-Pearl and cites theorems', async () => {
    const res = await engine.explainData(bp(), ['response_types', 'term_map']);
    expect(res.result?.response_types?.rows).toHaveLength(16);
    expect(res.result?.citations.some((c) => c.theorem.startsWith('CausalOptim.'))).toBe(true);
  });

  it('certificates are not available (shape provisional until C1)', async () => {
    const res = await engine.certificates({ bounds: result });
    expect(res.ok).toBe(false);
  });
});
