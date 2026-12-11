import type { Engine } from './types';
import { isTauri } from '@tauri-apps/api/core';
import { createTauriTransport, createWorkerTransport, type WorkerLike } from '@causaloptim2/engine';
import EngineWorker from '@causaloptim2/engine/worker?worker';
import { createJsonEngine } from './jsonEngine';

export * from './types';
export { createJsonEngine } from './jsonEngine';

let current: Engine | null = null;

/** Lazily select the real engine; tests can explicitly inject an alternative. */
export function getEngine(): Engine {
  current ??= isTauri()
    ? createJsonEngine('tauri', createTauriTransport())
    : createJsonEngine(
        'wasm',
        createWorkerTransport({
          // Vite bundles this entry as a module worker, including the wasm asset.
          workerFactory: () => new EngineWorker() as unknown as WorkerLike,
        }),
      );
  return current;
}

/** Passing null restores automatic backend selection on the next call. */
export function setEngine(engine: Engine | null): void {
  current = engine;
}
