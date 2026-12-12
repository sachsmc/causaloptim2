// The engine contract of spec/api.md §12 as TypeScript types.
//
// The UI talks to the engine only through `Engine`. Two implementations exist:
//   * the mock in ./mock (A1, canned responses built from spec/examples/), and
//   * `@causaloptim2/engine` (B2: WASM in a Web Worker, or Tauri commands), which supplies a
//     `JsonTransport` and is wrapped by `createJsonEngine` without any UI change.

import type { BoundResult, Cobound } from '../model/types';
import type { CovariateAnalysis, CovariateRequest } from '../covariates/types';

export const API_VERSION = '1' as const;

export type EngineFn =
  | 'compile'
  | 'solve'
  | 'evaluate'
  | 'evaluate_with_parameters'
  | 'evaluate_parameter_grid'
  | 'export'
  | 'explain_data'
  | 'certificates'
  | 'covariates'
  | 'check'
  | 'parse'
  | 'version';

export type Severity = 'error' | 'warning' | 'info';

export interface Diagnostic {
  code: string;
  severity: Severity;
  message: string;
  /** UTF-16 code-unit offsets into the string at `path` (CodeMirror positions). */
  span: { start: number; end: number } | null;
  /** JSON pointer into the project, e.g. `/query` or `/constraints/0`. */
  path: string | null;
  fix: string | null;
  /** Lean theorem name for condition explanations. */
  theorem: string | null;
  /** Variables to highlight in the graph editor (co-model diagnostics; may be absent). */
  nodes?: string[];
  /** Offending directed edges, for highlighting (co-model `check` diagnostics; may be absent). */
  edges?: { from: string; to: string }[];
  /** Indices of offending latent sets (co-model `check` diagnostics; may be absent). */
  latent_sets?: number[];
}

export interface EngineResponse<T> {
  api_version: typeof API_VERSION;
  ok: boolean;
  result?: T;
  diagnostics: Diagnostic[];
}

export type Phase = 'construct' | 'enumerate' | 'prune' | 'certify';

export interface ProgressMessage {
  type: 'progress';
  phase: Phase;
  fraction: number;
}

/** Options common to every call. */
export interface CallOptions {
  onProgress?: (p: ProgressMessage) => void;
  /** Aborting cancels the job (terminates the worker, or calls `engine_cancel(job_id)`). */
  signal?: AbortSignal;
}

// ---- requests ------------------------------------------------------------------------

export interface CompileOptions {
  hyperarc?: boolean;
  merge_columns?: boolean;
}

export interface SolveOptions {
  backend?: 'auto' | 'cddlib' | 'lrslib' | 'native';
  prune?: boolean;
  prune_budget?: number;
  hyperarc?: boolean;
  certificates?: boolean;
  timeout_ms?: number;
}

export type ExplainStep =
  'response_types' | 'p_matrix' | 'alpha' | 'lp' | 'dual_vertices' | 'term_map';

export type ExportFormat =
  | 'latex'
  | 'mathml'
  | 'markdown'
  | 'text'
  | 'json'
  | 'r'
  | 'python'
  | 'js'
  | 'stan'
  | 'julia'
  | 'cdd_ine'
  | 'lrs'
  | 'mps'
  | 'lp';

export type Probabilities = Record<string, string | number>;

export type EvaluateInput =
  | { probabilities: Probabilities | Probabilities[] }
  | { counts: { variables: string[]; rows: number[][] } }
  | { rows: { variables: string[]; rows: number[][] } };

// ---- results -------------------------------------------------------------------------

export interface CompileResult {
  model_hash: string;
  query_expanded: string | null;
  constraints_canonical: string[];
  sides: { left: string[]; right: string[] };
  alternatives: { left: string[]; right: string[]; n_response_types?: number }[];
  model_used: NonNullable<BoundResult['model_used']>;
  sizes: { n_response_types: number; n_observables: number };
  only_r: { term: string; holds: boolean }[];
  sharpness_preview: { label: string; reasons?: BoundResult['sharpness']['reasons'] } | null;
}

export interface EvaluateRow {
  lower: number | string;
  upper: number | string;
  lower_term: number;
  upper_term: number;
  lower_active?: number[];
  upper_active?: number[];
  valid: boolean;
  violations: number[];
  /**
   * Standard-probability failures, distinct from testable implications
   * (`co_bounds::eval::probability_violations`, in the engine JSON row):
   * cells outside [0,1], strata summing to more than one, normalised groups
   * not summing to one. Non-empty means the entered distribution is not a
   * probability distribution and the bounds are not meaningful.
   */
  probability_violations?: string[];
}

export interface EvaluateResult {
  rows: EvaluateRow[];
}

/** One evaluation of a schema 1.2 parameterized result at a fixed parameter point. */
export interface ParameterEvaluateRow extends EvaluateRow {
  lower_active: number[];
  upper_active: number[];
}

export interface ParameterPointError {
  code: 'infeasible' | 'invalid';
  message: string;
}

export interface ParameterGridPoint {
  index: number;
  result: ParameterEvaluateRow | null;
  error: ParameterPointError | null;
}

export interface ParameterGridResult {
  points: ParameterGridPoint[];
}

export interface ExportResult {
  text: string;
  mime: string;
  filename: string;
}

export interface ExplainData {
  response_types?: { columns: string[]; rows: (string | number)[][]; labels: (string | null)[] };
  p_matrix?: {
    row_names: string[];
    col_names: string[];
    entries: [number, number, string][];
  };
  alpha?: Record<string, unknown>;
  lp?: Record<string, unknown>;
  dual_vertices?: Record<string, unknown>;
  term_map?: {
    vertex: number;
    bound: 'lower' | 'upper';
    term: number | null;
    /** Bound-term expression the vertex yields (same solve); absent when pruned. */
    constant?: string;
    coefficients?: Record<string, string>;
    parameter_coefficients?: Record<string, string>;
  }[];
  citations: { step: string; proposition: string; theorem: string }[];
}

export interface CheckResult {
  diagnostics: Diagnostic[];
}

export interface ParseResult {
  canonical: string | null;
  ast: unknown;
  diagnostics: Diagnostic[];
}

export interface VersionResult {
  engine_version: string;
  schema_versions: { cobound: string; bound_result: string };
  backends: string[];
  api_version: typeof API_VERSION;
}

// ---- the interface the UI uses -------------------------------------------------------

export interface Engine {
  /** `mock` (A1), `wasm` or `tauri` (B2). Shown in the status bar. */
  readonly kind: 'mock' | 'wasm' | 'tauri';
  version(opts?: CallOptions): Promise<EngineResponse<VersionResult>>;
  check(model: Cobound, opts?: CallOptions): Promise<EngineResponse<CheckResult>>;
  parse(
    text: string,
    start: 'query' | 'constraint',
    model?: Cobound,
    opts?: CallOptions,
  ): Promise<EngineResponse<ParseResult>>;
  compile(
    model: Cobound,
    options?: CompileOptions,
    opts?: CallOptions,
  ): Promise<EngineResponse<CompileResult>>;
  solve(
    model: Cobound,
    options?: SolveOptions,
    opts?: CallOptions,
  ): Promise<EngineResponse<BoundResult>>;
  evaluate(
    bounds: BoundResult,
    input: EvaluateInput,
    exact?: boolean,
    opts?: CallOptions,
  ): Promise<EngineResponse<EvaluateResult>>;
  /** Schema 1.2: one parameter point. Infeasible points fail the call (never bounds). */
  evaluateWithParameters(
    bounds: BoundResult,
    probabilities: Probabilities,
    parameters: Probabilities,
    exact?: boolean,
    opts?: CallOptions,
  ): Promise<EngineResponse<ParameterEvaluateRow>>;
  /** Schema 1.2: an ordered grid; per-point errors, input order, never interpolated. */
  evaluateParameterGrid(
    bounds: BoundResult,
    probabilities: Probabilities,
    points: Probabilities[],
    exact?: boolean,
    opts?: CallOptions,
  ): Promise<EngineResponse<ParameterGridResult>>;
  export(
    source: { bounds: BoundResult } | { model: Cobound },
    format: ExportFormat,
    options?: Record<string, unknown>,
    opts?: CallOptions,
  ): Promise<EngineResponse<ExportResult>>;
  explainData(
    model: Cobound,
    steps: ExplainStep[],
    limits?: { max_rows?: number; max_cols?: number },
    opts?: CallOptions,
  ): Promise<EngineResponse<ExplainData>>;
  certificates(
    source: { model: Cobound } | { bounds: BoundResult },
    extra?: { at?: Probabilities; side?: 'lower' | 'upper' },
    opts?: CallOptions,
  ): Promise<EngineResponse<unknown>>;
  /** Covariate workflow (V3, proposal §6; spec/api.md §12 `covariates`). */
  covariates(
    request: CovariateRequest,
    opts?: CallOptions,
  ): Promise<EngineResponse<CovariateAnalysis>>;
}

/**
 * The raw transport of B2: one JSON request string in, one JSON response string out
 * (`co_wasm::api::*`, the WASM exports, or the Tauri `engine_*` commands). Progress messages
 * go to `opts.onProgress`; aborting `opts.signal` cancels the job.
 */
export type JsonTransport = (fn: EngineFn, request: string, opts?: CallOptions) => Promise<string>;
