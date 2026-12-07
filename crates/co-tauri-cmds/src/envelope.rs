//! The §12 envelope (`spec/api.md` §12) and request-field extraction.
//!
//! Responses: `{"api_version": "1", "ok": true, "result": …, "diagnostics": […]}` or
//! `{"api_version": "1", "ok": false, "diagnostics": […]}`. This crate only
//! *synthesises* envelopes for transport-level outcomes it owns (cancelled, timed
//! out, duplicate job, backend unavailable/panicked). Engine responses from the
//! facade pass through byte-for-byte — this crate never parses `result` and never
//! re-serialises the request.

use std::time::Duration;

use serde::Serialize;

/// One §12 diagnostic.
#[derive(Clone, Debug, Serialize)]
pub struct Diagnostic {
    /// Engine/transport code (`Q###`, `M###`, `L2##`, `B3##`, `C401`, or `T###` here).
    pub code: String,
    /// `error` | `warning` | `info`.
    pub severity: String,
    /// Human-readable message.
    pub message: String,
    /// UTF-16 code-unit offsets into the string at `path`, or `null`.
    pub span: Option<Span>,
    /// JSON pointer into the project, or `null`.
    pub path: Option<String>,
    /// Suggested fix, or `null`.
    pub fix: Option<String>,
    /// Lean theorem name, or `null`.
    pub theorem: Option<String>,
}

/// UTF-16 code-unit offsets into the string at the diagnostic's JSON-pointer `path`.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Span {
    /// Inclusive start offset.
    pub start: usize,
    /// Exclusive end offset.
    pub end: usize,
}

/// Build a §12 failure envelope: `{"api_version": "1", "ok": false, "diagnostics": […]}`.
///
/// `code` is one of the crate-level `CODE_*` constants; `message` should name the
/// operation and, for job outcomes, the `job_id`.
pub fn error_envelope(code: &str, message: impl Into<String>) -> String {
    error_envelope_with_fix(code, message, None)
}

/// As [`error_envelope`], with an optional `fix` hint.
pub fn error_envelope_with_fix(
    code: &str,
    message: impl Into<String>,
    fix: Option<&str>,
) -> String {
    let body = serde_json::json!({
        "api_version": "1",
        "ok": false,
        "diagnostics": [{
            "code": code,
            "severity": "error",
            "message": message.into(),
            "span": null,
            "path": null,
            "fix": fix,
            "theorem": null,
        }],
    });
    // serde_json::Value serialisation of this fixed shape cannot fail.
    serde_json::to_string(&body).expect("static envelope shape serialises")
}

/// Extract `"job_id"` from a §12 request string.
///
/// Returns `None` if the request is not valid JSON, has no `job_id`, or it is not a
/// non-empty string (the runner then generates one — see [`crate::runner`]). The
/// request itself is never modified; the facade receives the original string.
pub fn extract_job_id(request: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(request).ok()?;
    match v.get("job_id") {
        Some(serde_json::Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

/// Extract the timeout from a §12 request string: `options.timeout_ms` if present,
/// else top-level `timeout_ms` (`spec/api.md` §12: `solve`/`certificates` accept
/// `"timeout_ms"` under `options`; the general long-running-call rule places it in
/// the request). Values that are not positive integers are ignored (`None` = no
/// deadline). This mirrors the node-side `SolveOptions.timeout_ms` type
/// (`app/src/engine/types.ts`).
pub fn extract_timeout_ms(request: &str) -> Option<Duration> {
    let v: serde_json::Value = serde_json::from_str(request).ok()?;
    let candidate = v
        .get("options")
        .and_then(|o| o.get("timeout_ms"))
        .or_else(|| v.get("timeout_ms"))?;
    let ms = candidate.as_u64()?;
    if ms == 0 {
        return None;
    }
    Some(Duration::from_millis(ms))
}

/// The §12 cancelled envelope (`T001`) for `job_id`.
pub fn cancelled_envelope(job_id: &str) -> String {
    error_envelope_with_fix(
        crate::CODE_CANCELLED,
        format!("job {job_id} was cancelled"),
        Some("Re-run the call without cancelling it, or raise timeout_ms."),
    )
}

/// The §12 timeout envelope (`T002`) for `job_id`.
pub fn timed_out_envelope(job_id: &str, timeout: Duration) -> String {
    error_envelope_with_fix(
        crate::CODE_TIMED_OUT,
        format!(
            "job {job_id} exceeded its timeout of {} ms before the engine returned",
            timeout.as_millis()
        ),
        Some("Raise timeout_ms, or reduce the problem (see compile's sizes estimate)."),
    )
}

/// The §12 duplicate-`job_id` envelope (`T004`).
pub fn duplicate_job_envelope(job_id: &str) -> String {
    error_envelope(
        crate::CODE_DUPLICATE_JOB,
        format!("a job with job_id {job_id} is already queued or running"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_shape_matches_spec_12() {
        let out = error_envelope("T001", "job job-1 was cancelled");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["api_version"], "1");
        assert_eq!(v["ok"], false);
        assert_eq!(v["diagnostics"].as_array().unwrap().len(), 1);
        let d = &v["diagnostics"][0];
        assert_eq!(d["code"], "T001");
        assert_eq!(d["severity"], "error");
        assert!(d["span"].is_null());
        assert!(d["path"].is_null());
        assert!(d["theorem"].is_null());
    }

    #[test]
    fn extracts_job_id() {
        assert_eq!(
            extract_job_id(r#"{"api_version":"1","job_id":"abc-1"}"#).as_deref(),
            Some("abc-1")
        );
        assert_eq!(extract_job_id(r#"{"api_version":"1"}"#), None);
        assert_eq!(extract_job_id(r#"{"job_id":""}"#), None);
        assert_eq!(extract_job_id(r#"{"job_id":42}"#), None);
        assert_eq!(extract_job_id("not json"), None);
    }

    #[test]
    fn extracts_timeout_ms_options_first() {
        let d = extract_timeout_ms(r#"{"api_version":"1","options":{"timeout_ms":250}}"#).unwrap();
        assert_eq!(d, Duration::from_millis(250));
        // Top-level fallback (the spec §12 general form).
        let d = extract_timeout_ms(r#"{"api_version":"1","timeout_ms":500}"#).unwrap();
        assert_eq!(d, Duration::from_millis(500));
        // Zero / invalid / absent mean "no deadline".
        assert_eq!(extract_timeout_ms(r#"{"timeout_ms":0}"#), None);
        assert_eq!(extract_timeout_ms(r#"{"timeout_ms":-1}"#), None);
        assert_eq!(extract_timeout_ms(r#"{"timeout_ms":"x"}"#), None);
        assert_eq!(extract_timeout_ms(r#"{"api_version":"1"}"#), None);
        assert_eq!(extract_timeout_ms("nope"), None);
    }
}
