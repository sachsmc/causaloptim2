//! causaloptim2 desktop shell: the same React UI as the web build, in a Tauri 2 window.

mod engine;

use serde::Serialize;
use std::fs;
use std::path::Path;

#[derive(Serialize)]
struct AppInfo {
    version: &'static str,
    /// The native engine is exposed through Tauri commands.
    #[serde(rename = "engineBackend")]
    engine_backend: &'static str,
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        engine_backend: engine::ENGINE_BACKEND,
    }
}

/// Reads a project file as UTF-8 text. Validation happens in the UI (ajv).
#[tauri::command]
fn read_project_file(path: String) -> Result<String, String> {
    fs::read_to_string(&path).map_err(|e| format!("cannot read {path}: {e}"))
}

/// Writes a project file atomically (temp file in the same directory, then rename).
#[tauri::command]
fn write_project_file(path: String, contents: String) -> Result<(), String> {
    let target = Path::new(&path);
    let tmp = target.with_extension("cobound.tmp");
    fs::write(&tmp, contents).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, target).map_err(|e| format!("cannot replace {path}: {e}"))
}

fn configure<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            app_info,
            read_project_file,
            write_project_file,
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
        ])
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    configure(tauri::Builder::default())
        .run(tauri::generate_context!())
        .expect("error while running causaloptim2");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};
    use tauri::webview::InvokeRequest;

    #[test]
    fn write_then_read_roundtrip() {
        let dir = std::env::temp_dir().join(format!("co-app-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.cobound");
        let p = path.to_string_lossy().to_string();
        write_project_file(p.clone(), "{\"a\":1}".into()).unwrap();
        assert_eq!(read_project_file(p).unwrap(), "{\"a\":1}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn shell_ipc_routes_all_commands_to_native_engine() {
        let app = configure(mock_builder())
            .build(mock_context(noop_assets()))
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let invoke = |cmd: &str, args: Value| -> Value {
            let response = get_ipc_response(
                &webview,
                InvokeRequest {
                    cmd: cmd.into(),
                    callback: CallbackFn(0),
                    error: CallbackFn(1),
                    url: "tauri://localhost".parse().unwrap(),
                    body: InvokeBody::Json(args),
                    headers: Default::default(),
                    invoke_key: INVOKE_KEY.into(),
                },
            )
            .unwrap_or_else(|error| panic!("{cmd} IPC failed: {error}"));
            response.deserialize().unwrap()
        };

        assert_eq!(invoke("app_info", json!({}))["engineBackend"], "tauri");
        let dir = std::env::temp_dir().join(format!("co-app-ipc-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.cobound").to_string_lossy().to_string();
        invoke(
            "write_project_file",
            json!({"path": path, "contents": "{}"}),
        );
        assert_eq!(invoke("read_project_file", json!({"path": path})), "{}");
        fs::remove_dir_all(dir).unwrap();

        for operation in co_tauri_cmds::EngineFn::ALL {
            let cmd = operation.command();
            let raw = invoke(
                cmd,
                json!({"request": "{\"api_version\":\"1\",\"job_id\":\"test\"}", "job_id": "test"}),
            );
            let envelope: Value = serde_json::from_str(raw.as_str().unwrap()).unwrap();
            assert!(envelope["ok"].is_boolean(), "{cmd}: {envelope}");
            if cmd == "engine_version" {
                assert_eq!(envelope["ok"], true, "{envelope}");
                assert!(envelope["result"]["engine_version"].is_string());
            }
        }
        assert_eq!(invoke("engine_cancel", json!({"jobId": "missing"})), false);

        let model: Value =
            serde_json::from_str(include_str!("../../../spec/examples/balke-pearl.cobound"))
                .unwrap();
        let request =
            json!({"api_version": "1", "model": model, "job_id": "native-ipc"}).to_string();
        for cmd in ["engine_compile", "engine_solve"] {
            let raw = invoke(cmd, json!({"request": request, "job_id": "native-ipc"}));
            let envelope: Value = serde_json::from_str(raw.as_str().unwrap()).unwrap();
            assert_eq!(envelope["ok"], true, "{cmd}: {envelope}");
            if cmd == "engine_compile" {
                assert!(envelope["result"]["model_hash"].is_string());
            } else {
                assert!(envelope["result"]["lower"]["terms"].is_array());
            }
        }
    }
}
