//! Versioned JSON request and response boundary.
use crate::{error, ApiResult};
use serde_json::{json, Value};

fn invoke(request: &str, f: fn(&Value) -> ApiResult) -> String {
    let result = match serde_json::from_str::<Value>(request) {
        Ok(v) if v.get("api_version").and_then(Value::as_str) == Some("1") => f(&v),
        Ok(_) => Err(error("E001", "api_version must be '1'")),
        Err(e) => Err(error("E001", format!("invalid request JSON: {e}"))),
    };
    let response = match result {
        Ok((result, diagnostics)) => {
            json!({"api_version":"1", "ok":true, "result":result, "diagnostics":diagnostics})
        }
        Err(diagnostics) => json!({"api_version":"1", "ok":false, "diagnostics":diagnostics}),
    };
    response.to_string()
}

pub fn compile(request: &str) -> String {
    invoke(request, crate::model_api::compile)
}
pub fn check(request: &str) -> String {
    invoke(request, crate::model_api::check)
}
pub fn parse(request: &str) -> String {
    invoke(request, crate::model_api::parse)
}
pub fn solve(request: &str) -> String {
    invoke(request, crate::solve_api::solve)
}
pub fn evaluate(request: &str) -> String {
    invoke(request, crate::solve_api::evaluate)
}
pub fn export(request: &str) -> String {
    invoke(request, crate::solve_api::export)
}
pub fn explain_data(request: &str) -> String {
    invoke(request, crate::explain_api::explain_data)
}
pub fn certificates(request: &str) -> String {
    invoke(request, crate::explain_api::certificates)
}
pub fn version(request: &str) -> String {
    invoke(request, |_v| {
        Ok((
            json!({"engine_version":env!("CARGO_PKG_VERSION"),"schema_versions":{"cobound":"1.0.0","bound_result":"1.0.0"},"backends":["cddlib"],"api_version":"1"}),
            vec![],
        ))
    })
}
