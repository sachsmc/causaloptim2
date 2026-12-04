//! `co-query`: query and constraint language. Grammar and parser (with source spans and
//! diagnostics), typed AST, counterfactual semantics, and the `OnlyR` check.

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-query";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }
}
