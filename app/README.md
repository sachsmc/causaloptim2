# app/

The causaloptim2 UI: one React + TypeScript code base that ships as a WASM web app and as a Tauri 2 desktop app (decision D1). The shipped app bundles cddlib and is therefore GPL-2.0-or-later (see `../LICENSING.md`).

Card A1 delivered the scaffold described here. Cards A2 (graph editor), A3 (query and constraint editor), A4 (model-used and sharpness view) and A5 (explain views) fill in the panes; B2 swaps the mock engine for the real one.

## Commands

Node 24 and pnpm are required. On the development machine prepend `/home/micsac/.nvm/versions/node/v24.13.0/bin` to `PATH`; Tauri also needs `~/bin` (cargo) on `PATH`.

| Command                                           | What it does                                                                                                       |
| ------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `pnpm -C app install`                             | install the workspace                                                                                              |
| `pnpm -C app dev`                                 | Vite dev server on `localhost:5173`                                                                                |
| `pnpm -C app build`                               | typecheck, then production web bundle in `app/dist`                                                                |
| `pnpm -C app lint` / `format:check` / `typecheck` | ESLint (incl. jsx-a11y), Prettier, `tsc --noEmit`                                                                  |
| `pnpm -C app test`                                | Vitest unit and component tests (jsdom)                                                                            |
| `pnpm -C app e2e`                                 | Playwright on the web build (builds and serves it itself; first run needs `pnpm exec playwright install chromium`) |
| `pnpm -C app e2e:screenshots`                     | regenerate `spec/reports/app/*.png`                                                                                |
| `pnpm -C app tauri build --debug`                 | desktop shell (Linux: `.deb` in `src-tauri/target/debug/bundle/deb`)                                               |
| `pnpm -C app tauri dev`                           | desktop shell against the dev server                                                                               |

## Layout of `src/`

Every feature has its own directory, so cards touch different files.

| Directory         | Contents                                                                                                                                      | Later work          |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------------------------- | ------------------- |
| `engine/`         | `types.ts` (the API of `spec/api.md` §12), `jsonEngine.ts` (JSON transport → typed `Engine`), `index.ts` (`getEngine` / `setEngine`), `mock/` | B2 replaces `mock/` |
| `model/`          | `.cobound` and bound-result TypeScript types, structural checks (README §5), exact rationals                                                  | all                 |
| `project/`        | ajv validation, open/save (`files.ts`: web and Tauri), recent projects, Zustand store                                                         | A1                  |
| `analysis/`       | live `compile` and cancellable `solve` state shared by the panes                                                                              | A4                  |
| `graph/`          | React Flow drawing (read-only; `layout.ts` turns a model into nodes and edges)                                                                | A2                  |
| `query/`          | CodeMirror 6 wrapper and the query pane                                                                                                       | A3                  |
| `constraints/`    | constraints, parameters, model-check summary                                                                                                  | A3, A4              |
| `results/`        | bounds with KaTeX, Solve/Cancel, `formatTerm.ts`                                                                                              | A4                  |
| `explain/`        | explain drawer (`explain_data`)                                                                                                               | A5                  |
| `layout/`         | `Pane`, `Toolbar`, `Menu`, dialogs, `DiagnosticList`                                                                                          | shared              |
| `theme/`, `a11y/` | light/dark tokens (`index.css`) and the keyboard shortcuts                                                                                    | shared              |

## Engine and the mock

The UI calls the engine only through the `Engine` interface (`src/engine/types.ts`). `getEngine()` returns the mock today. To switch to B2:

```ts
// src/engine/index.ts (or at startup)
import { createJsonEngine } from './jsonEngine';
setEngine(createJsonEngine('wasm', transport)); // transport: (fn, requestJson, opts) => Promise<responseJson>
```

`JsonTransport` is one JSON string in, one out: the same payloads as the WASM exports and the Tauri `engine_*` commands, and the same envelope (`api_version`, `ok`, `result`, `diagnostics`). Progress goes to `opts.onProgress`; aborting `opts.signal` cancels.

The mock (`src/engine/mock/`) reads `spec/examples/*.cobound` and `balke-pearl.bound.json` at build time.

- Real work: `version`, `check` (structural checks with JSON-pointer paths), `parse` (bracket and name checks with UTF-16 spans), `evaluate` (exact rational arithmetic on any bound result, from probabilities, counts or rows), and `export` of latex, markdown, text and json.
- Canned: `compile`, `solve` and `explain_data` answer only for the Balke–Pearl example (the one example with a full result in spec v1). Other models get a diagnostic with code `X902`, and `compile` returns clearly labelled estimates (`X901`). Diagnostics with codes `X9xx` always mean "mock".

## Project files

`project/validate.ts` validates `.cobound` text with ajv (draft 2020-12, ajv-formats) against `spec/cobound.schema.json`, then runs the structural checks of `spec/README.md` §5 (`model/checks.ts`). Newer minor versions are rejected with an upgrade message. Parsing of `query` and `constraints` is the engine's job (`parse`, `check`). Saving writes 2-space JSON plus a trailing newline and keeps `metadata`, `layout` and `extensions`.

Web: Open uses a file input; Save uses the File System Access API where it exists and a download otherwise. Recent projects (localStorage) keep a snapshot of the text. Tauri: native dialogs (`tauri-plugin-dialog`) and the commands `read_project_file` / `write_project_file` (atomic write); recent projects keep the path.

## Tauri shell

`src-tauri/` is its own Cargo workspace (resolver 3, so that dependency versions respect the pinned rustc 1.90; the npm `@tauri-apps/*` packages are pinned to the matching minor versions). `src/engine.rs` is where B2's `co-tauri-cmds` is registered (instructions in the file header). The CSP allows `'unsafe-eval'` because ajv compiles validators at run time, and `'wasm-unsafe-eval'` for the future WASM engine; precompiling the validators with ajv standalone would let the first go.

## Accessibility baseline

Landmarks (banner, main, contentinfo), five labelled regions, a skip link, `aria-pressed` and `aria-keyshortcuts` on toolbar buttons, a live status region, `role="alertdialog"` for invalid files, a text alternative for the graph drawing, and visible focus rings. Shortcuts: Ctrl/Cmd+O open, Ctrl/Cmd+S save, Ctrl/Cmd+Shift+S save as, Alt+1..5 focus the panes (Alt+5 opens the explain drawer), Esc closes it. Playwright runs axe-core in both themes and fails on serious or critical violations.
