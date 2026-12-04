//! `co-bounds`: bound AST, dominance pruning, active-region information, evaluation (f64 and
//! exact rationals), and exporters.

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-bounds";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }
}
