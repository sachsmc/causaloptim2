//! causaloptim2 desktop shell: the same React UI as the web build, in a Tauri 2 window.

mod engine;

use serde::Serialize;
use std::fs;
use std::path::Path;

#[derive(Serialize)]
struct AppInfo {
    version: &'static str,
    /// `"none"` until B2's `co-tauri-cmds` is registered; the UI then uses the mock engine.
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            app_info,
            read_project_file,
            write_project_file
        ]);
    engine::register(builder)
        .run(tauri::generate_context!())
        .expect("error while running causaloptim2");
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
