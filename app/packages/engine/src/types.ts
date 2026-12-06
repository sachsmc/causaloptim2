// Engine contract of spec/api.md §12 as TypeScript types.
// Payload types (Cobound, BoundResult, results, ...) come from ./generated
// (Rust ts-rs output, see that file). This file adds the transport-side
// envelope, progress and the `Engine` / `JsonTransport` interfaces, which
// are identical in shape to app/src/engine/types.ts so the A1 UI can use
// either implementation without changes.

export type {
  AnyBoundResult,
  BoundExpr,
  AverageKind,
  AverageBound,
  AverageStratum,
  CovariateResult,
  AnyEvaluateResult,
  AnyEvaluateRow,
  AverageEvaluateRow,
  ValueDetail,
  AffineValueDetail,
  AverageValueDetail,
  StratumValueDetail,
  BoundResult,
  CheckResult,
  Cobound,
  CompileOptions,
  CompileResult,
  Diagnostic,
  Edge,
  EvaluateInput,
  EvaluateResult,
  EvaluateRow,
  ParameterEvaluateRow,
  ParameterErrorCode,
  ParameterPointError,
  ParameterGridPoint,
  ParameterGridResult,
  EvaluateWithParametersRequest,
  EvaluateParameterGridRequest,
  ParameterRange,
  JointConstraint,
  ExplainData,
  ExplainStep,
  ExportFormat,
  ExportResult,
  LatentSet,
  Layout,
  LinearForm,
  Metadata,
  MonotoneEdge,
  ObservableConstraint,
  ObservableInfo,
  Observation,
  Parameter,
  ParseResult,
  Probabilities,
  SharpnessReason,
  SolveOptions,
  Term,
  AffineExtremum,
  Variable,
  VersionResult,
  Severity,
} from './generated';

import type {
  AnyBoundResult,
  AnyEvaluateResult,
  CovariateResult,
  BoundResult,
  CheckResult,
  Cobound,
  CompileOptions,
  CompileResult,
  Diagnostic,
  EvaluateInput,
  EvaluateResult,
  ParameterEvaluateRow,
  ParameterGridResult,
  ExplainData,
  ExplainStep,
  ExportFormat,
  ExportResult,
  ParseResult,
  Probabilities,
  SolveOptions,
  VersionResult,
} from './generated';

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

/** The interface the UI uses. Structurally identical to app/src/engine/types.ts `Engine`. */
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
  evaluateWithParameters(
    bounds: BoundResult,
    probabilities: Probabilities,
    parameters: Probabilities,
    exact?: boolean,
    opts?: CallOptions,
  ): Promise<EngineResponse<ParameterEvaluateRow>>;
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
  covariates(
    request: {
      model: Cobound;
      covariate: string;
      base?: Cobound;
      levels?: number;
      data?: unknown;
      samples?: number;
      seed?: number;
      exact?: boolean;
    },
    opts?: CallOptions,
  ): Promise<EngineResponse<unknown>>;
}

/** Extra operations exposed by createJsonEngine without changing the A1 seam. */
export interface ExtendedEngine extends Engine {
  covariates(...args: Parameters<Engine['covariates']>): Promise<EngineResponse<CovariateResult>>;
  /** Handles affine or averaged bounds; narrow rows via `'lower_detail' in row`. */
  evaluateAny(
    bounds: AnyBoundResult,
    input: EvaluateInput,
    exact?: boolean,
    opts?: CallOptions,
  ): Promise<EngineResponse<AnyEvaluateResult>>;
  exportAny(
    bounds: AnyBoundResult,
    format: ExportFormat,
    options?: Record<string, unknown>,
    opts?: CallOptions,
  ): Promise<EngineResponse<ExportResult>>;
}

/**
 * The raw transport: one JSON request string in, one JSON response string out
 * (`co_wasm::api::*`, the WASM exports, or the Tauri `engine_*` commands).
 * Progress messages go to `opts.onProgress`; aborting `opts.signal` cancels the job.
 */
export type JsonTransport = (fn: EngineFn, request: string, opts?: CallOptions) => Promise<string>;

export function isAbortError(e: unknown): boolean {
  return (
    (typeof DOMException !== 'undefined' && e instanceof DOMException && e.name === 'AbortError') ||
    (e instanceof Error && e.name === 'AbortError')
  );
}

export function abortError(): DOMException {
  return new DOMException('The operation was aborted', 'AbortError');
}
