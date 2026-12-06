//! Integration tests of the production backend and the default global commands.
use co_tauri_cmds::commands::{engine_certificates, engine_compile, engine_solve, engine_version};
use co_tauri_cmds::{EngineBackend, EngineFn, NativeBackend};
use serde_json::{json, Value};

#[test]
fn shell_can_register_all_command_paths() {
    let _: tauri::Builder<tauri::Wry> =
        tauri::Builder::default().invoke_handler(tauri::generate_handler![
            co_tauri_cmds::commands::engine_compile,
            co_tauri_cmds::commands::engine_solve,
            co_tauri_cmds::commands::engine_evaluate,
            co_tauri_cmds::commands::engine_evaluate_with_parameters,
            co_tauri_cmds::commands::engine_evaluate_parameter_grid,
            co_tauri_cmds::commands::engine_export,
            co_tauri_cmds::commands::engine_explain_data,
            co_tauri_cmds::commands::engine_certificates,
            co_tauri_cmds::commands::engine_check,
            co_tauri_cmds::commands::engine_parse,
            co_tauri_cmds::commands::engine_version,
            co_tauri_cmds::commands::engine_cancel,
        ]);
}

#[test]
fn native_dispatches_every_operation_to_the_real_facade() {
    let req = r#"{"api_version":"1"}"#;
    type FacadeFn = fn(&str) -> String;
    let calls: [(EngineFn, FacadeFn); 11] = [
        (EngineFn::Compile, co_engine::api::compile),
        (EngineFn::Solve, co_engine::api::solve),
        (EngineFn::Evaluate, co_engine::api::evaluate),
        (
            EngineFn::EvaluateWithParameters,
            co_engine::api::evaluate_with_parameters,
        ),
        (
            EngineFn::EvaluateParameterGrid,
            co_engine::api::evaluate_parameter_grid,
        ),
        (EngineFn::Export, co_engine::api::export),
        (EngineFn::ExplainData, co_engine::api::explain_data),
        (EngineFn::Certificates, co_engine::api::certificates),
        (EngineFn::Check, co_engine::api::check),
        (EngineFn::Parse, co_engine::api::parse),
        (EngineFn::Version, co_engine::api::version),
    ];
    for (f, direct) in calls {
        assert_eq!(NativeBackend.call(f, req), direct(req), "{}", f.name());
    }
}

#[test]
fn parameter_commands_run_real_facade_without_rounding() {
    let model = json!({"schema_version":"1.0.0","variables":[{"name":"Z","levels":2},{"name":"X","levels":2},{"name":"Y","levels":2}],"edges":[{"from":"Z","to":"X"},{"from":"X","to":"Y"}],"latent_sets":[{"members":["X","Y"]}],"query":"ATE(X -> Y)","constraints":["p{X(Z = 0) = 1} == delta"],"parameters":[{"name":"delta","lower":"0","upper":"1"},{"name":"unused","lower":"1/4","upper":"1/2"}]});
    let solved: Value = serde_json::from_str(&tauri::async_runtime::block_on(engine_solve(
        json!({"api_version":"1","model":model}).to_string(),
    )))
    .unwrap();
    assert_eq!(solved["ok"], true, "{solved}");
    let bounds = &solved["result"];
    let p: serde_json::Map<String, Value> = bounds["observables"]
        .as_object()
        .unwrap()
        .keys()
        .map(|k| (k.clone(), json!("1/4")))
        .collect();
    let req = format!(
        r#"{{"api_version":"1","bounds":{},"probabilities":{},"points":[{{"delta":0.5,"unused":0.25}},{{"delta":0.50000000000000000001,"unused":0.25}},{{"delta":"bad","unused":0.25}}],"exact":true}}"#,
        bounds,
        Value::Object(p.clone())
    );
    let grid: Value = serde_json::from_str(&tauri::async_runtime::block_on(
        co_tauri_cmds::commands::engine_evaluate_parameter_grid(req),
    ))
    .unwrap();
    assert_eq!(
        grid["result"]["points"][0]["result"]["lower_active"],
        json!([1, 5, 6, 7])
    );
    assert_eq!(grid["result"]["points"][1]["error"]["code"], "infeasible");
    assert_eq!(grid["result"]["points"][2]["error"]["code"], "invalid");
    let single = json!({"api_version":"1","bounds":bounds,"probabilities":p,"parameters":{"delta":"1/2","unused":"1/4"},"exact":true});
    let single: Value = serde_json::from_str(&tauri::async_runtime::block_on(
        co_tauri_cmds::commands::engine_evaluate_with_parameters(single.to_string()),
    ))
    .unwrap();
    assert_eq!(single["result"], grid["result"]["points"][0]["result"]);
}

#[test]
fn global_commands_use_real_facade_and_runner_owned_timeout() {
    let model: Value =
        serde_json::from_str(include_str!("../../../spec/examples/balke-pearl.cobound")).unwrap();
    let v: Value = serde_json::from_str(&tauri::async_runtime::block_on(engine_version(
        r#"{"api_version":"1"}"#.into(),
    )))
    .unwrap();
    assert_eq!(v["ok"], true, "{v}");
    assert!(v["result"]["engine_version"].is_string());
    let req = json!({"api_version":"1", "model":model});
    let c: Value = serde_json::from_str(&tauri::async_runtime::block_on(engine_compile(
        req.to_string(),
    )))
    .unwrap();
    assert_eq!(c["ok"], true, "{c}");
    assert!(c["result"]["model_hash"].is_string());
    let solve = json!({"api_version":"1", "model":model, "options":{"timeout_ms":60000}});
    let b: Value = serde_json::from_str(&tauri::async_runtime::block_on(engine_solve(
        solve.to_string(),
    )))
    .unwrap();
    assert_eq!(b["ok"], true, "{b}");
    assert!(b["result"]["lower"]["terms"].is_array());
    let req = json!({"api_version":"1", "model":model, "timeout_ms":60000});
    let cert: Value = serde_json::from_str(&tauri::async_runtime::block_on(engine_certificates(
        req.to_string(),
    )))
    .unwrap();
    assert_eq!(cert["ok"], true, "{cert}");
    assert!(cert["result"].is_object());
}
