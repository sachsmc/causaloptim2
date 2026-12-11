import type { Cobound } from './generated';
import { buildRequest, errorMessage, parseEngineResponse, transportFailure } from './envelope';
import {
  isAbortError,
  type CallOptions,
  type Engine,
  type ExtendedEngine,
  type EngineFn,
  type EngineResponse,
  type JsonTransport,
} from './types';

/**
 * Wraps a raw JSON transport (WASM in a worker, Tauri commands, or the A1
 * mock) in the typed `Engine` interface. The envelope of spec/api.md §12 is
 * added to requests and checked on responses. Request field shapes are
 * exactly those of app/src/engine/jsonEngine.ts, so the A1 UI sees no
 * difference between the mock and the real engine.
 */
export function createJsonEngine(kind: Engine['kind'], transport: JsonTransport): ExtendedEngine {
  async function call<T>(
    fn: EngineFn,
    fields: Record<string, unknown>,
    opts?: CallOptions,
  ): Promise<EngineResponse<T>> {
    const request = buildRequest(fn, fields);
    let raw: string;
    try {
      raw = await transport(fn, request, opts);
    } catch (e) {
      if (opts?.signal?.aborted || isAbortError(e)) {
        return transportFailure(`${fn} cancelled`);
      }
      return transportFailure(`${fn} failed: ${errorMessage(e)}`);
    }
    return parseEngineResponse<T>(fn, raw);
  }

  return {
    kind,
    version: (opts) => call('version', {}, opts),
    check: (model, opts) => call('check', { model }, opts),
    parse: (text, start, model: Cobound | undefined, opts) =>
      call('parse', { text, start, ...(model ? { model } : {}) }, opts),
    compile: (model, options, opts) => call('compile', { model, options: options ?? {} }, opts),
    solve: (model, options, opts) => call('solve', { model, options: options ?? {} }, opts),
    evaluate: (bounds, input, exact = false, opts) =>
      call('evaluate', { bounds, ...input, exact }, opts),
    evaluateAny: (bounds, input, exact = false, opts) =>
      call('evaluate', { bounds, ...input, exact }, opts),
    exportAny: (bounds, format, options, opts) =>
      call('export', { bounds, format, options: options ?? {} }, opts),
    evaluateWithParameters: (bounds, probabilities, parameters, exact = false, opts) =>
      call('evaluate_with_parameters', { bounds, probabilities, parameters, exact }, opts),
    evaluateParameterGrid: (bounds, probabilities, points, exact = false, opts) =>
      call('evaluate_parameter_grid', { bounds, probabilities, points, exact }, opts),
    export: (source, format, options, opts) =>
      call('export', { ...source, format, options: options ?? {} }, opts),
    explainData: (model, steps, limits, opts) =>
      call('explain_data', { model, steps, limits: limits ?? {} }, opts),
    certificates: (source, extra, opts) => call('certificates', { ...source, ...extra }, opts),
    covariates: (request, opts) => call('covariates', request, opts),
  };
}
