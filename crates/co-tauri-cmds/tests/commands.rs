//! The `#[tauri::command]` wrappers on the process-global runner.
//!
//! Single test in this file on purpose: it installs a backend into the global runner,
//! which would race other tests using the global runner if they ran in parallel.

use co_tauri_cmds::backend::FnBackend;
use co_tauri_cmds::commands::{engine_cancel, engine_version};
use co_tauri_cmds::{boxed, install_backend, EngineFn};

#[test]
fn tauri_commands_delegate_to_installed_backend() {
    install_backend(boxed(FnBackend::new(|f: EngineFn, req: &str| {
        format!("fake:{}:{}", f.name(), req)
    })));

    // The command fn itself is directly callable (Tauri generates the IPC wrapper
    // around it); drive it on Tauri's runtime, as the IPC layer would.
    let resp = tauri::async_runtime::block_on(engine_version(
        r#"{"api_version":"1","job_id":"cmd-1"}"#.to_string(),
    ));
    assert_eq!(resp, r#"fake:version:{"api_version":"1","job_id":"cmd-1"}"#);

    // Unknown job id: nothing to cancel.
    assert!(!engine_cancel("no-such-job".to_string()));
}
