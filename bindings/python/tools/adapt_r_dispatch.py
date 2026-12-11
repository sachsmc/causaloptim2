#!/usr/bin/env python3
"""Adapt the R binding's Rust dispatch (lib.rs + inspection.rs) for PyO3.

The R crate is the reference: one JSON-in/JSON-out dispatch. The Python crate
keeps the same operations and adds covariate ops (condition/average/evaluate_any).

Input (read-only): bindings/r/causaloptim2/src/rust/src/{lib,inspection}.rs
Output:              bindings/python/src/{lib,inspection}.rs

A rerun plus `rustfmt bindings/python/src/lib.rs` (the crate is not a member of
the root Cargo workspace, so `cargo fmt -p` does not apply) must reproduce the
committed `src/lib.rs`; the R source may have drifted, in which case the diff
is the drift to review, not a silent overwrite.
"""
import pathlib, sys

python_root = pathlib.Path(__file__).resolve().parents[1]
repo_root = python_root.parents[1]
r_dir = repo_root / "bindings" / "r" / "causaloptim2" / "src" / "rust" / "src"
out_dir = python_root / "src"
r_lib = (r_dir / "lib.rs").read_text()
r_ins = (r_dir / "inspection.rs").read_text()

src = r_lib
# --- header / imports ---
src = src.replace(
    "//! R glue for causaloptim2: one JSON-in/JSON-out entry point (`co_api`) that mirrors the\n//! engine API of `spec/api.md` §12.",
    "//! Python glue for causaloptim2: one JSON-in/JSON-out entry point (`co_api`) that mirrors the\n//! engine API of `spec/api.md` §12 (the R binding's dispatch, adapted for PyO3).",
)
src = src.replace(
    "use extendr_api::prelude::*;\n",
    "use pyo3::prelude::*;\n",
)
src = src.replace(
    "use co_bounds::eval::{distributions_from_json, evaluate, evaluate_with_parameters};",
    "use co_bounds::eval::{\n    distributions_from_json, evaluate, evaluate_any, evaluate_with_parameters,\n};",
)
# covariates crate
src = src.replace(
    "use co_model::Model;\n",
    "use co_cov::{average_bounds, condition_bounds};\nuse co_model::Model;\n",
)
# --- error-handling paragraph: the R text mentions extendr/R; say Python instead ---
src = src.replace(
    "//! shape). Errors are never returned as Rust `Err`: extendr would turn them into a panic (with\n//! a `thread '<unnamed>' panicked` line on stderr) and lose the diagnostics. The R side turns\n//! `ok: false` into a `co_error` condition carrying the diagnostics data frame.",
    "//! shape). Errors are never returned as Rust `Err`: the Python layer turns `ok: false`\n//! into a `causaloptim2.EngineError` carrying the diagnostics.\n//!\n//! On Windows MSVC, lrslib is not compiled (see `bindings/python/Cargo.toml`);\n//! `backend=\"lrslib\"` is rejected with a clear error and `version` does not list it.",
)
# --- entry point: extendr -> pyo3 ---
src = src.replace("""/// The single R entry point: a JSON request in, a JSON envelope out.
///
/// @export
#[extendr]
fn co_api(request: String) -> String {""",
"""/// The single Python entry point: a JSON request in, a JSON envelope out.
#[pyfunction]
fn co_api(request: String) -> String {
    // The covariate analysis has its own envelope (spec/api.md §12); pass it through.
    if request.contains("\\"covariates\\"") {
        let probe: Value = serde_json::from_str(&request).unwrap_or(Value::Null);
        if probe["op"].as_str() == Some("covariates") {
            return co_cov::api::covariates(&request, &CddBackend);
        }
    }""")
src = src.replace("""/// The engine's bound result rendered as text (used by `print`/`format`).
///
/// @export
#[extendr]
fn co_bounds_text(bounds_json: String) -> String {""",
"""/// The engine's bound result rendered as text (used by `print`/`format`).
#[pyfunction]
fn co_bounds_text(bounds_json: String) -> String {""")
src = src.replace("""// Macro to generate exports.
// This ensures exported functions are registered with R.
// See corresponding C code in `entrypoint.c`.
extendr_module! {
    mod causaloptim2;
    fn co_api;
    fn co_bounds_text;
}""",
"""#[pymodule]
fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(co_api, m)?)?;
    m.add_function(wrap_pyfunction!(co_bounds_text, m)?)?;
    Ok(())
}""")
# R-specific doc attributes in comments are harmless; strip @export lines
src = "\n".join(l for l in src.splitlines() if "@export" not in l and "@param" not in l and "@return" not in l)

# --- op_evaluate: fall back to AnyBoundResult for averaged bounds ---
old_eval = """fn op_evaluate(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let b = parse_bounds(&req["bounds"])?;
    let exact = req["exact"].as_bool().unwrap_or(false);
    let dists =
        distributions_from_json(&b, &req["data"]).map_err(|e| vec![err_value("E001", e)])?;
    let mut rows = Vec::with_capacity(dists.len());
    for p in &dists {
        let row = evaluate(&b, p).map_err(|e| vec![err_value("E002", e)])?;"""
new_eval = """fn op_evaluate(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let exact = req["exact"].as_bool().unwrap_or(false);
    // Covariate-averaged results (schema 1.1) evaluate per stratum.
    if parse_bounds(&req["bounds"]).is_err() {
        let text = match &req["bounds"] {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        if let Ok(any) = BoundResult::from_json_any(&text) {
            let dists = distributions_from_json(&any, &req["data"])
                .map_err(|e| vec![err_value("E001", e)])?;
            let mut rows = Vec::with_capacity(dists.len());
            for p in &dists {
                let row = evaluate_any(&any, p).map_err(|e| vec![err_value("E002", e)])?;
                let mut v = row.to_json(exact);
                if let Some(o) = v.as_object_mut() {
                    o.insert("p".into(), json!(p.iter().map(|(k, q)| {
                        (k.clone(), if exact { json!(format_q(q)) } else { json!(num::to_f64(q)) })
                    }).collect::<serde_json::Map<String, Value>>()));
                }
                rows.push(v);
            }
            return Ok((json!({"rows": rows}), vec![]));
        }
    }
    let b = parse_bounds(&req["bounds"])?;
    let dists =
        distributions_from_json(&b, &req["data"]).map_err(|e| vec![err_value("E001", e)])?;
    let mut rows = Vec::with_capacity(dists.len());
    for p in &dists {
        let row = evaluate(&b, p).map_err(|e| vec![err_value("E002", e)])?;"""
assert old_eval in src
src = src.replace(old_eval, new_eval)

# --- new ops: condition / average ---
cov_ops = '''
fn op_condition_bounds(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let b = parse_bounds(&req["bounds"])?;
    let covariate = req["covariate"].as_str().unwrap_or("");
    let level = req["level"].as_u64().unwrap_or(0) as u32;
    let out = condition_bounds(&b, covariate, level)
        .map_err(|e| vec![err_value("V501", e.to_string())])?;
    serde_json::to_value(&out).map_err(|e| vec![err_value("X001", e.to_string())])
        .map(|v| (v, vec![]))
}

fn op_average_bounds(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let b = parse_bounds(&req["bounds"])?;
    let covariate = req["covariate"].as_str().unwrap_or("");
    let levels = req["levels"].as_u64().unwrap_or(0) as u32;
    let out = average_bounds(&b, covariate, levels)
        .map_err(|e| vec![err_value("V501", e.to_string())])?;
    serde_json::to_value(&out).map_err(|e| vec![err_value("X001", e.to_string())])
        .map(|v| (v, vec![]))
}

'''
src = src.replace("// ---------------------------------------------------------------------------- entry point",
                  cov_ops + "// ---------------------------------------------------------------------------- entry point")
src = src.replace('        "version" => op_version(req),',
                  '        "version" => op_version(req),\n        "condition_bounds" => op_condition_bounds(req),\n        "average_bounds" => op_average_bounds(req),')
# op_version: report the Python package instead of the R one, and MSVC has no lrslib
old_version = """fn op_version(_req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    Ok((
        json!({
            "engine_version": env!("CARGO_PKG_VERSION"),
            "schema_versions": {"cobound": "1.1.0", "bound_result": "1.2.0"},
            "backends": ["cddlib", "lrslib"],
            "api_version": "1",
            "r_package": env!("CARGO_PKG_VERSION"),
        }),
        vec![],
    ))
}"""
new_version = """fn op_version(_req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let backends: Vec<&str> = if cfg!(target_env = "msvc") {
        vec!["cddlib"]
    } else {
        vec!["cddlib", "lrslib"]
    };
    Ok((
        json!({
            "engine_version": env!("CARGO_PKG_VERSION"),
            "schema_versions": {"cobound": "1.1.0", "bound_result": "1.2.0"},
            "backends": backends,
            "api_version": "1",
            "python_package": env!("CARGO_PKG_VERSION"),
        }),
        vec![],
    ))
}"""
assert old_version in src, "op_version shape changed in the R source; review the adapt script"
src = src.replace(old_version, new_version)
# op_solve: clear error for lrslib on MSVC
old_solve = """fn op_solve(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let model = parse_model(&req["model"])?;
    let backend = AutoBackend::new(match req["options"]["backend"].as_str().unwrap_or("auto") {
        "auto" => BackendChoice::Auto,
        "cddlib" => BackendChoice::Cdd,
        "lrslib" => BackendChoice::Lrs,"""
new_solve = """fn op_solve(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let model = parse_model(&req["model"])?;
    let backend_name = req["options"]["backend"].as_str().unwrap_or("auto");
    // lrslib is not compiled for Windows MSVC (Cargo.toml gates it off); reject
    // it with a clear error instead of a generic backend failure.
    if backend_name == "lrslib" && cfg!(target_env = "msvc") {
        return Err(vec![err_value(
            "B301",
            "backend \\"lrslib\\" is not available on Windows MSVC (lrslib needs POSIX headers); use \\"cddlib\\" or \\"auto\\"",
        )]);
    }
    let backend = AutoBackend::new(match backend_name {
        "auto" => BackendChoice::Auto,
        "cddlib" => BackendChoice::Cdd,
        "lrslib" => BackendChoice::Lrs,"""
assert old_solve in src, "op_solve shape changed in the R source; review the adapt script"
src = src.replace(old_solve, new_solve)

out_dir.mkdir(exist_ok=True)
(out_dir / "lib.rs").write_text(src)
(out_dir / "inspection.rs").write_text(r_ins)
print("wrote", out_dir / "lib.rs", len(src.splitlines()), "lines")
print("read from", r_dir)
