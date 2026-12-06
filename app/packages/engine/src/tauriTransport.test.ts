import { describe, expect, it, vi } from 'vitest';
import { TauriTransport, injectJobId, tauriCommandFor } from './tauriTransport';

describe('tauri transport', () => {
  it('names commands engine_<fn> and injects job_id into the request', async () => {
    const invoke = vi.fn(async () => '{"api_version":"1","ok":true,"diagnostics":[]}');
    const transport = new TauriTransport({ invoke, jobIdFactory: () => 'job-7' });
    const res = await transport.call('explain_data', '{"api_version":"1","model":{}}');
    expect(res).toContain('"ok":true');
    expect(tauriCommandFor('explain_data')).toBe('engine_explain_data');
    expect(invoke).toHaveBeenCalledWith('engine_explain_data', {
      request: '{"api_version":"1","model":{},"job_id":"job-7"}',
      jobId: 'job-7',
    });
  });

  it('re-serializes object responses and rejects non-string responses', async () => {
    const objectTransport = new TauriTransport({ invoke: async () => ({ ok: true }) });
    await expect(objectTransport.call('version', '{}')).resolves.toBe('{"ok":true}');

    const bad = new TauriTransport({ invoke: async () => 42 });
    await expect(bad.call('version', '{}')).rejects.toThrow(/non-string/);
  });

  it('aborting calls engine_cancel with the job_id and rejects with AbortError', async () => {
    const invoke = vi.fn((cmd: string) => {
      if (cmd === 'engine_cancel') return Promise.resolve(null);
      return new Promise<string>(() => undefined); // a long-running solve
    });
    const transport = new TauriTransport({ invoke, jobIdFactory: () => 'job-9' });
    const controller = new AbortController();
    const pending = transport.call('solve', '{}', { signal: controller.signal });
    controller.abort();
    await expect(pending).rejects.toMatchObject({ name: 'AbortError' });
    expect(invoke).toHaveBeenCalledWith('engine_cancel', { jobId: 'job-9' });
  });

  it('cleans up after success and failure so late abort cannot cancel', async () => {
    for (const fail of [false, true]) {
      const controller = new AbortController();
      const remove = vi.spyOn(controller.signal, 'removeEventListener');
      const invoke = vi.fn(async () => {
        if (fail) throw new Error('invoke failed');
        return '{}';
      });
      const pending = new TauriTransport({ invoke }).call('solve', '{}', {
        signal: controller.signal,
      });
      if (fail) await expect(pending).rejects.toThrow('invoke failed');
      else await expect(pending).resolves.toBe('{}');
      expect(remove).toHaveBeenCalledWith('abort', expect.any(Function));
      controller.abort();
      expect(invoke).toHaveBeenCalledTimes(1);
    }
  });

  it('catches an abort during invoke even when invoke already resolved', async () => {
    const controller = new AbortController();
    const invoke = vi.fn((cmd: string) => {
      if (cmd !== 'engine_cancel') controller.abort();
      return Promise.resolve('{}');
    });
    const transport = new TauriTransport({ invoke, jobIdFactory: () => 'race' });
    const pending = transport.call('solve', '{}', {
      signal: controller.signal,
    });
    await expect(pending).rejects.toMatchObject({ name: 'AbortError' });
    expect(invoke).toHaveBeenCalledTimes(2);
    expect(invoke).toHaveBeenLastCalledWith('engine_cancel', { jobId: 'race' });
  });

  it('cancels only once if the signal aborts during listener registration', async () => {
    const controller = new AbortController();
    const signal = controller.signal;
    const add = signal.addEventListener.bind(signal);
    vi.spyOn(signal, 'addEventListener').mockImplementation((type, listener, options) => {
      add(type, listener, options);
      controller.abort();
    });
    const invoke = vi.fn((cmd: string) => {
      if (cmd === 'engine_cancel') return Promise.resolve(null);
      return new Promise<string>(() => undefined);
    });
    const transport = new TauriTransport({ invoke });
    const result = transport.call('solve', '{}', { signal });
    await expect(result).rejects.toMatchObject({ name: 'AbortError' });
    expect(invoke).toHaveBeenCalledTimes(2);
    expect(invoke).toHaveBeenLastCalledWith('engine_cancel', { jobId: 'job-1' });
  });

  it('does not invoke or cancel if the signal was already aborted', async () => {
    const controller = new AbortController();
    controller.abort();
    const invoke = vi.fn(async () => '{}');
    const transport = new TauriTransport({ invoke });
    const result = transport.call('solve', '{}', { signal: controller.signal });
    await expect(result).rejects.toMatchObject({ name: 'AbortError' });
    expect(invoke).not.toHaveBeenCalled();
  });

  it('does not submit a job if the signal aborts while creating its id', async () => {
    const controller = new AbortController();
    const invoke = vi.fn(async () => '{}');
    const transport = new TauriTransport({
      invoke,
      jobIdFactory: () => {
        controller.abort();
        return 'unused';
      },
    });
    const result = transport.call('solve', '{}', { signal: controller.signal });
    await expect(result).rejects.toMatchObject({ name: 'AbortError' });
    expect(invoke).not.toHaveBeenCalled();
  });

  it('injectJobId passes unparseable input through unchanged', () => {
    expect(injectJobId('not json', 'j1')).toBe('not json');
    expect(injectJobId('42', 'j1')).toBe('42');
    expect(JSON.parse(injectJobId('{"a":1}', 'j1'))).toEqual({ a: 1, job_id: 'j1' });
  });
  it('preserves exact numeric tokens while routing parameter operations', async () => {
    const invoke = vi.fn(async () => '{}');
    const t = new TauriTransport({ invoke, jobIdFactory: () => 'j' });
    const request =
      '{"api_version":"1","points":[{"delta":0.50000000000000000001}],"job_id":"old"}';
    for (const fn of ['evaluate_with_parameters', 'evaluate_parameter_grid'] as const) {
      await t.call(fn, request);
      expect(invoke).toHaveBeenLastCalledWith(`engine_${fn}`, {
        request: '{"api_version":"1","points":[{"delta":0.50000000000000000001}],"job_id":"j"}',
        jobId: 'j',
      });
    }
    expect(injectJobId('{"x":9007199254740993}', 'j')).toBe('{"x":9007199254740993,"job_id":"j"}');
  });
});
