//! `co-tauri-cmds`: Tauri 2 command functions for the causaloptim2 desktop shell.
//!
//! The UI talks to the engine only through JSON request/response strings
//! (`spec/api.md` §12, mirrored in `app/src/engine/types.ts`). This crate exposes
//! one `#[tauri::command]` per engine function — `engine_compile`, `engine_solve`,
//! `engine_evaluate`, `engine_export`, `engine_explain_data`, `engine_certificates`,
//! `engine_check`, `engine_parse`, `engine_version` — plus `engine_cancel(job_id)`.
//! Every engine command takes the whole §12 request as one `request: String` argument
//! and returns the facade's response string verbatim, so the frontend's
//! `JsonTransport` (`app/src/engine/jsonEngine.ts`) works unchanged. The shell
//! wiring (dependency, single merged `invoke_handler`, frontend transport, capability
//! notes) is in `README.md` next to this crate's manifest.
//!
//! # Engine facade
//!
//! The shared native facade is `co_engine::api::{compile, solve, evaluate, export,
//! explain_data, certificates, check, parse, version}` (`(&str) -> String`). It
//! is linked directly. The default [`NativeBackend`] calls it automatically;
//! [`install_backend`] remains available for embedders and tests.
//!
//! # Cancellation and timeout semantics (read this before promising either)
//!
//! All engine calls run on **one dedicated worker thread** ([`EngineRunner`]), because
//! the native backend is already globally serialised: `co-poly` holds a single
//! process-wide mutex around every cddlib call (see `crates/co-poly/src/cdd.rs`), so
//! extra threads would only queue on that mutex. The worker additionally shields
//! Tauri's async runtime from blocking engine calls. The honest semantics, given that
//! the vendored cddlib enumeration (`cop_dd` → `dd_DDMatrix2Poly2` in
//! `crates/co-poly/csrc/shim_cdd.c`) is one synchronous C call with **no callback,
//! no abort flag and no progress hook** (the only progress signal is `dd_debug`
//! stderr printing, which cannot observe a cancellation request):
//!
//! * **Queued job** — truly cancellable. `engine_cancel(job_id)` (or an expiring
//!   `timeout_ms`) removes it from the queue before the backend ever sees it; the
//!   caller gets the cancelled/timed-out envelope immediately and no CPU is spent.
//! * **Running job** — *not* preemptible. Cancellation/timeout marks the job and
//!   returns the cancelled/timed-out envelope to the caller **promptly**, but the
//!   backend call runs to completion in the background and its result is discarded.
//!   Worse, it keeps occupying the single worker (and, inside cddlib, the global
//!   mutex), so later engine calls queue behind it until it finishes. True
//!   mid-enumeration preemption would need process isolation (child process + kill),
//!   which the in-process facade cannot provide; this crate does not claim it.
//!   In particular, never kill the worker thread: cddlib's global state would be left
//!   corrupt for every later call.
//! * **Progress** — none is emitted. The facade is `(&str) -> String` with no progress
//!   callback, so there are no genuine `construct`/`enumerate`/`prune` fractions to
//!   report; the frontend should show indeterminate progress from submit to completion
//!   rather than fabricated phases.
//! * **Request fields** — each request may carry `"job_id"` (string; the frontend
//!   must supply one to be able to cancel, see README) and `"timeout_ms"` (either
//!   top-level or under `"options"`; non-positive/invalid values are ignored). If no
//!   `job_id` is present one is generated (`job-N`). For solve/certificates the
//!   native backend removes the runner-owned timeout before calling the facade;
//!   other fields are preserved. The deadline is measured from submit, so queue
//!   wait counts against `timeout_ms`.
//!
//! Diagnostic codes synthesised by this crate (transport-level, `T###`; engine codes
//! `Q/M/L/B/C` pass through untouched from the facade): `T001` cancelled, `T002`
//! timed out, `T003` engine facade not linked, `T004` duplicate active `job_id`,
//! `T005` engine backend panicked (caught; the worker survives).
//!
//! # Layout
//!
//! * [`backend`] — [`EngineBackend`], [`UnavailableBackend`], [`FnBackend`],
//!   [`FacadeBackend`], [`EngineFn`].
//! * [`envelope`] — §12 envelope synthesis and `job_id`/`timeout_ms` extraction.
//! * [`runner`] — [`EngineRunner`]: queue, worker thread, registry, submit/cancel.
//! * [`commands`] — the `#[tauri::command]` functions, [`install_backend`], and
//!   [`run_engine_call`] / [`cancel_job`] (the testable core the commands delegate to).

#![warn(missing_docs)]

pub mod backend;
pub mod commands;
pub mod envelope;
pub mod runner;

pub use backend::{
    boxed, EngineBackend, EngineFn, FacadeBackend, FnBackend, NativeBackend, UnavailableBackend,
};
pub use commands::{cancel_job, install_backend, run_engine_call};
pub use envelope::{error_envelope, extract_job_id, extract_timeout_ms};
pub use runner::{EngineRunner, JobOutcome};

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-tauri-cmds";

/// Diagnostic code: the job was cancelled via `engine_cancel(job_id)`.
pub const CODE_CANCELLED: &str = "T001";
/// Diagnostic code: the job's `timeout_ms` elapsed before the backend returned.
pub const CODE_TIMED_OUT: &str = "T002";
/// Diagnostic code: the engine facade is not linked (`UnavailableBackend`).
pub const CODE_ENGINE_UNAVAILABLE: &str = "T003";
/// Diagnostic code: a job with the same `job_id` is already queued/running.
pub const CODE_DUPLICATE_JOB: &str = "T004";
/// Diagnostic code: the engine backend panicked (caught; worker survives).
pub const CODE_BACKEND_PANICKED: &str = "T005";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }
}
