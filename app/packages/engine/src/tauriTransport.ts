// Tauri transport (spec/api.md §12): invokes the `engine_*` commands with
// the same JSON payloads as the WASM exports.
//
// Conventions (the Rust side must match these):
//   * command: `engine_<fn>` (`engine_compile`, `engine_solve`,
//     `engine_explain_data`, ... — the function name with its underscore);
//   * args: `{ request, jobId }` where `request` is the JSON string the
//     WASM export would receive, with `"job_id"` injected into it, and
//     `jobId` is the same id as a separate argument for convenience;
//   * the command resolves with the JSON response string (or a parsed
//     object, which is re-serialized);
//   * cancellation: `engine_cancel` with `{ jobId }` (Tauri uses camelCase).
//
// Progress: the Tauri commands of spec §12 do not define a progress
// channel, so `opts.onProgress` is not invoked by this transport. If the
// Rust side later emits progress via Tauri events, this transport can be
// extended to subscribe and forward them without changing `Engine`.

import { abortError, type CallOptions, type EngineFn, type JsonTransport } from './types';
import { objectMembers } from './workerTransport';

export type TauriInvoke = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;

export interface TauriTransportOptions {
  /** Injectable for tests; defaults to `@tauri-apps/api/core` `invoke`. */
  invoke?: TauriInvoke;
  /** Generates the `job_id` for one call. Default: a per-transport counter. */
  jobIdFactory?: () => string;
}

export function tauriCommandFor(fn: EngineFn): string {
  return `engine_${fn}`;
}

export class TauriTransport {
  readonly #invoke: TauriInvoke;
  readonly #jobIdFactory: () => string;
  #counter = 0;

  constructor(options: TauriTransportOptions = {}) {
    this.#invoke =
      options.invoke ??
      (async (cmd, args) => {
        const { invoke } = await import('@tauri-apps/api/core');
        return invoke(cmd, args);
      });
    this.#jobIdFactory = options.jobIdFactory ?? (() => `job-${++this.#counter}`);
  }

  async call(fn: EngineFn, request: string, opts?: CallOptions): Promise<string> {
    if (opts?.signal?.aborted) throw abortError();
    const jobId = this.#jobIdFactory();
    const requestWithJob = injectJobId(request, jobId);
    if (opts?.signal?.aborted) throw abortError();
    const invokePromise = this.#invoke(tauriCommandFor(fn), {
      request: requestWithJob,
      jobId,
    });
    let response: unknown;
    const signal = opts?.signal;
    if (signal) {
      let onAbort: () => void = () => undefined;
      let cancelled = false;
      const aborted = new Promise<never>((_resolve, reject) => {
        onAbort = () => {
          if (cancelled) return;
          cancelled = true;
          // Fire-and-forget: the job is cancelled on the Rust side.
          try {
            void this.#invoke('engine_cancel', { jobId }).catch(() => undefined);
          } catch {
            // Cancellation is best-effort, even if an injected invoke throws.
          }
          reject(abortError());
        };
        signal.addEventListener('abort', onAbort, { once: true });
        // The signal may have aborted while invoke or listener registration ran.
        if (signal.aborted) onAbort();
      });
      try {
        response = await Promise.race([aborted, invokePromise]);
      } finally {
        signal.removeEventListener('abort', onAbort);
      }
    } else {
      response = await invokePromise;
    }
    if (typeof response === 'string') return response;
    if (typeof response === 'object' && response !== null) return JSON.stringify(response);
    throw new Error(`Tauri command "${tauriCommandFor(fn)}" returned a non-string response`);
  }

  asTransport(): JsonTransport {
    return (fn, request, opts) => this.call(fn, request, opts);
  }
}

/** Inject `"job_id"` into a JSON request string; pass through unparseable input. */
export function injectJobId(request: string, jobId: string): string {
  try {
    const parsed: unknown = JSON.parse(request);
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) return request;
    const start = request.search(/\S/);
    const members = objectMembers(request, start);
    const existing = members.filter((m) => m.key === 'job_id').at(-1);
    if (existing) {
      return (
        request.slice(0, existing.valueStart) +
        JSON.stringify(jobId) +
        request.slice(existing.valueEnd)
      );
    }
    const close = request.lastIndexOf('}');
    return (
      request.slice(0, close) +
      (members.length ? ',' : '') +
      '"job_id":' +
      JSON.stringify(jobId) +
      request.slice(close)
    );
  } catch {
    return request;
  }
}

/** Convenience: a `JsonTransport` backed by the Tauri `engine_*` commands. */
export function createTauriTransport(options?: TauriTransportOptions): JsonTransport {
  return new TauriTransport(options).asTransport();
}
