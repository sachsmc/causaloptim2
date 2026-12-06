/* tslint:disable */
/* eslint-disable */

/**
 * Export a result in a requested format.
 * NOTE: `export` is a JavaScript reserved word, so wasm-bindgen exposes this
 * function as `_export` in the generated JS/TS package (verified with
 * wasm-bindgen 0.2.130: `#[wasm_bindgen(js_name = "export")]` still emits
 * `_export`, because `export function export(...)` is a syntax error in a JS
 * module). The Rust-side name matches `co_engine::api::export` exactly.
 */
export function _export(input: string): string;

/**
 * Certificates (dual/Farkas) for a result.
 */
export function certificates(input: string): string;

/**
 * Check a model's graph and structural conditions.
 */
export function check(input: string): string;

/**
 * Compile a model from the JSON request without enumerating vertices.
 */
export function compile(input: string): string;

/**
 * Covariate bounds and audits.
 */
export function covariates(input: string): string;

/**
 * Evaluate the bounds at a concrete parameter point.
 */
export function evaluate(input: string): string;

/**
 * Evaluate a grid of parameter points.
 */
export function evaluate_parameter_grid(input: string): string;

/**
 * Evaluate a single parameter point.
 */
export function evaluate_with_parameters(input: string): string;

/**
 * Human-readable explanation data for a result.
 */
export function explain_data(input: string): string;

/**
 * Parse a query or constraint from the JSON request.
 */
export function parse(input: string): string;

/**
 * Solve a model for exact bounds; certificates are optional.
 */
export function solve(input: string): string;

/**
 * Return the version response envelope for a versioned request.
 */
export function version(input: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly malloc: (a: number) => number;
    readonly calloc: (a: number, b: number) => number;
    readonly free: (a: number) => void;
    readonly realloc: (a: number, b: number) => number;
    readonly __imported_wasi_snapshot_preview1_fd_write: (a: number, b: number, c: number, d: number) => number;
    readonly __imported_wasi_snapshot_preview1_fd_read: (a: number, b: number, c: number, d: number) => number;
    readonly __imported_wasi_snapshot_preview1_fd_close: (a: number) => number;
    readonly __imported_wasi_snapshot_preview1_fd_seek: (a: number, b: bigint, c: number, d: number) => number;
    readonly __imported_wasi_snapshot_preview1_fd_fdstat_get: (a: number, b: number) => number;
    readonly __imported_wasi_snapshot_preview1_fd_prestat_get: (a: number, b: number) => number;
    readonly __imported_wasi_snapshot_preview1_fd_prestat_dir_name: (a: number, b: number, c: number) => number;
    readonly __imported_wasi_snapshot_preview1_clock_time_get: (a: number, b: bigint, c: number) => number;
    readonly __imported_wasi_snapshot_preview1_proc_exit: (a: number) => void;
    readonly _export: (a: number, b: number) => [number, number];
    readonly certificates: (a: number, b: number) => [number, number];
    readonly check: (a: number, b: number) => [number, number];
    readonly compile: (a: number, b: number) => [number, number];
    readonly covariates: (a: number, b: number) => [number, number];
    readonly evaluate: (a: number, b: number) => [number, number];
    readonly evaluate_parameter_grid: (a: number, b: number) => [number, number];
    readonly evaluate_with_parameters: (a: number, b: number) => [number, number];
    readonly explain_data: (a: number, b: number) => [number, number];
    readonly parse: (a: number, b: number) => [number, number];
    readonly solve: (a: number, b: number) => [number, number];
    readonly version: (a: number, b: number) => [number, number];
    readonly __externref_table_alloc_command_export: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc_command_export: (a: number, b: number) => number;
    readonly __wbindgen_realloc_command_export: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free_command_export: (a: number, b: number, c: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
