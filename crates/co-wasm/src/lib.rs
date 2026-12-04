//! `co-wasm`: WebAssembly entry point for the web app (wasm-bindgen in a Web Worker).
//!
//! Placeholder: the real bindings arrive with the app cards (A1) after the WASM spike (F4).

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-wasm";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }
}
