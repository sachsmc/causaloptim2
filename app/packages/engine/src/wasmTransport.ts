// Direct (same-thread) WASM transport: loads `pkg/co_wasm.js` and calls
// its per-function exports without a worker.
//
// This is for tests, Node/SSR hosts, and as a fallback where Web Workers
// are unavailable. Caveat: a synchronous WASM `solve` blocks the calling
// thread and cannot be cancelled mid-flight — aborting only works before
// the call starts (or while an async WASM export is in flight). For
// cancellable long-running calls in the browser, use the worker transport
// (workerTransport.ts), which terminates the worker on abort.

import { abortError, type CallOptions, type EngineFn, type JsonTransport } from './types';
import { initWasmModule, resolveWasmFn, type WasmModuleLike } from './wasmModule';

export type WasmModuleLoader = () => Promise<WasmModuleLike>;

export interface WasmTransportOptions {
  /** Injectable for tests; defaults to importing `../pkg/co_wasm.js`. */
  loadModule?: WasmModuleLoader;
  /** A pre-loaded module (e.g. in tests, or a host that inited wasm itself). */
  module?: WasmModuleLike;
}

export class WasmTransport {
  readonly #loadModule: WasmModuleLoader;
  #modulePromise: Promise<WasmModuleLike> | null = null;

  constructor(options: WasmTransportOptions = {}) {
    this.#loadModule =
      options.loadModule ??
      (async () => {
        const imported = (await import('../pkg/co_wasm.js')) as unknown as WasmModuleLike;
        const mod =
          imported.default && typeof imported.default === 'object'
            ? (imported.default as WasmModuleLike)
            : imported;
        await initWasmModule(mod);
        return mod;
      });
    if (options.module) this.#modulePromise = Promise.resolve(options.module);
  }

  /** The loaded (and initialized) module, loading it on first use. */
  module(): Promise<WasmModuleLike> {
    this.#modulePromise ??= this.#loadModule().catch((e) => {
      this.#modulePromise = null; // allow a retry after a failed load
      throw e;
    });
    return this.#modulePromise;
  }

  async call(fn: EngineFn, request: string, opts?: CallOptions): Promise<string> {
    if (opts?.signal?.aborted) throw abortError();
    const mod = await this.module();
    if (opts?.signal?.aborted) throw abortError();
    const impl = resolveWasmFn(mod, fn);
    const result = impl(request);
    const response =
      result instanceof Promise
        ? await Promise.race([
            result,
            new Promise<never>((_resolve, reject) => {
              opts?.signal?.addEventListener('abort', () => reject(abortError()), { once: true });
            }),
          ])
        : result;
    if (typeof response !== 'string') {
      throw new Error(`co_wasm "${fn}" returned a non-string response`);
    }
    return response;
  }

  asTransport(): JsonTransport {
    return (fn, request, opts) => this.call(fn, request, opts);
  }
}

/** Convenience: a `JsonTransport` backed by the same-thread WASM module. */
export function createWasmTransport(options?: WasmTransportOptions): JsonTransport {
  return new WasmTransport(options).asTransport();
}
