//! The engine-function set of `spec/api.md` §12 and the backend through which the
//! commands reach the native facade.
//!
//! The facade functions are `co_engine::api::{compile, solve, evaluate, export,
//! explain_data, certificates, check, parse, version}`, each `(&str) -> String`.
//! The default backend dispatches directly to the linked facade. The trait also
//! permits isolated runner tests and embedders to inject an alternative backend.

use std::sync::Arc;

use crate::envelope::error_envelope;
use crate::{CODE_BACKEND_PANICKED, CODE_ENGINE_UNAVAILABLE};

/// One engine function of `spec/api.md` §12 (`app/src/engine/types.ts` `EngineFn`).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum EngineFn {
    /// `compile` — never enumerates vertices (cheap, runs on every edit).
    Compile,
    /// `solve` — long-running (enumeration); the main cancellation/timeout case.
    Solve,
    /// `evaluate` — bounds on data.
    Evaluate,
    /// Evaluate a single parameter point.
    EvaluateWithParameters,
    /// Evaluate an ordered grid of parameter points.
    EvaluateParameterGrid,
    /// `export` — bounds as text/code, or LP files.
    Export,
    /// `explain_data` — intermediates (may enumerate for `dual_vertices`).
    ExplainData,
    /// `certificates` — long-running (enumeration + certification).
    Certificates,
    /// `covariates` — covariate bounds and audits.
    Covariates,
    /// `check` — graph/condition diagnostics only, no query.
    Check,
    /// `parse` — query/constraint parsing only.
    Parse,
    /// `version` — engine/schema versions and backends.
    Version,
}

impl EngineFn {
    /// All engine functions, in `spec/api.md` §12 table order.
    pub const ALL: [EngineFn; 12] = [
        EngineFn::Compile,
        EngineFn::Solve,
        EngineFn::Evaluate,
        EngineFn::EvaluateWithParameters,
        EngineFn::EvaluateParameterGrid,
        EngineFn::Export,
        EngineFn::ExplainData,
        EngineFn::Certificates,
        EngineFn::Covariates,
        EngineFn::Check,
        EngineFn::Parse,
        EngineFn::Version,
    ];

    /// The `EngineFn` name as it appears in the JSON transport
    /// (`JsonTransport(fn, ...)` in `app/src/engine/types.ts`).
    pub fn name(self) -> &'static str {
        match self {
            EngineFn::Compile => "compile",
            EngineFn::Solve => "solve",
            EngineFn::Evaluate => "evaluate",
            EngineFn::EvaluateWithParameters => "evaluate_with_parameters",
            EngineFn::EvaluateParameterGrid => "evaluate_parameter_grid",
            EngineFn::Export => "export",
            EngineFn::ExplainData => "explain_data",
            EngineFn::Certificates => "certificates",
            EngineFn::Covariates => "covariates",
            EngineFn::Check => "check",
            EngineFn::Parse => "parse",
            EngineFn::Version => "version",
        }
    }

    /// The Tauri command name that serves this function (cf. `app/src-tauri/src/engine.rs`).
    pub fn command(self) -> &'static str {
        match self {
            EngineFn::Compile => "engine_compile",
            EngineFn::Solve => "engine_solve",
            EngineFn::Evaluate => "engine_evaluate",
            EngineFn::EvaluateWithParameters => "engine_evaluate_with_parameters",
            EngineFn::EvaluateParameterGrid => "engine_evaluate_parameter_grid",
            EngineFn::Export => "engine_export",
            EngineFn::ExplainData => "engine_explain_data",
            EngineFn::Certificates => "engine_certificates",
            EngineFn::Covariates => "engine_covariates",
            EngineFn::Check => "engine_check",
            EngineFn::Parse => "engine_parse",
            EngineFn::Version => "engine_version",
        }
    }

    /// Inverse of [`EngineFn::command`]: the Tauri command name for a JSON-transport
    /// function name, or `None` if `name` is not an engine function.
    pub fn command_for_name(name: &str) -> Option<&'static str> {
        EngineFn::ALL
            .iter()
            .find(|f| f.name() == name)
            .map(|f| f.command())
    }
}

/// The native engine, behind a trait object.
///
/// Implementations must be safe to call from the single [`crate::runner::EngineRunner`]
/// worker thread only; they are never called concurrently by this crate (calls are
/// serialised, matching cddlib's global mutex — see the crate docs). The native
/// backend strips only a timeout owned by the runner before calling the facade.
/// Facade response strings are returned unchanged.
pub trait EngineBackend: Send + Sync {
    /// Run one engine function on one §12 request string, returning the §12 response string.
    fn call(&self, f: EngineFn, request: &str) -> String;
}

/// Production backend, dispatching every operation to the shared Rust facade.
#[derive(Clone, Copy, Debug, Default)]
pub struct NativeBackend;

impl EngineBackend for NativeBackend {
    fn call(&self, f: EngineFn, request: &str) -> String {
        // The runner enforces valid timeouts around the synchronous call. The
        // facade cannot enforce one itself and rejects this option, so remove
        // exactly one positive timeout that the runner has already accepted.
        // Keep malformed/duplicate fields intact for facade validation.
        let normalized = if matches!(f, EngineFn::Solve | EngineFn::Certificates) {
            runner_timeout_removed(request)
        } else {
            None
        };
        let request = normalized.as_deref().unwrap_or(request);
        match f {
            EngineFn::Compile => co_engine::api::compile(request),
            EngineFn::Solve => co_engine::api::solve(request),
            EngineFn::Evaluate => co_engine::api::evaluate(request),
            EngineFn::EvaluateWithParameters => co_engine::api::evaluate_with_parameters(request),
            EngineFn::EvaluateParameterGrid => co_engine::api::evaluate_parameter_grid(request),
            EngineFn::Export => co_engine::api::export(request),
            EngineFn::ExplainData => co_engine::api::explain_data(request),
            EngineFn::Certificates => co_engine::api::certificates(request),
            EngineFn::Covariates => co_engine::api::covariates(request),
            EngineFn::Check => co_engine::api::check(request),
            EngineFn::Parse => co_engine::api::parse(request),
            EngineFn::Version => co_engine::api::version(request),
        }
    }
}

fn runner_timeout_removed(request: &str) -> Option<String> {
    let mut value: serde_json::Value = serde_json::from_str(request).ok()?;
    let top = value.get("timeout_ms").is_some();
    let nested = value
        .get("options")
        .and_then(|v| v.get("timeout_ms"))
        .is_some();
    if top == nested || crate::extract_timeout_ms(request).is_none() {
        return None;
    }
    if top {
        value.as_object_mut()?.remove("timeout_ms");
    } else {
        value
            .get_mut("options")?
            .as_object_mut()?
            .remove("timeout_ms");
    }
    serde_json::to_string(&value).ok()
}

/// A backend that explicitly returns an unavailable diagnostic.
///
/// Every call returns a §12 envelope with `ok: false` and diagnostic `T003`.
#[derive(Clone, Copy, Debug, Default)]
pub struct UnavailableBackend;

impl EngineBackend for UnavailableBackend {
    fn call(&self, f: EngineFn, request: &str) -> String {
        let _ = request;
        error_envelope(
            CODE_ENGINE_UNAVAILABLE,
            format!(
                "{}: the native engine facade (co_engine::api) is not linked into this build; \
                 the frontend should keep using the mock engine. See crates/co-tauri-cmds/README.md \
                 (\"Registering in the shell\").",
                f.name()
            ),
        )
    }
}

/// A backend wrapping any `Fn(EngineFn, &str) -> String`.
///
/// Used by tests and embedders.
pub struct FnBackend<F> {
    f: F,
}

impl<F> FnBackend<F> {
    /// Wrap `f`.
    pub fn new(f: F) -> Self {
        Self { f }
    }
}

impl<F> EngineBackend for FnBackend<F>
where
    F: Fn(EngineFn, &str) -> String + Send + Sync,
{
    fn call(&self, f: EngineFn, request: &str) -> String {
        (self.f)(f, request)
    }
}

/// The production backend shape: a plain function pointer dispatching to the facade.
///
/// An injectable function-pointer backend retained for embedders.
pub struct FacadeBackend {
    call: fn(EngineFn, &str) -> String,
}

impl FacadeBackend {
    /// Build from a dispatch function. The function must pass `request` unchanged to
    /// the matching `co_engine::api::*` function and return its result unchanged.
    pub fn new(call: fn(EngineFn, &str) -> String) -> Self {
        Self { call }
    }
}

impl EngineBackend for FacadeBackend {
    fn call(&self, f: EngineFn, request: &str) -> String {
        let call = self.call;
        // A panicking facade must not kill the engine worker thread (that would hang
        // every later call). Catch, report as T005, and let the worker continue.
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(f, request))) {
            Ok(out) => out,
            Err(_) => error_envelope(
                CODE_BACKEND_PANICKED,
                format!(
                    "{}: the engine backend panicked; the call was aborted",
                    f.name()
                ),
            ),
        }
    }
}

/// Convenience constructor: an `Arc<dyn EngineBackend>` from any backend.
pub fn boxed<B: EngineBackend + 'static>(b: B) -> Arc<dyn EngineBackend> {
    Arc::new(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_names_are_the_shell_contract() {
        // app/src-tauri/src/engine.rs lists these exact command names.
        assert_eq!(EngineFn::Solve.command(), "engine_solve");
        assert_eq!(EngineFn::ExplainData.command(), "engine_explain_data");
        assert_eq!(EngineFn::command_for_name("parse"), Some("engine_parse"));
        assert_eq!(EngineFn::command_for_name("nope"), None);
        assert_eq!(EngineFn::ALL.len(), 12);
        assert_eq!(
            EngineFn::command_for_name("covariates"),
            Some("engine_covariates")
        );
    }

    #[test]
    fn runner_only_strips_one_valid_timeout() {
        let v: serde_json::Value = serde_json::from_str(
            &runner_timeout_removed(
                r#"{"api_version":"1","job_id":"x","options":{"timeout_ms":25,"prune":false}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            v,
            serde_json::json!({"api_version":"1","job_id":"x","options":{"prune":false}})
        );
        assert!(runner_timeout_removed(r#"{"timeout_ms":0}"#).is_none());
        assert!(runner_timeout_removed(r#"{"timeout_ms":"bad"}"#).is_none());
        assert!(runner_timeout_removed(r#"{"timeout_ms":1,"options":{"timeout_ms":2}}"#).is_none());
    }

    #[test]
    fn unavailable_backend_returns_t003_envelope() {
        let out = UnavailableBackend.call(EngineFn::Version, r#"{"api_version":"1"}"#);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["api_version"], "1");
        assert_eq!(v["ok"], false);
        assert_eq!(v["diagnostics"][0]["code"], CODE_ENGINE_UNAVAILABLE);
    }

    #[test]
    fn facade_backend_passes_request_and_returns_verbatim() {
        fn dispatch(f: EngineFn, req: &str) -> String {
            format!("{}:{}", f.name(), req)
        }
        let b = FacadeBackend::new(dispatch);
        assert_eq!(b.call(EngineFn::Check, "REQ"), "check:REQ");
    }

    #[test]
    fn facade_backend_catches_panics() {
        fn boom(_f: EngineFn, _req: &str) -> String {
            panic!("boom");
        }
        let b = FacadeBackend::new(boom);
        let out = b.call(EngineFn::Solve, "{}");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["diagnostics"][0]["code"], CODE_BACKEND_PANICKED);
    }
}
