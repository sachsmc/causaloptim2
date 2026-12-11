//! JSON engine facade shared by native and WebAssembly transports.
pub mod api;
mod explain_api;
mod model_api;
mod parameter_api;
mod solve_api;
pub mod types;

use co_lp::Diagnostic;
use serde_json::Value;

type ApiResult = Result<(Value, Vec<Diagnostic>), Vec<Diagnostic>>;

fn error(code: &'static str, message: impl Into<String>) -> Vec<Diagnostic> {
    vec![Diagnostic::error(code, message.into())]
}

fn model(req: &Value) -> Result<co_model::Model, Vec<Diagnostic>> {
    let value = req
        .get("model")
        .ok_or_else(|| error("M001", "model is required"))?;
    co_model::Model::from_json_str(&value.to_string()).map_err(|e| {
        e.diagnostics
            .into_iter()
            .map(Diagnostic::from_model)
            .collect()
    })
}
