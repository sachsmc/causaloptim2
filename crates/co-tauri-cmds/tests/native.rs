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
    let calls: [(EngineFn, FacadeFn); 9] = [
        (EngineFn::Compile, co_engine::api::compile),
        (EngineFn::Solve, co_engine::api::solve),
        (EngineFn::Evaluate, co_engine::api::evaluate),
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
