import type { Cobound } from '../model/types';
import {
  API_VERSION,
  type CallOptions,
  type Engine,
  type EngineFn,
  type EngineResponse,
  type JsonTransport,
} from './types';

/** A response for failures of the transport itself (worker crash, malformed JSON, ...). */
function transportFailure<T>(message: string): EngineResponse<T> {
  return {
    api_version: API_VERSION,
    ok: false,
    diagnostics: [
      {
        code: 'T000',
        severity: 'error',
        message,
        span: null,
        path: null,
        fix: null,
        theorem: null,
      },
    ],
  };
}

/**
 * Wraps a raw JSON transport (B2's WASM/Tauri bridge, or the mock) in the typed `Engine`
 * interface. The envelope of spec/api.md §12 is added to requests and checked on responses.
 */
export function createJsonEngine(kind: Engine['kind'], transport: JsonTransport): Engine {
  async function call<T>(
    fn: EngineFn,
    fields: Record<string, unknown>,
    opts?: CallOptions,
  ): Promise<EngineResponse<T>> {
    const request = JSON.stringify({ api_version: API_VERSION, ...fields });
    let raw: string;
    try {
      raw = await transport(fn, request, opts);
    } catch (e) {
      if (opts?.signal?.aborted) {
        return transportFailure(`${fn} cancelled`);
      }
      return transportFailure(`${fn} failed: ${e instanceof Error ? e.message : String(e)}`);
    }
    let response: EngineResponse<T>;
    try {
      response = JSON.parse(raw) as EngineResponse<T>;
    } catch {
      return transportFailure(`${fn}: the engine returned invalid JSON`);
    }
    if (response.api_version !== API_VERSION) {
      return transportFailure(
        `${fn}: engine api_version ${String(response.api_version)} is not supported (expected ${API_VERSION})`,
      );
    }
    return { ...response, diagnostics: response.diagnostics ?? [] };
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
    evaluateWithParameters: (bounds, probabilities, parameters, exact = false, opts) =>
      call('evaluate_with_parameters', { bounds, probabilities, parameters, exact }, opts),
    evaluateParameterGrid: (bounds, probabilities, points, exact = false, opts) =>
      call('evaluate_parameter_grid', { bounds, probabilities, points, exact }, opts),
    export: (source, format, options, opts) =>
      call('export', { ...source, format, options: options ?? {} }, opts),
    explainData: (model, steps, limits, opts) =>
      call('explain_data', { model, steps, limits: limits ?? {} }, opts),
    certificates: (source, extra, opts) => call('certificates', { ...source, ...extra }, opts),
    covariates: (request, opts) => call('covariates', { ...request }, opts),
  };
}
