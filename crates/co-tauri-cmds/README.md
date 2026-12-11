# co-tauri-cmds

Tauri 2 commands bridge the desktop shell to `co_engine::api` using the JSON
request/response contract in `spec/api.md` §12. The process-global runner uses
`NativeBackend` automatically; there is no shell-side facade adapter to install.
`install_backend` is retained for tests and embedders.

## Shell integration

Add `co-tauri-cmds = { path = "../../crates/co-tauri-cmds" }` to the shell's
Cargo.toml. Tauri permits only one invoke handler, so merge these with existing
shell commands in a single `tauri::generate_handler!`:

```rust
co_tauri_cmds::commands::engine_compile,
co_tauri_cmds::commands::engine_solve,
co_tauri_cmds::commands::engine_evaluate,
co_tauri_cmds::commands::engine_export,
co_tauri_cmds::commands::engine_explain_data,
co_tauri_cmds::commands::engine_certificates,
co_tauri_cmds::commands::engine_check,
co_tauri_cmds::commands::engine_parse,
co_tauri_cmds::commands::engine_version,
co_tauri_cmds::commands::engine_cancel,
```

Invoke an engine command with `{ request: JSON.stringify(payload) }`. For
cancellation, the frontend must assign a unique `job_id` in the request and
invoke `engine_cancel` with `{ jobId }`. The transport in
`app/packages/engine/src/tauriTransport.ts` implements this.

## Cancellation, timeout, and progress

The dedicated FIFO worker serializes engine calls. Canceling a queued job removes
it before execution. Canceling a running job immediately responds with diagnostic
`T001`, but **does not interrupt the computation**: its result is discarded and
later jobs remain queued until it finishes. Timeout (`T002`) behaves similarly,
with the deadline measured from submission, including time spent queued. A true
mid-cddlib abort needs process isolation; killing an in-process thread is unsafe.
Duplicate active job IDs return `T004`, and a backend panic returns `T005`.

A positive integer `timeout_ms` is accepted at the top level or inside `options`.
For solve/certificates, the runner owns the deadline and the native adapter removes
that one field before calling the facade, which cannot enforce timeouts itself.
Invalid or duplicate fields remain for facade validation. Other request fields
are unchanged. Unrecognized or nonpositive timeout values do not set a runner
deadline. No genuine progress callback exists; no progress events are fabricated.

## Tests

`cargo test -p co-tauri-cmds` covers native facade dispatch, real compile/solve,
queued/running cancellation and timeout, panic recovery, and duplicate IDs. The
crate depends on Tauri and requires the shell's GTK/WebKitGTK system packages.
