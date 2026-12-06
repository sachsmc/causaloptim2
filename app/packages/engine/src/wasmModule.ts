// Shared resolution of a wasm-bindgen module's per-function exports.
// Spec §12 names the WASM exports after the engine functions, but
// wasm-bindgen renames reserved words (`export`) and snake_case
// (`explain_data` may surface as `explainData`), so every candidate name
// is tried in order.

import type { EngineFn } from './types';

export type WasmFn = (request: string) => string | Promise<string>;
export type WasmModuleLike = Record<string, unknown> & {
  default?: unknown;
  initSync?: unknown;
};

const CANDIDATES: Record<EngineFn, string[]> = {
  compile: ['compile'],
  solve: ['solve'],
  evaluate: ['evaluate'],
  evaluate_with_parameters: ['evaluate_with_parameters', 'evaluateWithParameters'],
  evaluate_parameter_grid: ['evaluate_parameter_grid', 'evaluateParameterGrid'],
  export: ['export', '_export', 'export_', 'exportFn', 'doExport'],
  explain_data: ['explain_data', 'explainData', 'explain'],
  certificates: ['certificates'],
  covariates: ['covariates'],
  check: ['check'],
  parse: ['parse'],
  version: ['version'],
};

export function resolveWasmFn(mod: WasmModuleLike, fn: EngineFn): WasmFn {
  for (const name of CANDIDATES[fn]) {
    const candidate = mod[name];
    if (typeof candidate === 'function') return candidate as WasmFn;
  }
  throw new Error(`co_wasm module does not export "${fn}" (tried ${CANDIDATES[fn].join(', ')})`);
}

/** Call the wasm-bindgen `init`/`initSync` entry point, if the module has one. */
export async function initWasmModule(mod: WasmModuleLike): Promise<void> {
  if (typeof mod.default === 'function') {
    await (mod.default as (input?: unknown) => Promise<unknown>).call(mod);
  } else if (typeof mod.initSync === 'function') {
    (mod.initSync as (input?: unknown) => unknown).call(mod);
  }
}
