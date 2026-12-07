#!/usr/bin/env python3
"""Adapt the R binding's Rust dispatch (lib.rs + inspection.rs) for PyO3.

The R crate is the reference: one JSON-in/JSON-out dispatch. The Python crate
keeps the same operations and adds covariate ops (condition/average/evaluate_any).
"""
import pathlib, re, sys

root = pathlib.Path(__file__).parent
r_lib = pathlib.Path("/tmp/r_lib.rs").read_text()
r_ins = pathlib.Path("/tmp/r_inspection.rs").read_text()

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
# op_version: report the Python package instead of the R one
src = src.replace('"r_package": env!("CARGO_PKG_VERSION"),', '"python_package": env!("CARGO_PKG_VERSION"),')

(root / "src").mkdir(exist_ok=True)
(root / "src" / "lib.rs").write_text(src)
(root / "src" / "inspection.rs").write_text(r_ins)
print("wrote", root / "src" / "lib.rs", len(src.splitlines()), "lines")
