//! The polyhedral backend interface. co-bounds builds H-representations and translates
//! generators into bound terms; the conversion itself (H→V for the dual polyhedra, V→H for the
//! observable constraints) is delegated to a [`PolyBackend`]. The cddlib backend lives behind
//! the `cdd` feature ([`crate::CddBackend`], GPL-2.0-or-later through co-poly), so the default
//! build of this crate stays MIT (decision D2).

use std::collections::BTreeSet;

use crate::num::Q;

/// An H-representation in cddlib's convention: each row `[b, r_1, …, r_d]` means
/// `b + r·x ≥ 0`, or `= 0` for the rows listed in `linearity`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HMatrix {
    /// Ambient dimension `d`.
    pub dim: usize,
    /// Rows, `d + 1` entries each.
    pub rows: Vec<Vec<Q>>,
    /// 0-based indices of the equality rows.
    pub linearity: BTreeSet<usize>,
}

impl HMatrix {
    /// The rows in rcdd's layout `[flag, b, r…]` as canonical rational strings
    /// (`flag` is `"1"` for equality rows).
    pub fn to_rcdd_rows(&self) -> Vec<Vec<String>> {
        self.rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                std::iter::once(
                    if self.linearity.contains(&i) {
                        "1"
                    } else {
                        "0"
                    }
                    .to_string(),
                )
                .chain(r.iter().map(crate::num::to_string))
                .collect()
            })
            .collect()
    }
}

/// A V-representation: points (vertices), rays and lines, in the backend's order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Generators {
    /// Points.
    pub points: Vec<Vec<Q>>,
    /// Rays.
    pub rays: Vec<Vec<Q>>,
    /// Lines (a basis of the lineality space).
    pub lines: Vec<Vec<Q>>,
}

/// A failure inside the backend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackendError(pub String);

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BackendError {}

/// Exact polyhedral conversions.
pub trait PolyBackend {
    /// Backend name for provenance (`"cddlib"`, `"lrslib"`, `"native"`).
    fn name(&self) -> &'static str;

    /// H→V. Points must be the vertices of the polyhedron modulo its lineality space (as
    /// cddlib returns them).
    fn h_to_v(&self, h: &HMatrix) -> Result<Generators, BackendError>;

    /// V→H of the convex hull of `points` (all of dimension `dim`, at least one point): the
    /// facets and, as linearity rows, the equations of the affine hull.
    fn v_to_h(&self, dim: usize, points: &[Vec<Q>]) -> Result<HMatrix, BackendError>;

    /// Redundancy removal and implicit-equality detection for a (nonempty) H-representation.
    fn canonicalize_h(&self, h: &HMatrix) -> Result<HMatrix, BackendError>;

    /// Whether an H-representation has a point (exact LP feasibility).
    fn is_feasible(&self, h: &HMatrix) -> Result<bool, BackendError>;
}

#[cfg(feature = "cdd")]
mod cdd {
    use super::*;
    use co_poly::{Generator, HRep, Rational, VRep};

    /// The cddlib backend (co-poly, exact GMP rationals, rcdd-compatible row order).
    #[derive(Clone, Copy, Debug, Default)]
    pub struct CddBackend;

    fn to_poly(v: &[Q]) -> Vec<Rational> {
        v.iter().cloned().map(Rational::from).collect()
    }

    fn from_poly(v: &[Rational]) -> Vec<Q> {
        v.iter().map(|x| x.as_big_rational().clone()).collect()
    }

    impl PolyBackend for CddBackend {
        fn name(&self) -> &'static str {
            "cddlib"
        }

        fn h_to_v(&self, h: &HMatrix) -> Result<Generators, BackendError> {
            let v = co_poly::h_to_v(&to_hrep(h)?).map_err(|e| BackendError(e.to_string()))?;
            Ok(Generators {
                points: v.points().map(from_poly).collect(),
                rays: v.rays().map(from_poly).collect(),
                lines: v.lines().map(from_poly).collect(),
            })
        }

        fn canonicalize_h(&self, h: &HMatrix) -> Result<HMatrix, BackendError> {
            let c =
                co_poly::canonicalize_h(&to_hrep(h)?).map_err(|e| BackendError(e.to_string()))?;
            Ok(from_hrep(&c.rep))
        }

        fn is_feasible(&self, h: &HMatrix) -> Result<bool, BackendError> {
            let lp = co_poly::Lp::new(
                to_hrep(h)?,
                vec![Rational::zero(); h.dim + 1],
                co_poly::Sense::Minimize,
            )
            .map_err(|e| BackendError(e.to_string()))?;
            let s = co_poly::solve_lp(&lp).map_err(|e| BackendError(e.to_string()))?;
            use co_poly::LpStatus::*;
            match s.status {
                Optimal | DualInconsistent | StrucDualInconsistent | Unbounded => Ok(true),
                Inconsistent | StrucInconsistent | DualUnbounded => Ok(false),
                Undecided => Err(BackendError("LP feasibility undecided".into())),
            }
        }

        fn v_to_h(&self, dim: usize, points: &[Vec<Q>]) -> Result<HMatrix, BackendError> {
            let v = VRep::new(
                dim,
                points
                    .iter()
                    .map(|p| Generator::Point(to_poly(p)))
                    .collect(),
            )
            .map_err(|e| BackendError(e.to_string()))?;
            let h = co_poly::v_to_h(&v).map_err(|e| BackendError(e.to_string()))?;
            Ok(from_hrep(&h))
        }
    }

    fn to_hrep(h: &HMatrix) -> Result<HRep, BackendError> {
        HRep::new(
            h.dim,
            h.rows.iter().map(|r| to_poly(r)).collect(),
            h.linearity.iter().copied(),
        )
        .map_err(|e| BackendError(e.to_string()))
    }

    fn from_hrep(h: &HRep) -> HMatrix {
        HMatrix {
            dim: h.dim(),
            rows: h.rows().iter().map(|r| from_poly(r)).collect(),
            linearity: h.linearity().clone(),
        }
    }
}

#[cfg(feature = "cdd")]
pub use cdd::CddBackend;
