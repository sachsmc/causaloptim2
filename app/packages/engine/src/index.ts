// @causaloptim2/engine — the real engine behind the A1 `Engine` seam
// (app/src/engine/index.ts, spec/api.md §12).
//
//   createJsonEngine('wasm',  createWorkerTransport())  — WASM in a worker
//   createJsonEngine('wasm',  createWasmTransport())    — WASM, same thread
//   createJsonEngine('tauri', createTauriTransport())   — Tauri commands
//
// In the app: `setEngine(createJsonEngine('wasm', createWorkerTransport({ workerUrl })))`
// (see README.md). The mock (app/src/engine/mock) stays the default until
// the WASM build (pkg/co_wasm.js) is available.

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
  ExtendedEngine,
  AffineExtremum,
  BoundResult,
  CheckResult,
  Cobound,
  CompileOptions,
  CompileResult,
  Diagnostic,
  Edge,
  Engine,
  EngineFn,
  EngineResponse,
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
  JsonTransport,
  CallOptions,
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
  Phase,
  Probabilities,
  ProgressMessage,
  Severity,
  SharpnessReason,
  SolveOptions,
  Term,
  Variable,
  VersionResult,
} from './types';
export { API_VERSION, isAbortError } from './types';

export { buildRequest, parseEngineResponse, transportFailure } from './envelope';
export { createJsonEngine } from './jsonEngine';

export {
  WorkerTransport,
  WorkerTransportError,
  createWorkerTransport,
  type WorkerFactory,
  type WorkerLike,
  type WorkerRequestMessage,
  type WorkerResponseMessage,
  type WorkerTransportOptions,
} from './workerTransport';

export {
  WasmTransport,
  createWasmTransport,
  type WasmModuleLoader,
  type WasmTransportOptions,
} from './wasmTransport';

export {
  TauriTransport,
  createTauriTransport,
  injectJobId,
  tauriCommandFor,
  type TauriInvoke,
  type TauriTransportOptions,
} from './tauriTransport';

export { initWasmModule, resolveWasmFn, type WasmFn, type WasmModuleLike } from './wasmModule';
