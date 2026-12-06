//! Engine capability reported to the UI. Commands are registered alongside shell
//! commands in the single invoke handler in `lib.rs`.

/// Which engine implementation this shell provides to the UI.
pub const ENGINE_BACKEND: &str = "tauri";
