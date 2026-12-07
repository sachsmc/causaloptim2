import { describe, expect, it, vi } from 'vitest';
import { createJsonEngine } from './jsonEngine';
import type { AnyBoundResult, Cobound } from './generated';
import type { EngineFn, JsonTransport } from './types';

const model = {
  schema_version: '1.0.0',
  variables: [{ name: 'X', levels: 2 }],
  edges: [],
} as Cobound;

function recordingTransport(respond: (fn: EngineFn, request: string) => string) {
  const calls: { fn: EngineFn; request: string }[] = [];
  const transport: JsonTransport = async (fn, request) => {
    calls.push({ fn, request });
    return respond(fn, request);
  };
  return { transport, calls };
}

const okResponse = (result: unknown) =>
  JSON.stringify({ api_version: '1', ok: true, result, diagnostics: [] });

describe('createJsonEngine', () => {
  it('exposes typed any-bound operations without changing the affine seam', async () => {
    const { transport, calls } = recordingTransport(() => okResponse({ rows: [] }));
    const engine = createJsonEngine('wasm', transport);
    const bounds = {} as AnyBoundResult;
    if (engine.kind === 'mock') {
      // An averaged expression cannot be passed through the legacy affine API.
      // @ts-expect-error AnyBoundResult can contain average nodes
      await engine.evaluate(bounds, { probabilities: {} });
    }
    const result = await engine.evaluateAny(bounds, { probabilities: { p: '1/3' } }, true);
    for (const row of result.result?.rows ?? []) {
      if ('lower_detail' in row && 'strata' in row.lower_detail) {
        expect(Array.isArray(row.lower_detail.strata)).toBe(true);
      }
    }
    await engine.exportAny(bounds, 'json');
    expect(calls.map((c) => c.fn)).toEqual(['evaluate', 'export']);
    expect(JSON.parse(calls[0]!.request)).toEqual({
      api_version: '1',
      bounds,
      probabilities: { p: '1/3' },
      exact: true,
    });
    expect(JSON.parse(calls[1]!.request)).toEqual({
      api_version: '1',
      bounds,
      format: 'json',
      options: {},
    });
    await engine.evaluateAny(bounds, { counts: { variables: ['W'], rows: [[0, '1/3']] } }, true);
    expect(JSON.parse(calls[2]!.request).counts.rows).toEqual([[0, '1/3']]);
  });
  it('sends spec §12 request shapes for every function', async () => {
    const { transport, calls } = recordingTransport(() => okResponse({}));
    const engine = createJsonEngine('wasm', transport);
    expect(engine.kind).toBe('wasm');

    await engine.compile(model, { hyperarc: true });
    await engine.solve(model, { backend: 'cddlib', timeout_ms: 5 });
    await engine.evaluate({} as never, { probabilities: { p: '1/2' } }, true);
    await engine.evaluateWithParameters({} as never, { p: '1/2' }, { delta: 0.5 }, true);
    await engine.evaluateParameterGrid({} as never, { p: '1/2' }, [{ delta: '1/2' }, {}]);
    await engine.export({ model }, 'latex', { prob: 'P' });
    await engine.explainData(model, ['lp'], { max_rows: 3 });
    await engine.certificates({ model }, { side: 'lower' });
    await engine.check(model);
    await engine.parse('ATE(X -> Y)', 'query', model);
    await engine.version();

    const byFn = new Map(calls.map((c) => [c.fn, JSON.parse(c.request)]));
    expect(byFn.get('compile')).toEqual({ api_version: '1', model, options: { hyperarc: true } });
    expect(byFn.get('solve')).toEqual({
      api_version: '1',
      model,
      options: { backend: 'cddlib', timeout_ms: 5 },
    });
    expect(byFn.get('evaluate')).toEqual({
      api_version: '1',
      bounds: {},
      probabilities: { p: '1/2' },
      exact: true,
    });
    expect(byFn.get('evaluate_with_parameters')).toEqual({
      api_version: '1',
      bounds: {},
      probabilities: { p: '1/2' },
      parameters: { delta: 0.5 },
      exact: true,
    });
    expect(byFn.get('evaluate_parameter_grid')).toEqual({
      api_version: '1',
      bounds: {},
      probabilities: { p: '1/2' },
      points: [{ delta: '1/2' }, {}],
      exact: false,
    });
    expect(byFn.get('export')).toEqual({
      api_version: '1',
      model,
      format: 'latex',
      options: { prob: 'P' },
    });
    expect(byFn.get('explain_data')).toEqual({
      api_version: '1',
      model,
      steps: ['lp'],
      limits: { max_rows: 3 },
    });
    expect(byFn.get('certificates')).toEqual({ api_version: '1', model, side: 'lower' });
    expect(byFn.get('check')).toEqual({ api_version: '1', model });
    expect(byFn.get('parse')).toEqual({
      api_version: '1',
      text: 'ATE(X -> Y)',
      start: 'query',
      model,
    });
    expect(byFn.get('version')).toEqual({ api_version: '1' });
  });

  it('defaults options to {} and exact to false', async () => {
    const { transport, calls } = recordingTransport(() => okResponse({}));
    const engine = createJsonEngine('tauri', transport);
    await engine.compile(model);
    await engine.evaluate({} as never, { rows: { variables: ['X'], rows: [[0]] } });
    expect(JSON.parse(calls[0]?.request ?? '{}').options).toEqual({});
    expect(JSON.parse(calls[1]?.request ?? '{}').exact).toBe(false);
  });

  it('omits model from parse when not given', async () => {
    const { transport, calls } = recordingTransport(() => okResponse({}));
    await createJsonEngine('wasm', transport).parse('p{X=1}', 'constraint');
    expect(JSON.parse(calls[0]?.request ?? '{}')).toEqual({
      api_version: '1',
      text: 'p{X=1}',
      start: 'constraint',
    });
  });

  it('converts transport throws to T000 and aborts to "cancelled"', async () => {
    const failing = createJsonEngine('wasm', async () => {
      throw new Error('worker gone');
    });
    const res = await failing.solve(model);
    expect(res.ok).toBe(false);
    expect(res.diagnostics[0]).toMatchObject({ code: 'T000' });
    expect(res.diagnostics[0]?.message).toMatch(/solve failed: worker gone/);

    const controller = new AbortController();
    const aborting = createJsonEngine('wasm', async (_fn, _req, opts) => {
      controller.abort();
      throw opts?.signal?.reason ?? new Error('x');
    });
    const aborted = await aborting.solve(model, undefined, { signal: controller.signal });
    expect(aborted.diagnostics[0]?.message).toMatch(/cancelled/);
  });

  it('converts invalid JSON and wrong api_version from the transport to T000', async () => {
    const bad = createJsonEngine('wasm', async () => 'oops');
    expect((await bad.version()).diagnostics[0]?.code).toBe('T000');
    const future = createJsonEngine('wasm', async () =>
      JSON.stringify({ api_version: '99', ok: true, diagnostics: [] }),
    );
    expect((await future.version()).diagnostics[0]?.message).toMatch(/not supported/);
  });

  it('forwards onProgress to the transport', async () => {
    const seen: unknown[] = [];
    const transport: JsonTransport = async (_fn, _req, opts) => {
      opts?.onProgress?.({ type: 'progress', phase: 'enumerate', fraction: 0.5 });
      return okResponse({});
    };
    const engine = createJsonEngine('wasm', transport);
    await engine.solve(model, {}, { onProgress: (p) => seen.push(p) });
    expect(seen).toEqual([{ type: 'progress', phase: 'enumerate', fraction: 0.5 }]);
    expect(vi.isMockFunction(engine.solve)).toBe(false);
  });
});
