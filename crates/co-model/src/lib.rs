//! `co-model`: DAG with latent confounding (stored as explicit latent sets), automatic side
//! assignment, and the Conditions 1-4 checker with structured explanations and suggested fixes.

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-model";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }
}
