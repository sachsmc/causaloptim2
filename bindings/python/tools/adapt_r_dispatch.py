#!/usr/bin/env python3
"""Adapt the R binding's Rust dispatch (lib.rs + inspection.rs) for PyO3.

The R crate is the reference: one JSON-in/JSON-out dispatch. The Python crate
keeps the same operations (the covariate ops live in the R source; the covariate crate is a
dependency of both bindings).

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
fn co_api(request: String) -> String {""")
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

# op_version: report the Python package instead of the R one, and MSVC has no lrslib
old_version = """fn op_version(_req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    Ok((
        json!({
            "engine_version": env!("CARGO_PKG_VERSION"),
            "schema_versions": {"cobound": "1.2.0", "bound_result": "1.4.0"},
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
            "schema_versions": {"cobound": "1.2.0", "bound_result": "1.4.0"},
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
