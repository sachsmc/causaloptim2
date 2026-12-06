import { afterEach, describe, expect, it, vi } from 'vitest';
import { getEngine, setEngine } from './index';
import { createMockEngine } from './mock';

afterEach(() => {
  setEngine(null);
  vi.unstubAllGlobals();
});

describe('engine selection', () => {
  it('defaults to the WASM worker in a browser and caches it', () => {
    vi.stubGlobal('isTauri', false);
    const engine = getEngine();
    expect(engine.kind).toBe('wasm');
    expect(getEngine()).toBe(engine);
  });

  it('selects the Tauri transport and invokes the shell bridge', async () => {
    vi.stubGlobal('isTauri', true);
    const invoke = vi.fn(async () => '{"api_version":"1","ok":true,"diagnostics":[]}');
    vi.stubGlobal('__TAURI_INTERNALS__', { invoke });
    const engine = getEngine();
    expect(engine.kind).toBe('tauri');
    expect((await engine.version()).ok).toBe(true);
    expect(invoke).toHaveBeenCalledWith(
      'engine_version',
      { request: '{"api_version":"1","job_id":"job-1"}', jobId: 'job-1' },
      undefined,
    );
  });

  it('preserves explicit injection and null restores automatic selection', () => {
    vi.stubGlobal('isTauri', false);
    const mock = createMockEngine();
    setEngine(mock);
    expect(getEngine()).toBe(mock);
    setEngine(null);
    expect(getEngine().kind).toBe('wasm');
  });
});
