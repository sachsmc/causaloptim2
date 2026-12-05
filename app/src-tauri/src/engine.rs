//! Engine registration point.
//!
//! The UI talks to the engine only through the JSON API of `spec/api.md` §12. In the web
//! build that is `@causaloptim2/engine` (WASM, card B2). In this shell the same JSON
//! payloads travel through Tauri commands `engine_compile`, `engine_solve`, `engine_evaluate`,
//! `engine_export`, `engine_explain_data`, `engine_certificates`, `engine_check`,
//! `engine_parse`, `engine_version` and `engine_cancel(job_id)`, provided by B2's
//! `co-tauri-cmds` crate.
//!
//! Until B2 lands, [`register`] is the identity function and the UI falls back to the mock
//! engine (`app/src/engine/mock`). To wire the real engine in B2:
//!
//! 1. uncomment the `co-tauri-cmds` dependency in `Cargo.toml`;
//! 2. replace the body of [`register`] with
//!    `builder.invoke_handler(tauri::generate_handler![co_tauri_cmds::engine_compile, …])`
//!    (merge it with the handler list in `lib.rs`; Tauri allows a single `invoke_handler`);
//! 3. flip the `engineBackend` capability reported by `app_info` to `"tauri"`.

use tauri::{Builder, Runtime};

/// Hook that adds the engine commands to the application builder.
pub fn register<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    builder
}

/// Which engine implementation this shell provides to the UI.
pub const ENGINE_BACKEND: &str = "none";
