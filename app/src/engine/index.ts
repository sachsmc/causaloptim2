import type { Engine } from './types';
import { createMockEngine } from './mock';

export * from './types';
export { createJsonEngine } from './jsonEngine';

let current: Engine | null = null;

/**
 * The engine used by the UI. Until B2 lands this is the mock. B2 replaces the default in
 * one place: construct `createJsonEngine('wasm' | 'tauri', transport)` from
 * `@causaloptim2/engine` here (or call `setEngine` at startup).
 */
export function getEngine(): Engine {
  current ??= createMockEngine();
  return current;
}

export function setEngine(engine: Engine | null): void {
  current = engine;
}
