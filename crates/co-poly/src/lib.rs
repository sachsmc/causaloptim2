//! `co-poly`: exact polyhedral computation for causaloptim2.
//!
//! * [`Rational`]: exact rationals (wrapping `num_rational::BigRational`), serialised as
//!   canonical `"p/q"` strings.
//! * [`HRep`] / [`VRep`]: H- and V-representations in cddlib's conventions, including
//!   linearities (equalities, lines) and rays, with cdd's `.ine`/`.ext` text formats.
//! * [`PolyBackend`]: H→V and V→H conversion ([`h_to_v`], [`v_to_h`]; `rcdd::scdd`), redundancy
//!   removal ([`canonicalize_h`], [`canonicalize_v`], [`remove_redundancy`]; `rcdd::redundant`)
//!   and exact LP ([`solve_lp`]; `rcdd::lpcdd`).
//! * [`Cdd`]: the backend over the vendored cddlib (commit `a6fd62f`, exact `GMPRATIONAL`
//!   arithmetic, lexicographic-minimum row order, so results match rcdd row for row). See the
//!   [`cdd`] module for its global state and thread-safety rules: all calls are serialised
//!   behind one process-wide mutex.
//!
//! The free functions use [`default_backend`].
//!
//! This crate vendors cddlib (GPL-2.0-or-later) and links GMP or mini-gmp (LGPL-3.0+ or
//! GPL-2.0+), so it is licensed GPL-2.0-or-later (decision D2); every other core crate is MIT.

#![warn(missing_docs)]

mod backend;
pub mod cdd;
mod equiv;
mod error;
mod lp;
#[cfg(feature = "lrs")]
pub mod lrs;
pub mod rational;
mod rep;
pub mod select;

pub use backend::{default_backend, Canonical, PolyBackend, RowFate};
pub use cdd::{cdd_arithmetic, Cdd};
pub use error::{CddError, PolyError};
pub use lp::{Lp, LpSolution, LpSolver, LpStatus, Sense};
#[cfg(feature = "lrs")]
pub use lrs::{Lrs, LrsArithmetic};
pub use rational::{ParseRationalError, Rational};
pub use rep::{Generator, HRep, VRep};
pub use select::{
    choose, h_to_v_with, BackendChoice, BackendKind, Enumeration, HFeatures, Redundancy,
    CDD_MIN_ROWS_PER_DIM, LRS_MAX_EFFECTIVE_DIM,
};

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-poly";

/// H→V with the default backend.
pub fn h_to_v(h: &HRep) -> Result<VRep, PolyError> {
    default_backend().h_to_v(h)
}

/// V→H with the default backend.
pub fn v_to_h(v: &VRep) -> Result<HRep, PolyError> {
    default_backend().v_to_h(v)
}

/// Canonical form of an H-representation with the default backend.
pub fn canonicalize_h(h: &HRep) -> Result<Canonical<HRep>, PolyError> {
    default_backend().canonicalize_h(h)
}

/// Canonical form of a V-representation with the default backend.
pub fn canonicalize_v(v: &VRep) -> Result<Canonical<VRep>, PolyError> {
    default_backend().canonicalize_v(v)
}

/// An H-representation without redundant rows (implicit equalities made explicit).
pub fn remove_redundancy(h: &HRep) -> Result<HRep, PolyError> {
    Ok(canonicalize_h(h)?.rep)
}

/// Exact LP with the default backend.
pub fn solve_lp(lp: &Lp) -> Result<LpSolution, PolyError> {
    default_backend().solve_lp(lp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }
}
