//! `co-lp`: linear-program construction. Response types (bitsets), the P / alpha / constraint
//! matrices, column merging, and the hyperarc encoding.

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-lp";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }
}
