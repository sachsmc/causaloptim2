//! The `#[tauri::command]` functions and the process-global runner they share.
//!
//! Each engine command is a thin async wrapper over [`run_engine_call`]: extract
//! `job_id`/`timeout_ms` from the request, submit to the global [`EngineRunner`],
//! and await the reply — raced against `timeout_ms` when present. The response
//! string (facade output, or a synthesised `T001`/`T002`/`T004` envelope) is returned
//! verbatim, matching the frontend's `JsonTransport` contract
//! (`app/src/engine/jsonEngine.ts` parses the raw string).
//!
//! JS invocation (Tauri 2 converts Rust `snake_case` params to `camelCase` args):
//!
//! ```ts
//! import { invoke } from "@tauri-apps/api/core";
//! const raw: string = await invoke<string>("engine_solve", { request });
//! ```
//!
//! and for cancellation (the frontend must put `job_id` in the request itself —
//! `createJsonEngine` does not add one; see `README.md`):
//!
//! ```ts
//! await invoke<boolean>("engine_cancel", { jobId });
//! ```
//!
//! Commands must be called from an async runtime (Tauri's, in production; tests use
//! `tauri::async_runtime::block_on`): the timeout race uses `tokio::time`.

use std::sync::{Arc, OnceLock};

use crate::backend::{EngineBackend, NativeBackend};
use crate::envelope::{extract_job_id, extract_timeout_ms};
use crate::runner::EngineRunner;
use crate::EngineFn;

/// The process-global runner (one worker thread for the whole shell process).
fn global_runner() -> EngineRunner {
    static RUNNER: OnceLock<EngineRunner> = OnceLock::new();
    RUNNER
        .get_or_init(|| EngineRunner::new(Arc::new(NativeBackend)))
        .clone()
}

/// Override the default native backend, e.g. for an embedder or a test.
pub fn install_backend(backend: Arc<dyn EngineBackend>) {
    global_runner().set_backend(backend);
}

/// Run one engine call on the global runner and return the §12 response string.
///
/// This is the testable core behind every `engine_*` command; it must be called from
/// an async runtime. Semantics (see crate docs for the full rationale):
///
/// * `job_id` / `timeout_ms` are read from the request. NativeBackend strips
///   runner-owned timeouts before invoking the facade, which cannot enforce them.
/// * A duplicate active `job_id` returns the `T004` envelope immediately.
/// * If `timeout_ms` fires while the job is queued, the job is cancelled (removed)
///   and `T002` is returned immediately. If it fires while the job is running, `T002`
///   is returned immediately but the backend call runs to completion in the
///   background with its result discarded (no in-process preemption exists).
/// * If the reply arrives first, it is returned verbatim (or `T001` when cancelled).
pub async fn run_engine_call(f: EngineFn, request: String) -> String {
    run_engine_call_on(&global_runner(), f, request).await
}

/// [`run_engine_call`] on an explicit runner (tests use this with local runners).
pub async fn run_engine_call_on(runner: &EngineRunner, f: EngineFn, request: String) -> String {
    let timeout = extract_timeout_ms(&request);
    let job_id = extract_job_id(&request);
    let (id, rx, token) = match runner.submit_with_token(f, request, job_id, timeout) {
        Ok(pair) => pair,
        Err(duplicate_envelope) => return duplicate_envelope,
    };
    match timeout {
        Some(d) => match tokio::time::timeout(d, rx).await {
            Ok(Ok(outcome)) => outcome.into_response(&id, timeout),
            Ok(Err(_)) => {
                // The sender vanished without an outcome (should not happen; the
                // worker always delivers). Report as cancelled rather than hanging.
                crate::envelope::cancelled_envelope(&id)
            }
            Err(_) => {
                // Deadline elapsed. Cancel the job: if queued it is removed and its
                // reply send goes nowhere (receiver dropped); if running the flag
                // makes the worker discard the late result. Either way the caller
                // gets T002 now, and the backend (if running) finishes in the
                // background — documented, not preempted.
                let _ = runner.cancel_matching(&id, Some(token));
                crate::envelope::timed_out_envelope(&id, d)
            }
        },
        None => match rx.await {
            Ok(outcome) => outcome.into_response(&id, None),
            Err(_) => crate::envelope::cancelled_envelope(&id),
        },
    }
}

/// Cancel the global-runner job `job_id` (the body of `engine_cancel`).
///
/// Returns `true` if an active job was found (queued: removed immediately; running:
/// marked, result discarded on completion — see [`EngineRunner::cancel`]).
pub fn cancel_job(job_id: &str) -> bool {
    global_runner().cancel(job_id)
}

/// `engine_compile` — §12 `compile` (never enumerates; runs on every edit).
#[tauri::command]
pub async fn engine_compile(request: String) -> String {
    run_engine_call(EngineFn::Compile, request).await
}

/// `engine_solve` — §12 `solve` (long-running; honours `timeout_ms`, cancellable).
#[tauri::command]
pub async fn engine_solve(request: String) -> String {
    run_engine_call(EngineFn::Solve, request).await
}

/// `engine_evaluate` — §12 `evaluate`.
#[tauri::command]
pub async fn engine_evaluate(request: String) -> String {
    run_engine_call(EngineFn::Evaluate, request).await
}

/// `engine_evaluate_with_parameters` — evaluate one parameter point.
#[tauri::command]
pub async fn engine_evaluate_with_parameters(request: String) -> String {
    run_engine_call(EngineFn::EvaluateWithParameters, request).await
}

/// `engine_evaluate_parameter_grid` — evaluate an ordered grid.
#[tauri::command]
pub async fn engine_evaluate_parameter_grid(request: String) -> String {
    run_engine_call(EngineFn::EvaluateParameterGrid, request).await
}

/// `engine_export` — §12 `export`.
#[tauri::command]
pub async fn engine_export(request: String) -> String {
    run_engine_call(EngineFn::Export, request).await
}

/// `engine_explain_data` — §12 `explain_data`.
#[tauri::command]
pub async fn engine_explain_data(request: String) -> String {
    run_engine_call(EngineFn::ExplainData, request).await
}

/// `engine_certificates` — §12 `certificates` (long-running; honours `timeout_ms`).
#[tauri::command]
pub async fn engine_certificates(request: String) -> String {
    run_engine_call(EngineFn::Certificates, request).await
}

/// `engine_covariates` — §12 covariate bounds and audits.
#[tauri::command]
pub async fn engine_covariates(request: String) -> String {
    run_engine_call(EngineFn::Covariates, request).await
}

/// `engine_check` — §12 `check`.
#[tauri::command]
pub async fn engine_check(request: String) -> String {
    run_engine_call(EngineFn::Check, request).await
}

/// `engine_parse` — §12 `parse`.
#[tauri::command]
pub async fn engine_parse(request: String) -> String {
    run_engine_call(EngineFn::Parse, request).await
}

/// `engine_version` — §12 `version`.
#[tauri::command]
pub async fn engine_version(request: String) -> String {
    run_engine_call(EngineFn::Version, request).await
}

/// `engine_cancel` — cancel the job `job_id` (`spec/api.md` §12: "Cancellation …
/// calls `engine_cancel(job_id)` (Tauri; each request may carry `"job_id"`)").
///
/// JS: `invoke<boolean>("engine_cancel", { jobId })`. Returns `true` if an active job
/// was found (queued: removed immediately; running: marked for discard on completion
/// — the computation itself is not interrupted, see [`EngineRunner::cancel`]).
#[tauri::command]
pub fn engine_cancel(job_id: String) -> bool {
    cancel_job(&job_id)
}
