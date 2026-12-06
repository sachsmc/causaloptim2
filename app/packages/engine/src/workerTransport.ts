// Web Worker promise JSON transport (spec/api.md §12).
//
// The WASM engine runs in a dedicated Web Worker (src/worker.ts) so a long
// `solve` never blocks the UI thread. Calls are promise-based: each call
// gets a monotonically increasing id, the worker replies with the JSON
// response string for that id, and progress messages
// (`{type:"progress", phase, fraction}`) are forwarded to `opts.onProgress`.
//
// Timeouts start when a call is submitted (including worker/queue time). A
// timed-out call receives a T002 JSON diagnostic; the shared worker is
// terminated and other pending calls reject, just as on cancellation.
//
// Cancellation (spec §12: "Cancellation terminates the worker"):
//   * Aborting `opts.signal` terminates the worker immediately. The aborted
//     call rejects with an `AbortError`; every other pending call rejects
//     too (its worker is gone) with a `WorkerTransportError`.
//   * The worker is re-created lazily on the next call
//     ("worker reinitialization"), with a fresh generation counter, so the
//     engine is usable again after a cancel, a crash, or `dispose()`.
//   * A worker `error` event (e.g. a WASM trap from a cddlib `abort()`)
//     rejects all pending calls and the next call re-instantiates the wasm
//     module in a fresh worker.
//
// The worker is created from `workerUrl` (default: `./worker.js` next to
// the built module; Vite users should pass
// `new URL('../worker.ts', import.meta.url)` or the built worker URL).
// `workerFactory` is injectable for tests and for non-DOM hosts.

import { abortError, type CallOptions, type EngineFn, type JsonTransport } from './types';

export interface WorkerRequestMessage {
  id: number;
  fn: EngineFn;
  request: string;
}

export type WorkerResponseMessage =
  | { id: number; type: 'result'; response: string }
  | { id: number; type: 'progress'; phase: string; fraction: number }
  | { id: number; type: 'error'; message: string };

/** Minimal structural view of a Web Worker, so tests can inject a fake. */
export interface WorkerLike {
  postMessage(message: WorkerRequestMessage): void;
  terminate(): void;
  onmessage: ((event: { data: unknown }) => void) | null;
  onerror: ((event: { message?: string }) => void) | null;
  onmessageerror: ((event: { data?: unknown }) => void) | null;
}

export type WorkerFactory = (url: string | URL) => WorkerLike;

export class WorkerTransportError extends Error {
  readonly code = 'T000';
  constructor(message: string) {
    super(message);
    this.name = 'WorkerTransportError';
  }
}

export interface WorkerTransportOptions {
  workerUrl?: string | URL;
  workerFactory?: WorkerFactory;
}

interface Pending {
  resolve: (response: string) => void;
  reject: (error: unknown) => void;
  onProgress?: CallOptions['onProgress'];
  signal?: AbortSignal;
  onAbort?: () => void;
  timer?: ReturnType<typeof setTimeout>;
}

interface JsonMember {
  key: string;
  start: number;
  valueStart: number;
  valueEnd: number;
}

// JSON.parse followed by JSON.stringify would change unrelated large integers,
// duplicate keys, and numeric spellings before Rust gets to validate them.
// After validating the JSON, scan only the two relevant object levels and
// remove the selected member directly from the original text.
export function objectMembers(text: string, start: number): JsonMember[] {
  const members: JsonMember[] = [];
  let i = start + 1;
  const whitespace = () => {
    while (/\s/.test(text[i] ?? '') && i < text.length) i++;
  };
  const stringEnd = () => {
    i++; // opening quote
    while (i < text.length) {
      if (text[i] === '\\') i += 2;
      else if (text[i++] === '"') break;
    }
  };
  whitespace();
  while (text[i] !== '}') {
    const memberStart = i;
    stringEnd();
    const key = JSON.parse(text.slice(memberStart, i)) as string;
    whitespace();
    i++; // colon
    whitespace();
    const valueStart = i;
    if (text[i] === '"') {
      stringEnd();
    } else if (text[i] === '{' || text[i] === '[') {
      let depth = 0;
      do {
        const c = text[i];
        if (c === '"') stringEnd();
        else {
          if (c === '{' || c === '[') depth++;
          if (c === '}' || c === ']') depth--;
          i++;
        }
      } while (depth > 0);
    } else {
      while (i < text.length && !/[,}\]\s]/.test(text[i]!)) i++;
    }
    members.push({ key, start: memberStart, valueStart, valueEnd: i });
    whitespace();
    if (text[i] === ',') {
      i++;
      whitespace();
    } else break;
  }
  return members;
}

function extractTimeout(fn: EngineFn, request: string): { request: string; ms?: number } {
  if (fn !== 'solve' && fn !== 'certificates') return { request };
  try {
    const parsed: unknown = JSON.parse(request);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return { request };
    const rootStart = request.search(/\S/);
    const root = objectMembers(request, rootStart);
    const options = root.filter((m) => m.key === 'options');
    // Ambiguous repeated keys must reach Rust unchanged.
    if (options.length > 1) return { request };
    const option = options[0];
    const nested =
      option && request[option.valueStart] === '{' ? objectMembers(request, option.valueStart) : [];
    const topTimeouts = root.filter((m) => m.key === 'timeout_ms');
    const nestedTimeouts = nested.filter((m) => m.key === 'timeout_ms');
    if (topTimeouts.length + nestedTimeouts.length !== 1) return { request };
    const members = topTimeouts.length ? root : nested;
    const target = (topTimeouts[0] ?? nestedTimeouts[0])!;
    const raw = request.slice(target.valueStart, target.valueEnd);
    // Match the native runner: a positive u64 JSON integer, not a float,
    // zero, null, or a value outside u64. Avoid Number rounding in validation.
    if (
      !/^[1-9][0-9]*$/.test(raw) ||
      raw.length > 20 ||
      (raw.length === 20 && raw > '18446744073709551615')
    )
      return { request };
    const index = members.indexOf(target);
    const previous = members[index - 1];
    const next = members[index + 1];
    const from = next ? target.start : previous ? previous.valueEnd : target.start;
    const to = next ? next.start : target.valueEnd;
    return { request: request.slice(0, from) + request.slice(to), ms: Number(raw) };
  } catch {
    // Malformed JSON and anything else the scanner cannot handle go to Rust.
    return { request };
  }
}

function timeoutResponse(ms: number): string {
  return JSON.stringify({
    api_version: '1',
    ok: false,
    diagnostics: [
      {
        code: 'T002',
        severity: 'error',
        message: `The engine call exceeded its timeout of ${ms} ms before returning`,
        span: null,
        path: null,
        fix: "Raise timeout_ms, or reduce the problem (see compile's sizes estimate).",
        theorem: null,
      },
    ],
  });
}

// Browsers and Node clamp larger delays to 2^31-1 ms (sometimes to 1 ms).
const MAX_TIMER_DELAY = 2_147_483_647;

export class WorkerTransport {
  readonly #workerUrl: string | URL;
  readonly #factory: WorkerFactory;
  #worker: WorkerLike | null = null;
  /** Incremented on every (re)creation; stale messages are ignored. */
  generation = 0;
  #nextId = 1;
  readonly #pending = new Map<number, Pending>();

  constructor(options: WorkerTransportOptions = {}) {
    this.#workerUrl = options.workerUrl ?? new URL('./worker.js', import.meta.url);
    this.#factory =
      options.workerFactory ??
      ((url) => {
        if (typeof Worker === 'undefined') {
          throw new WorkerTransportError('Web Workers are not available in this environment');
        }
        return new Worker(url, { type: 'module' }) as unknown as WorkerLike;
      });
  }

  get pendingCount(): number {
    return this.#pending.size;
  }

  get worker(): WorkerLike | null {
    return this.#worker;
  }

  /** Create the worker if needed (this is the reinitialization point). */
  ensureWorker(): WorkerLike {
    if (this.#worker) return this.#worker;
    const worker = this.#factory(this.#workerUrl);
    const generation = ++this.generation;
    worker.onmessage = (event) => {
      if (generation !== this.generation) return; // from a terminated worker
      this.#handleMessage(event.data);
    };
    worker.onerror = (event) => {
      if (generation !== this.generation) return;
      this.#failAll(new WorkerTransportError(event.message ?? 'engine worker error'));
      this.#dropWorker();
    };
    worker.onmessageerror = () => {
      if (generation !== this.generation) return;
      this.#failAll(new WorkerTransportError('engine worker failed to decode a message'));
      this.#dropWorker();
    };
    this.#worker = worker;
    return worker;
  }

  #handleMessage(data: unknown): void {
    if (typeof data !== 'object' || data === null) return;
    const msg = data as Partial<WorkerResponseMessage> & { id?: unknown };
    if (typeof msg.id !== 'number') return;
    const pending = this.#pending.get(msg.id);
    if (!pending) return;
    if (msg.type === 'progress') {
      pending.onProgress?.({
        type: 'progress',
        phase: msg.phase as 'construct' | 'enumerate' | 'prune' | 'certify',
        fraction: typeof msg.fraction === 'number' ? msg.fraction : 0,
      });
      return;
    }
    if (msg.type !== 'result' && msg.type !== 'error') return;
    this.#settle(msg.id);
    if (msg.type === 'result') {
      if (typeof msg.response === 'string') pending.resolve(msg.response);
      else pending.reject(new WorkerTransportError('engine worker returned a non-string response'));
    } else if (msg.type === 'error') {
      pending.reject(new WorkerTransportError(msg.message ?? 'engine worker error'));
    }
  }

  #settle(id: number): void {
    const pending = this.#pending.get(id);
    if (!pending) return;
    this.#pending.delete(id);
    if (pending.timer !== undefined) clearTimeout(pending.timer);
    if (pending.signal && pending.onAbort) {
      pending.signal.removeEventListener('abort', pending.onAbort);
    }
  }

  #failAll(error: unknown): void {
    for (const [id, pending] of [...this.#pending]) {
      this.#settle(id);
      pending.reject(error);
    }
  }

  #dropWorker(): void {
    const worker = this.#worker;
    this.#worker = null;
    this.generation += 1;
    if (worker) {
      worker.onmessage = null;
      worker.onerror = null;
      worker.onmessageerror = null;
      worker.terminate();
    }
  }

  /**
   * Terminate the worker and reject every pending call. The next call
   * creates a fresh worker (reinitialization).
   */
  terminate(): void {
    this.#failAll(new WorkerTransportError('engine worker terminated'));
    this.#dropWorker();
  }

  /** Alias for `terminate()`, for symmetry with other transports. */
  dispose(): void {
    this.terminate();
  }

  call(fn: EngineFn, request: string, opts?: CallOptions): Promise<string> {
    if (opts?.signal?.aborted) return Promise.reject(abortError());
    const started = performance.now();
    const extracted = extractTimeout(fn, request);
    const worker = this.ensureWorker();
    const id = this.#nextId++;
    return new Promise<string>((resolve, reject) => {
      const pending: Pending = {
        resolve,
        reject,
        onProgress: opts?.onProgress,
        signal: opts?.signal,
      };
      this.#pending.set(id, pending);
      if (opts?.signal) {
        pending.onAbort = () => {
          if (!this.#pending.has(id)) return;
          // Cancellation terminates the worker (spec §12). The aborted call
          // gets an AbortError; collateral pending calls are rejected by
          // terminate() with WorkerTransportError. The next call re-creates
          // the worker.
          this.#settle(id);
          reject(abortError());
          this.terminate();
        };
        opts.signal.addEventListener('abort', pending.onAbort, { once: true });
        // Catch an abort during worker creation or listener registration.
        if (opts.signal.aborted) pending.onAbort();
        if (!this.#pending.has(id)) return;
      }
      if (extracted.ms !== undefined) {
        const ms = extracted.ms;
        const schedule = () => {
          const remaining = ms - (performance.now() - started);
          if (remaining <= 0) {
            if (!this.#pending.has(id)) return;
            this.#settle(id);
            resolve(timeoutResponse(ms));
            this.terminate();
          } else {
            pending.timer = setTimeout(schedule, Math.min(remaining, MAX_TIMER_DELAY));
          }
        };
        schedule();
        if (!this.#pending.has(id)) return;
      }
      try {
        worker.postMessage({ id, fn, request: extracted.request });
      } catch (e) {
        this.#settle(id);
        reject(e);
      }
    });
  }

  /** The `JsonTransport` view of this transport. */
  asTransport(): JsonTransport {
    return (fn, request, opts) => this.call(fn, request, opts);
  }
}

/** Convenience: a `JsonTransport` backed by a lazily created worker. */
export function createWorkerTransport(options?: WorkerTransportOptions): JsonTransport {
  return new WorkerTransport(options).asTransport();
}
