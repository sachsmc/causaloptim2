import { existsSync, readFileSync } from 'node:fs';
import { Worker as NodeWorker } from 'node:worker_threads';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  WorkerTransport,
  WorkerTransportError,
  type WorkerLike,
  type WorkerRequestMessage,
} from './workerTransport';

/** A controllable fake worker: replies are scripted per test. */
class FakeWorker implements WorkerLike {
  onmessage: WorkerLike['onmessage'] = null;
  onerror: WorkerLike['onerror'] = null;
  onmessageerror: WorkerLike['onmessageerror'] = null;
  terminated = false;
  readonly messages: WorkerRequestMessage[] = [];
  /** How the fake answers a message; default: echo a result immediately. */
  handler: (msg: WorkerRequestMessage, reply: (m: unknown) => void) => void = (msg, reply) => {
    reply({ id: msg.id, type: 'result', response: `resp:${msg.fn}` });
  };

  postMessage(message: WorkerRequestMessage): void {
    this.messages.push(message);
    const reply = (m: unknown) => this.onmessage?.({ data: m });
    // Async, like a real worker; a terminated worker never replies.
    queueMicrotask(() => {
      if (!this.terminated) this.handler(message, reply);
    });
  }

  terminate(): void {
    this.terminated = true;
  }

  crash(message = 'wasm trap'): void {
    this.onerror?.({ message });
  }
}

function setup() {
  const workers: FakeWorker[] = [];
  const transport = new WorkerTransport({
    workerUrl: 'fake://worker.js',
    workerFactory: () => {
      const w = new FakeWorker();
      workers.push(w);
      return w;
    },
  });
  return { transport, workers };
}

describe('parameter calls', () => {
  it.each(['evaluate_with_parameters', 'evaluate_parameter_grid'] as const)(
    'forwards %s and preserves the original numeric text',
    async (fn) => {
      const { transport, workers } = setup();
      const request = '{"points":[{"delta":0.50000000000000000001}]}';
      await expect(transport.call(fn, request)).resolves.toBe(`resp:${fn}`);
      expect(workers[0]!.messages[0]).toMatchObject({ fn, request });
    },
  );
});

describe('WorkerTransport timeouts', () => {
  afterEach(() => vi.useRealTimers());

  it.each([
    [
      'solve',
      '{"timeout_ms":30,"large":9007199254740993,"extra":1,"extra":2}',
      '{"large":9007199254740993,"extra":1,"extra":2}',
    ],
    ['solve', '{"large":9007199254740993,"timeout_ms":30}', '{"large":9007199254740993}'],
    ['solve', '{"timeout_ms":30}', '{}'],
    [
      'solve',
      '{"options":{"prune":false,"timeout_ms":30,"backend":"auto"}}',
      '{"options":{"prune":false,"backend":"auto"}}',
    ],
    [
      'certificates',
      '{"time\\u006fut_ms":30,"model":{"text":"},\\" ["}}',
      '{"model":{"text":"},\\" ["}}',
    ],
    ['certificates', '{"options":{"timeout_ms":30}}', '{"options":{}}'],
  ] as const)('removes only a valid timeout from %s: %s', async (fn, request, forwarded) => {
    const { transport, workers } = setup();
    const pending = transport.call(fn, request);
    expect(workers[0]!.messages[0]!.request).toBe(forwarded);
    await expect(pending).resolves.toBe(`resp:${fn}`);
  });

  it.each([
    '{"timeout_ms":0}',
    '{"timeout_ms":null}',
    '{"timeout_ms":-1}',
    '{"timeout_ms":1.0}',
    '{"timeout_ms":1e2}',
    '{"timeout_ms":"20"}',
    '{"timeout_ms":18446744073709551616}',
    '{"timeout_ms":1,"options":{"timeout_ms":null}}',
    '{"timeout_ms":1,"timeout_ms":2}',
    '{"options":{"timeout_ms":1,"timeout_ms":2}}',
    '{"options":{},"options":{"timeout_ms":1}}',
    '{"timeout_ms":1,',
    '[{"timeout_ms":1}]',
  ])('passes invalid or ambiguous JSON unchanged: %s', async (request) => {
    const { transport, workers } = setup();
    const pending = transport.call('solve', request);
    expect(workers[0]!.messages[0]!.request).toBe(request);
    await pending;
  });

  it('does not interpret timeouts on other operations', async () => {
    const { transport, workers } = setup();
    const request = '{"timeout_ms":50}';
    await transport.call('compile', request);
    expect(workers[0]!.messages[0]!.request).toBe(request);
  });

  it.each(['solve', 'certificates'] as const)(
    'times out a running %s, clears listeners, rejects collateral and reinitializes',
    async (fn) => {
      vi.useFakeTimers();
      const { transport, workers } = setup();
      const controller = new AbortController();
      const remove = vi.spyOn(controller.signal, 'removeEventListener');
      const timed = transport.call(fn, '{"timeout_ms":25}', { signal: controller.signal });
      workers[0]!.handler = () => undefined;
      const other = transport.call('compile', '{}');
      const otherRejected = expect(other).rejects.toBeInstanceOf(WorkerTransportError);
      const stale = workers[0]!.onmessage;
      vi.advanceTimersByTime(24);
      expect(transport.pendingCount).toBe(2);
      vi.advanceTimersByTime(1);
      const result = JSON.parse(await timed);
      expect(result).toEqual({
        api_version: '1',
        ok: false,
        diagnostics: [
          {
            code: 'T002',
            severity: 'error',
            message: expect.stringContaining('25 ms'),
            span: null,
            path: null,
            fix: expect.any(String),
            theorem: null,
          },
        ],
      });
      await otherRejected;
      expect(remove).toHaveBeenCalledWith('abort', expect.any(Function));
      expect(workers[0]!.terminated).toBe(true);
      expect(transport.pendingCount).toBe(0);
      expect(vi.getTimerCount()).toBe(0);
      const next = transport.call('version', '{}');
      stale?.({ data: { id: 3, type: 'result', response: 'stale' } });
      controller.abort();
      await expect(next).resolves.toBe('resp:version');
      expect(workers).toHaveLength(2);
      expect(workers[1]!.terminated).toBe(false);
    },
  );

  it('times out a queued call from submission and terminates its running peer', async () => {
    vi.useFakeTimers();
    const { transport, workers } = setup();
    const running = transport.call('solve', '{}');
    workers[0]!.handler = () => undefined;
    const runningRejected = expect(running).rejects.toBeInstanceOf(WorkerTransportError);
    const queued = transport.call('certificates', '{"options":{"timeout_ms":10}}');
    vi.advanceTimersByTime(10);
    expect(JSON.parse(await queued).diagnostics[0].code).toBe('T002');
    await runningRejected;
    expect(workers[0]!.terminated).toBe(true);
    await expect(transport.call('version', '{}')).resolves.toBe('resp:version');
  });

  it('clears timers on result, worker error, abort, and postMessage failure', async () => {
    vi.useFakeTimers();
    const { transport, workers } = setup();
    await expect(transport.call('solve', '{"timeout_ms":10}')).resolves.toBe('resp:solve');
    expect(vi.getTimerCount()).toBe(0);
    const bad = transport.call('solve', '{"timeout_ms":10}');
    workers[0]!.handler = (msg, reply) => reply({ id: msg.id, type: 'error', message: 'bad' });
    await expect(bad).rejects.toThrow('bad');
    expect(vi.getTimerCount()).toBe(0);
    const controller = new AbortController();
    const aborted = transport.call('solve', '{"timeout_ms":10}', { signal: controller.signal });
    controller.abort();
    await expect(aborted).rejects.toMatchObject({ name: 'AbortError' });
    expect(vi.getTimerCount()).toBe(0);
    const fake = new FakeWorker();
    fake.postMessage = () => {
      throw new Error('post failed');
    };
    const broken = new WorkerTransport({ workerFactory: () => fake });
    await expect(broken.call('solve', '{"timeout_ms":10}')).rejects.toThrow('post failed');
    expect(vi.getTimerCount()).toBe(0);
    vi.advanceTimersByTime(10);
    expect(fake.terminated).toBe(false);
  });

  it('handles an abort during worker creation without sending a request', async () => {
    const controller = new AbortController();
    const worker = new FakeWorker();
    const transport = new WorkerTransport({
      workerFactory: () => {
        controller.abort();
        return worker;
      },
    });
    await expect(
      transport.call('solve', '{"timeout_ms":100}', { signal: controller.signal }),
    ).rejects.toMatchObject({ name: 'AbortError' });
    expect(worker.messages).toEqual([]);
    expect(worker.terminated).toBe(true);
    expect(transport.pendingCount).toBe(0);
  });

  it('clears timers on worker crash and dispose', async () => {
    vi.useFakeTimers();
    const { transport, workers } = setup();
    const crashed = transport.call('solve', '{"timeout_ms":100}');
    workers[0]!.crash();
    await expect(crashed).rejects.toBeInstanceOf(WorkerTransportError);
    expect(vi.getTimerCount()).toBe(0);
    const disposed = transport.call('certificates', '{"timeout_ms":100}');
    transport.dispose();
    await expect(disposed).rejects.toBeInstanceOf(WorkerTransportError);
    expect(vi.getTimerCount()).toBe(0);
  });

  it('does not clamp large valid delays to an immediate timeout', async () => {
    vi.useFakeTimers();
    const { transport, workers } = setup();
    const pending = transport.call('solve', '{"timeout_ms":2147483650}');
    workers[0]!.handler = () => undefined;
    vi.advanceTimersByTime(2_147_483_647);
    expect(workers[0]!.terminated).toBe(false);
    vi.advanceTimersByTime(3);
    expect(JSON.parse(await pending).diagnostics[0].code).toBe('T002');
  });

  it('ignores an unknown message type without dropping the pending call', async () => {
    const { transport, workers } = setup();
    const pending = transport.call('solve', '{"timeout_ms":1000}');
    workers[0]!.handler = (msg, reply) => {
      reply({ id: msg.id, type: 'unknown' });
      reply({ id: msg.id, type: 'result', response: 'ok' });
    };
    await expect(pending).resolves.toBe('ok');
  });

  it.each(['running', 'queued'] as const)(
    'enforces a real-thread %s deadline and creates a new worker',
    async (deadline) => {
      let created = 0;
      const transport = new WorkerTransport({
        workerFactory: () => {
          created++;
          const thread = new NodeWorker(
            `
            const { parentPort } = require('node:worker_threads');
            parentPort.on('message', (msg) => {
              if (msg.fn === 'solve') {
                parentPort.postMessage({ id: msg.id, type: 'progress', phase: 'enumerate', fraction: 0 });
                Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 10000);
              }
              parentPort.postMessage({ id: msg.id, type: 'result', response: 'done' });
            });
          `,
            { eval: true },
          );
          const adapter: WorkerLike = {
            onmessage: null,
            onerror: null,
            onmessageerror: null,
            postMessage: (message) => thread.postMessage(message),
            terminate: () => {
              void thread.terminate();
            },
          };
          thread.on('message', (data: unknown) => adapter.onmessage?.({ data }));
          thread.on('error', (error) =>
            adapter.onerror?.({ message: error instanceof Error ? error.message : String(error) }),
          );
          thread.on('messageerror', (data: unknown) => adapter.onmessageerror?.({ data }));
          return adapter;
        },
      });
      let markStarted!: () => void;
      const started = new Promise<void>((resolve) => {
        markStarted = resolve;
      });
      try {
        const running = transport.call(
          'solve',
          deadline === 'running' ? '{"timeout_ms":1500}' : '{}',
          {
            onProgress: markStarted,
          },
        );
        const runningOutcome = running.then(
          (value) => ({ value }),
          (error: unknown) => ({ error }),
        );
        await started;
        const queued = transport.call(
          'certificates',
          deadline === 'queued' ? '{"timeout_ms":100}' : '{}',
        );
        const queuedOutcome = queued.then(
          (value) => ({ value }),
          (error: unknown) => ({ error }),
        );
        const first = await runningOutcome;
        const second = await queuedOutcome;
        const timed = deadline === 'running' ? first : second;
        const collateral = deadline === 'running' ? second : first;
        expect('value' in timed && JSON.parse(timed.value!).diagnostics[0].code).toBe('T002');
        expect('error' in collateral && collateral.error).toBeInstanceOf(WorkerTransportError);
        expect(transport.pendingCount).toBe(0);
        await expect(transport.call('version', '{}')).resolves.toBe('done');
        expect(created).toBe(2);
      } finally {
        transport.dispose();
      }
    },
    10_000,
  );

  // Generated artifacts are optional in source checkouts; exercise the real
  // facade when the package has been built, not just a simulated response.
  it.skipIf(
    !existsSync(new URL('../pkg/co_wasm_bg.wasm', import.meta.url)) ||
      !existsSync(new URL('../pkg/co_wasm.js', import.meta.url)),
  )(
    'passes stripped requests to the real WASM solve and certificates facade',
    async () => {
      const moduleUrl = new URL('../pkg/co_wasm.js', import.meta.url);
      const wasm = await import(/* @vite-ignore */ moduleUrl.href);
      await wasm.default({
        module_or_path: readFileSync(new URL('../pkg/co_wasm_bg.wasm', import.meta.url)),
      });
      const model = JSON.parse(
        readFileSync(
          new URL('../../../../spec/examples/balke-pearl.cobound', import.meta.url),
          'utf8',
        ),
      );
      const worker = new FakeWorker();
      worker.handler = (msg, reply) =>
        reply({ id: msg.id, type: 'result', response: wasm[msg.fn](msg.request) });
      const transport = new WorkerTransport({ workerFactory: () => worker });
      for (const fn of ['solve', 'certificates'] as const) {
        const request = JSON.stringify({ api_version: '1', model, timeout_ms: 60_000 });
        const direct = JSON.parse(wasm[fn](request));
        expect(direct.ok).toBe(false);
        const response = JSON.parse(await transport.call(fn, request));
        expect(response.ok, JSON.stringify(response)).toBe(true);
        expect(response.result).toBeDefined();
      }
      const invalid = JSON.stringify({ api_version: '1', model, timeout_ms: -1 });
      expect(JSON.parse(await transport.call('solve', invalid))).toEqual(
        JSON.parse(wasm.solve(invalid)),
      );
      const duplicate = JSON.stringify({
        api_version: '1',
        model,
        timeout_ms: 1,
        options: { timeout_ms: 1 },
      });
      expect(JSON.parse(await transport.call('solve', duplicate))).toEqual(
        JSON.parse(wasm.solve(duplicate)),
      );
    },
    30_000,
  );
});

describe('WorkerTransport', () => {
  it('creates the worker lazily and resolves with the response string', async () => {
    const { transport, workers } = setup();
    expect(workers).toHaveLength(0);
    const res = await transport.call('solve', '{"api_version":"1"}');
    expect(res).toBe('resp:solve');
    expect(workers).toHaveLength(1);
    expect(workers[0]?.messages).toEqual([{ id: 1, fn: 'solve', request: '{"api_version":"1"}' }]);
    // Second call reuses the same worker, with the next id.
    await transport.call('version', '{}');
    expect(workers).toHaveLength(1);
    expect(workers[0]?.messages[1]?.id).toBe(2);
  });

  it('forwards progress messages to onProgress', async () => {
    const { transport, workers } = setup();
    const seen: unknown[] = [];
    const pending = transport.call('solve', '{}', { onProgress: (p) => seen.push(p) });
    await pending;
    expect(seen).toEqual([]); // default handler sends no progress

    workers[0]!.handler = (msg, reply) => {
      reply({ id: msg.id, type: 'progress', phase: 'enumerate', fraction: 0.4 });
      reply({ id: msg.id, type: 'result', response: 'done' });
    };
    const res = await transport.call('solve', '{}', { onProgress: (p) => seen.push(p) });
    expect(res).toBe('done');
    expect(seen).toEqual([{ type: 'progress', phase: 'enumerate', fraction: 0.4 }]);
  });

  it('rejects with WorkerTransportError on an error message', async () => {
    const { transport, workers } = setup();
    const pending = transport.call('solve', '{}');
    workers[0]!.handler = (msg, reply) =>
      reply({ id: msg.id, type: 'error', message: 'B301 backend failure' });
    await expect(pending).rejects.toThrow('B301 backend failure');
    await expect(pending).rejects.toBeInstanceOf(WorkerTransportError);
    // The worker survives an engine error and can serve the next call.
    expect(transport.pendingCount).toBe(0);
  });

  it('aborting terminates the worker, rejects with AbortError, and the next call re-instantiates it', async () => {
    const { transport, workers } = setup();
    // Never reply: simulate a long synchronous solve.
    const pending = transport.call('solve', '{}', { signal: new AbortController().signal });
    workers[0]!.handler = () => undefined;
    const controller = new AbortController();
    const slow = transport.call('solve', '{}', { signal: controller.signal });
    // Make the second call the pending one (first already queued with default handler)
    controller.abort();
    await expect(slow).rejects.toMatchObject({ name: 'AbortError' });
    await expect(pending).rejects.toBeInstanceOf(WorkerTransportError); // collateral
    expect(workers[0]?.terminated).toBe(true);
    expect(transport.worker).toBeNull();

    // Reinitialization: the next call builds a fresh worker (generation bumped).
    const generation = transport.generation;
    const res = await transport.call('version', '{}');
    expect(res).toBe('resp:version');
    expect(workers).toHaveLength(2);
    expect(workers[1]?.terminated).toBe(false);
    expect(transport.generation).toBeGreaterThan(generation);
    expect(transport.pendingCount).toBe(0);
  });

  it('rejects immediately on an already-aborted signal without creating a worker', async () => {
    const { transport, workers } = setup();
    const controller = new AbortController();
    controller.abort();
    await expect(
      transport.call('solve', '{}', { signal: controller.signal }),
    ).rejects.toMatchObject({
      name: 'AbortError',
    });
    expect(workers).toHaveLength(0);
  });

  it('a worker crash rejects all pending calls and the next call re-instantiates', async () => {
    const { transport, workers } = setup();
    const a = transport.call('solve', '{}');
    const b = transport.call('compile', '{}');
    workers[0]!.handler = () => undefined; // hang
    // Re-issue with hanging handler is already queued; crash the worker.
    workers[0]?.crash('RuntimeError: unreachable');
    await expect(a).rejects.toThrow('RuntimeError: unreachable');
    await expect(b).rejects.toThrow('RuntimeError: unreachable');
    expect(workers[0]?.terminated).toBe(true);
    expect(transport.worker).toBeNull();

    const res = await transport.call('version', '{}');
    expect(res).toBe('resp:version');
    expect(workers).toHaveLength(2);
  });

  it('terminate() rejects pending calls and dispose() is idempotent', async () => {
    const { transport, workers } = setup();
    const pending = transport.call('solve', '{}');
    workers[0]!.handler = () => undefined;
    transport.terminate();
    await expect(pending).rejects.toBeInstanceOf(WorkerTransportError);
    transport.dispose();
    transport.dispose();
    expect(transport.worker).toBeNull();
    expect(transport.pendingCount).toBe(0);
  });

  it('ignores messages with unknown ids', async () => {
    const { transport, workers } = setup();
    const pending = transport.call('solve', '{}');
    workers[0]!.handler = (msg, reply) => {
      reply({ id: 9999, type: 'result', response: 'stray' });
      reply({ id: msg.id, type: 'result', response: 'real' });
    };
    await expect(pending).resolves.toBe('real');
  });
});
