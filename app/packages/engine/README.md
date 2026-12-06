# @causaloptim2/engine

The real engine behind the A1 seam (`app/src/engine/index.ts`, spec/api.md §12).
The app talks to the engine only through the `Engine` interface; this package
supplies the transports and the adapter that builds that interface from a raw
JSON transport:

```ts
import { createJsonEngine, createWorkerTransport } from '@causaloptim2/engine';
// Vite bundles the worker entry and its wasm-bindgen asset together.
import workerUrl from '@causaloptim2/engine/worker?worker&url';

setEngine(createJsonEngine('wasm', createWorkerTransport({ workerUrl })));

// Tauri desktop build:
setEngine(createJsonEngine('tauri', createTauriTransport()));
```

| Export                                      | What it is                                                                                       |
| ------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| `createJsonEngine(kind, transport)`         | Typed `Engine` over a `JsonTransport`; adds/checks the §12 envelope.                             |
| `createWorkerTransport` / `WorkerTransport` | WASM in a worker; promise-based, progress forwarding, abort ⇒ terminate + lazy reinitialization. |
| `createWasmTransport`                       | Same-thread WASM (`pkg/co_wasm.js`); tests/SSR/fallback. Not cancellable mid-call.               |
| `createTauriTransport`                      | `engine_<fn>` commands; abort ⇒ `engine_cancel(job_id)`.                                         |

## Worker protocol

Host → worker: `{ id, fn, request }` (`request` is the JSON string).
Worker → host: `{ id, type: 'result', response }`,
`{ id, type: 'progress', phase, fraction }`, or `{ id, type: 'error', message }`.
The worker entry is `src/worker.ts` (built to `dist/worker.js`, exported as
`@causaloptim2/engine/worker`). For Vite, pass the `?worker&url` import shown
above: it makes Vite process the worker's imports and emit the WASM asset,
including for production deployments under a non-root `base`. Simply passing
an unbundled URL to `dist/worker.js` does not do this. A solve emits an initial
`construct` progress event (fraction 0) before entering synchronous WASM;
intermediate progress is not available yet.

Cancellation terminates the worker, rejects the aborted call with
`AbortError` and other pending calls with `WorkerTransportError`, and the
next call creates a fresh worker. A worker `error` (e.g. a WASM trap) does
the same. `terminate()`/`dispose()` force the same state.

## WASM build (Rust side)

Run `scripts/build_wasm.sh` from the repository root to generate both the Node and
web wasm-bindgen packages. The worker/direct transports resolve the bindgen
reserved-word export as `_export`.

## Types and `src/generated.ts`

`src/generated.ts` is generated from Rust DTOs in `co-engine/src/types.rs` with
ts-rs. Run `cargo run -p co-engine --bin generate-types` from the repository root,
or add `-- --check` to detect drift.

## Tauri conventions (Rust side must match)

Command `engine_<fn>` receives `{ request }`, with `job_id` injected into
the JSON request. The response is the JSON response string. Cancellation invokes
`engine_cancel` with `{ jobId }` (Tauri command arguments use camelCase).

## Current limitations

Dominance pruning and hyperarc encoding are P2 features not yet provided by the core;
requesting either returns `E002`. A solve with no `prune` option returns the
unpruned result and warns `W301`, rather than claiming the spec's default was applied.
A bounds-only certificate request can return embedded certificates with `W401`
(unverified); constructing new or data-specific certificates needs the original model.
Browser cancellation terminates the worker. Native cancellation discards a running
result but cannot interrupt the cddlib call, which remains queued ahead of later work.

## Development

```sh
pnpm install            # from app/ (workspace root)
pnpm --filter @causaloptim2/engine typecheck
pnpm --filter @causaloptim2/engine test
pnpm --filter @causaloptim2/engine build
```

Browser integration (Node 24, Playwright Chromium, WASI SDK/GMP and the Rust
WASM prerequisites are required). From the repository root:

```sh
bash scripts/build_wasm.sh
cargo build --release -p co-cli
cd app
pnpm exec playwright install chromium  # once, if not already installed
pnpm --filter @causaloptim2/engine test:browser
```

The test runs against Vite dev and a production bundle under a non-root base.
It compares `iv_ate`'s complete solved and JSON-exported bounds to the native
CLI, then cancels a running `two_ivs` solve and verifies a fresh worker can
solve again. Set `CHROMIUM_PATH` to use an existing Chromium executable.
