import { describe, expect, it, vi } from 'vitest';
import { WasmTransport } from './wasmTransport';
import { resolveWasmFn } from './wasmModule';

describe('resolveWasmFn', () => {
  it('resolves snake_case and renamed exports', () => {
    const mod = {
      explainData: () => 'x',
      export_: () => 'y',
      solve: () => 'z',
      evaluate_with_parameters: (req: string) => `single:${req}`,
      evaluate_parameter_grid: (req: string) => `grid:${req}`,
    };
    expect(resolveWasmFn(mod, 'explain_data')('')).toBe('x');
    expect(resolveWasmFn(mod, 'export')('')).toBe('y');
    expect(resolveWasmFn(mod, 'solve')('')).toBe('z');
    expect(resolveWasmFn(mod, 'evaluate_with_parameters')('a')).toBe('single:a');
    expect(resolveWasmFn(mod, 'evaluate_parameter_grid')('b')).toBe('grid:b');
  });

  it('throws a helpful error when the export is missing', () => {
    expect(() => resolveWasmFn({}, 'certificates')).toThrow(/does not export "certificates"/);
  });
});

describe('WasmTransport', () => {
  it('loads the module once and dispatches each function', async () => {
    const loader = vi.fn(async () => ({
      solve: (req: string) => `solved:${req}`,
      version: () => 'v1',
    }));
    const transport = new WasmTransport({ loadModule: loader });
    await expect(transport.call('solve', 'r')).resolves.toBe('solved:r');
    await expect(transport.call('version', '')).resolves.toBe('v1');
    expect(loader).toHaveBeenCalledTimes(1);
  });

  it('passes through async wasm exports and retries after a failed load', async () => {
    let attempts = 0;
    const transport = new WasmTransport({
      loadModule: async () => {
        attempts += 1;
        if (attempts === 1) throw new Error('wasm 404');
        return { version: async () => 'v2' };
      },
    });
    await expect(transport.call('version', '')).rejects.toThrow('wasm 404');
    await expect(transport.call('version', '')).resolves.toBe('v2');
    expect(attempts).toBe(2);
  });

  it('rejects before dispatch on an aborted signal, and during an async call', async () => {
    const transport = new WasmTransport({
      loadModule: async () => ({ solve: () => new Promise<string>(() => undefined) }),
    });
    const aborted = new AbortController();
    aborted.abort();
    await expect(transport.call('solve', '', { signal: aborted.signal })).rejects.toMatchObject({
      name: 'AbortError',
    });

    const controller = new AbortController();
    const pending = transport.call('solve', '', { signal: controller.signal });
    controller.abort();
    await expect(pending).rejects.toMatchObject({ name: 'AbortError' });
  });

  it('rejects when the wasm export returns a non-string', async () => {
    const transport = new WasmTransport({
      loadModule: async () => ({ version: () => 42 as unknown as string }),
    });
    await expect(transport.call('version', '')).rejects.toThrow(/non-string/);
  });
});
