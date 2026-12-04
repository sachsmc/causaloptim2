//! `co-cert`: validity and sharpness certificates (a port of `certification.R` from
//! causaloptim 1.1.0). Lean export of certificates is out of scope (decision D6).

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-cert";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }
}
