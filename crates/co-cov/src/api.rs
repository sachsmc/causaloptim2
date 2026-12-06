//! The engine call `covariates` (JSON in, JSON out; `spec/api.md` §12 envelope), for the
//! WASM/Tauri layer (card B2) and the app's covariate workflow (card V3).
//!
//! Request:
//!
//! ```json
//! {"api_version": "1",
//!  "model": {….cobound…},          // the S-augmented model (role placed) or the base (ancillary)
//!  "base": {….cobound…},           // optional: the base model (role placed)
//!  "covariate": "S",
//!  "levels": 2,                    // required for role ancillary
//!  "data": {"counts": {"variables": [...], "rows": [[...levels, count], ...]}},  // optional
//!  "samples": 200, "seed": 1,      // audit draws (role placed)
//!  "exact": true}
//! ```
//!
//! The role is `placed` when `model` contains the covariate, `ancillary` otherwise.
//! Response: `{"api_version": "1", "ok": true, "result": <CovariateAnalysis::to_json>,
//! "diagnostics": []}` or `{"api_version": "1", "ok": false, "diagnostics": [...]}`.

use co_bounds::eval::count_table_from_json;
use co_bounds::PolyBackend;
use co_lp::Diagnostic;
use co_model::Model;
use serde_json::{json, Value};

use crate::analysis::{covariate_bounds, CovariateOptions, CovariateRequest};
use crate::joint::Joint;
use crate::CovError;

/// The API version of the envelope.
pub const API_VERSION: &str = "1";

fn fail(diags: Vec<Diagnostic>) -> String {
    json!({"api_version": API_VERSION, "ok": false, "diagnostics": diags}).to_string()
}

fn input(msg: impl Into<String>) -> String {
    fail(vec![Diagnostic::error(crate::codes::INPUT, msg)])
}

fn model_of(v: &Value, what: &str) -> Result<Model, String> {
    Model::from_json_value(v.clone()).map_err(|e| {
        fail(
            e.diagnostics
                .into_iter()
                .map(|d| {
                    let mut d = Diagnostic::from_model(d);
                    d.message = format!("{what}: {}", d.message);
                    d
                })
                .collect(),
        )
    })
}

/// Run the `covariates` engine call on a JSON request.
pub fn covariates(request: &str, backend: &dyn PolyBackend) -> String {
    match run(request, backend) {
        Ok(s) | Err(s) => s,
    }
}

fn run(request: &str, backend: &dyn PolyBackend) -> Result<String, String> {
    let v: Value =
        serde_json::from_str(request).map_err(|e| input(format!("invalid JSON: {e}")))?;
    if let Some(a) = v.get("api_version") {
        if a.as_str() != Some(API_VERSION) {
            return Err(input(format!("unsupported api_version {a}")));
        }
    }
    let covariate = v["covariate"]
        .as_str()
        .ok_or_else(|| input("missing \"covariate\""))?;
    let model = model_of(
        v.get("model").ok_or_else(|| input("missing \"model\""))?,
        "model",
    )?;
    let base = match v.get("base") {
        Some(b) if !b.is_null() => Some(model_of(b, "base")?),
        _ => None,
    };
    let levels = match v.get("levels") {
        Some(l) if !l.is_null() => Some(
            l.as_u64()
                .and_then(|x| u32::try_from(x).ok())
                .ok_or_else(|| input("\"levels\" must be a positive integer"))?,
        ),
        _ => None,
    };
    let data = match v.get("data") {
        Some(d) if !d.is_null() => {
            let t = count_table_from_json(d)
                .ok_or_else(|| input("\"data\" must be {\"counts\": …} or {\"rows\": …} over the observed variables"))?
                .map_err(|e| input(format!("data: {e}")))?;
            Some(Joint::from_table(&t).map_err(|e| input(format!("data: {e}")))?)
        }
        _ => None,
    };
    let mut opts = CovariateOptions::default();
    if let Some(n) = v.get("samples").and_then(Value::as_u64) {
        opts.samples = n as usize;
    }
    if let Some(s) = v.get("seed").and_then(Value::as_u64) {
        opts.seed = s;
    }
    let exact = v.get("exact").and_then(Value::as_bool).unwrap_or(true);
    let placed = model.id(covariate).is_some();
    let req = CovariateRequest {
        base: if placed { base.as_ref() } else { Some(&model) },
        augmented: placed.then_some(&model),
        covariate,
        levels,
        data: data.as_ref(),
    };
    let analysis = covariate_bounds(&req, &opts, backend).map_err(|e| match e {
        CovError::Input(m) => input(m),
        CovError::Engine {
            message,
            mut diagnostics,
        } => {
            diagnostics.insert(0, Diagnostic::error(crate::codes::ENGINE, message));
            fail(diagnostics)
        }
    })?;
    Ok(json!({
        "api_version": API_VERSION,
        "ok": true,
        "result": analysis.to_json(exact),
        "diagnostics": analysis.cm.diagnostics,
    })
    .to_string())
}
