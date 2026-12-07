// Worker entry point: runs the WASM engine off the UI thread.
//
// Protocol (see workerTransport.ts):
//   in:  { id, fn, request }            (request is a JSON string)
//   out: { id, type: 'result', response }   (response is a JSON string)
//        { id, type: 'progress', phase, fraction }
//        { id, type: 'error', message }
//
// The wasm module is `../pkg/co_wasm.js` relative to this file (generated
// by wasm-bindgen from crates/co-wasm into app/packages/engine/pkg). It is
// initialized lazily on the first message and reused afterwards. A solve
// emits its initial construct progress immediately before entering WASM.
// Synchronous WASM blocks the worker, so intermediate progress requires
// a future async/progress API. Cancellation terminates the worker.

import { initWasmModule, resolveWasmFn, type WasmModuleLike } from './wasmModule';
import type { WorkerRequestMessage, WorkerResponseMessage } from './workerTransport';

type Scope = {
  onmessage: ((event: { data: WorkerRequestMessage }) => void) | null;
  postMessage: (message: WorkerResponseMessage) => void;
};

const scope = globalThis as unknown as Scope;

let initPromise: Promise<WasmModuleLike> | null = null;
let wasmModule: WasmModuleLike | null = null;

function loadModule(): Promise<WasmModuleLike> {
  initPromise ??= (async () => {
    const imported = (await import('../pkg/co_wasm.js')) as unknown as WasmModuleLike & {
      default?: unknown;
    };
    // wasm-bindgen `--target web` exports the module namespace as default
    // plus named functions; some bundlers hand us the namespace directly.
    const mod = (
      imported.default && typeof imported.default === 'object'
        ? (imported.default as WasmModuleLike)
        : imported
    ) as WasmModuleLike;
    await initWasmModule(mod);
    wasmModule = mod;
    return mod;
  })();
  return initPromise;
}

scope.onmessage = (event) => {
  const { id, fn, request } = event.data;
  void (async () => {
    try {
      const mod = wasmModule ?? (await loadModule());
      const impl = resolveWasmFn(mod, fn);
      if (fn === 'solve') {
        scope.postMessage({ id, type: 'progress', phase: 'construct', fraction: 0 });
      }
      const response = await impl(request);
      if (typeof response !== 'string') {
        throw new Error(`co_wasm "${fn}" returned a non-string response`);
      }
      scope.postMessage({ id, type: 'result', response });
    } catch (e) {
      scope.postMessage({
        id,
        type: 'error',
        message: e instanceof Error ? e.message : String(e),
      });
    }
  })();
};
