//! `co-poly`: exact LP (rational simplex) and vertex-enumeration backends (cddlib, lrslib, native).
//!
//! This crate will vendor cddlib and is therefore licensed GPL-2.0-or-later (decision D2);
//! every other core crate is MIT.

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-poly";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }
}
