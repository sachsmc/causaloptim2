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

/// The outcome of an exact linear program ([`PolyBackend::lp`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LpOutcome {
    /// An optimum: its value, an optimal point `x`, and one multiplier per input row in
    /// cddlib's sign convention. Writing input row `i` as `[b_i, −A_i]` (the constraint
    /// `A_i x ≤ b_i`, or `= b_i` on linearity rows) and the objective as `c₀ + c·x`:
    /// `c = Σ_i dual_i A_i` and `value = c₀ + Σ_i dual_i b_i`, with `dual_i ≥ 0` on inequality
    /// rows when maximising and `≤ 0` when minimising.
    Optimal {
        /// Optimal value.
        value: Q,
        /// An optimal point.
        x: Vec<Q>,
        /// One multiplier per input row.
        dual: Vec<Q>,
    },
    /// The feasible region is empty.
    Infeasible,
    /// The objective is unbounded on the feasible region.
    Unbounded,
}

/// A failure inside the backend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackendError(pub String);

/// Redundancy removal of the dual H-representations before vertex enumeration
/// ([`crate::SolveOptions::redundancy`]). causaloptim 1.x's `optimize_effect_2(redundant =
/// TRUE)` is [`Redundancy::Full`]. The polyhedron, hence the bounds, never changes.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Redundancy {
    /// Enumerate the dual H-representation as constructed.
    None,
    /// Drop rows that repeat another row up to a positive factor
    /// ([`HMatrix::without_duplicate_rows`]): exact, linear time, no LP. The default.
    #[default]
    Duplicates,
    /// Full redundancy removal ([`PolyBackend::canonicalize_h`], i.e. `rcdd::redundant`).
    Full,
}

impl Redundancy {
    /// The command-line / provenance spelling (`"none"`, `"duplicates"`, `"full"`).
    pub fn as_str(self) -> &'static str {
        match self {
            Redundancy::None => "none",
            Redundancy::Duplicates => "duplicates",
            Redundancy::Full => "full",
        }
    }
}

impl std::str::FromStr for Redundancy {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "none" | "off" => Ok(Redundancy::None),
            "duplicates" | "dup" => Ok(Redundancy::Duplicates),
            "full" | "on" => Ok(Redundancy::Full),
            other => Err(format!(
                "unknown redundancy removal {other:?} (expected none, duplicates or full)"
            )),
        }
    }
}

/// `r` scaled by a positive factor so that its first nonzero entry is `±1` (also flipped in
/// sign if `either_sign`). `None` for a zero row.
fn normalized(r: &[Q], either_sign: bool) -> Option<Vec<Q>> {
    use num_traits::{One, Signed, Zero};
    let lead = r.iter().find(|x| !x.is_zero())?;
    let s = if either_sign {
        lead.clone()
    } else {
        lead.abs()
    };
    if s.is_one() {
        return Some(r.to_vec());
    }
    Some(r.iter().map(|x| x / &s).collect())
}

impl HMatrix {
    /// The rows without duplicates (same rule as `co_poly::HRep::without_duplicate_rows`): an
    /// inequality is dropped if an earlier inequality, or any equation, has the same direction
    /// up to a positive factor (an equation also up to sign); an equation is dropped if an
    /// earlier equation has the same direction up to a nonzero factor. Zero rows are kept, and
    /// the kept rows keep their order. The polyhedron is unchanged.
    pub fn without_duplicate_rows(&self) -> HMatrix {
        use std::collections::HashSet;
        let mut keep = vec![true; self.rows.len()];
        let mut eqs: HashSet<Vec<Q>> = HashSet::new();
        for &i in &self.linearity {
            if let Some(n) = normalized(&self.rows[i], true) {
                if !eqs.insert(n) {
                    keep[i] = false;
                }
            }
        }
        let mut ineqs: HashSet<Vec<Q>> = HashSet::new();
        for (i, r) in self.rows.iter().enumerate() {
            if self.linearity.contains(&i) {
                continue;
            }
            let Some(n) = normalized(r, false) else {
                continue;
            };
            let as_eq = normalized(&n, true).expect("nonzero row");
            if eqs.contains(&as_eq) || !ineqs.insert(n) {
                keep[i] = false;
            }
        }
        let mut out = HMatrix {
            dim: self.dim,
            rows: Vec::with_capacity(self.rows.len()),
            linearity: BTreeSet::new(),
        };
        for (i, r) in self.rows.iter().enumerate() {
            if keep[i] {
                if self.linearity.contains(&i) {
                    out.linearity.insert(out.rows.len());
                }
                out.rows.push(r.clone());
            }
        }
        out
    }
}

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

    /// H→V, also naming the library that enumerated (for provenance). Backends that choose a
    /// library per problem (`AutoBackend`) override this; the default
    /// reports [`PolyBackend::name`].
    fn h_to_v_with_library(&self, h: &HMatrix) -> Result<(Generators, &'static str), BackendError> {
        Ok((self.h_to_v(h)?, self.name()))
    }

    /// V→H of the convex hull of `points` (all of dimension `dim`, at least one point): the
    /// facets and, as linearity rows, the equations of the affine hull.
    fn v_to_h(&self, dim: usize, points: &[Vec<Q>]) -> Result<HMatrix, BackendError>;

    /// Redundancy removal and implicit-equality detection for a (nonempty) H-representation.
    fn canonicalize_h(&self, h: &HMatrix) -> Result<HMatrix, BackendError>;

    /// Whether an H-representation has a point (exact LP feasibility).
    fn is_feasible(&self, h: &HMatrix) -> Result<bool, BackendError>;

    /// Exact LP: optimise `objective[0] + objective[1..]·x` over `h` (`objective` has
    /// `h.dim + 1` entries). Used by co-cert for sharpness witnesses and `mint_at`. The default
    /// implementation reports that the backend has no LP solver.
    fn lp(&self, h: &HMatrix, objective: &[Q], maximize: bool) -> Result<LpOutcome, BackendError> {
        let _ = (h, objective, maximize);
        Err(BackendError(format!(
            "the {} backend has no LP solver",
            self.name()
        )))
    }
}

#[cfg(feature = "cdd")]
mod cdd {
    use super::*;
    pub use co_poly::BackendChoice;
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
            Ok(generators(&v))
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

        fn lp(
            &self,
            h: &HMatrix,
            objective: &[Q],
            maximize: bool,
        ) -> Result<LpOutcome, BackendError> {
            let lp = co_poly::Lp::new(
                to_hrep(h)?,
                to_poly(objective),
                if maximize {
                    co_poly::Sense::Maximize
                } else {
                    co_poly::Sense::Minimize
                },
            )
            .map_err(|e| BackendError(e.to_string()))?;
            let s = co_poly::solve_lp(&lp).map_err(|e| BackendError(e.to_string()))?;
            use co_poly::LpStatus::*;
            match s.status {
                Optimal => {
                    s.check_optimal(&lp).map_err(|e| {
                        BackendError(format!("cddlib returned a wrong optimum: {e}"))
                    })?;
                    let (Some(v), Some(x), Some(y)) = (s.optimum, s.primal, s.dual) else {
                        return Err(BackendError("optimal LP without a solution".into()));
                    };
                    Ok(LpOutcome::Optimal {
                        value: v.into_big_rational(),
                        x: from_poly(&x),
                        dual: from_poly(&y),
                    })
                }
                Inconsistent | StrucInconsistent | DualUnbounded => Ok(LpOutcome::Infeasible),
                DualInconsistent | StrucDualInconsistent | Unbounded => Ok(LpOutcome::Unbounded),
                Undecided => Err(BackendError("LP undecided".into())),
            }
        }

        fn v_to_h(&self, dim: usize, points: &[Vec<Q>]) -> Result<HMatrix, BackendError> {
            poly_v_to_h(&co_poly::Cdd, dim, points)
        }
    }

    fn generators(v: &VRep) -> Generators {
        Generators {
            points: v.points().map(from_poly).collect(),
            rays: v.rays().map(from_poly).collect(),
            lines: v.lines().map(from_poly).collect(),
        }
    }

    fn poly_v_to_h(
        b: &dyn co_poly::PolyBackend,
        dim: usize,
        points: &[Vec<Q>],
    ) -> Result<HMatrix, BackendError> {
        let v = VRep::new(
            dim,
            points
                .iter()
                .map(|p| Generator::Point(to_poly(p)))
                .collect(),
        )
        .map_err(|e| BackendError(e.to_string()))?;
        let h = b.v_to_h(&v).map_err(|e| BackendError(e.to_string()))?;
        Ok(from_hrep(&h))
    }

    /// The default backend: picks cddlib or lrslib per dual polyhedron with the heuristic of
    /// `co_poly::select` (`spec/decisions/backend-selection.md`), or uses the one fixed by
    /// [`AutoBackend::choice`] (the user override). Without the `lrs` feature, `Auto` always
    /// picks cddlib and `Lrs` is an error.
    ///
    /// Only H→V is selected per problem. V→H (observable constraints without constraint rows)
    /// uses lrslib if the choice is `Lrs` and cddlib otherwise; redundancy removal and LPs
    /// always use cddlib.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AutoBackend {
        /// `Auto` (the heuristic), or a fixed backend.
        pub choice: BackendChoice,
    }

    impl AutoBackend {
        /// A backend with this choice.
        pub fn new(choice: BackendChoice) -> AutoBackend {
            AutoBackend { choice }
        }
    }

    impl PolyBackend for AutoBackend {
        fn name(&self) -> &'static str {
            match self.choice {
                BackendChoice::Auto => "auto",
                BackendChoice::Cdd => "cddlib",
                BackendChoice::Lrs => "lrslib",
            }
        }

        fn h_to_v(&self, h: &HMatrix) -> Result<Generators, BackendError> {
            Ok(self.h_to_v_with_library(h)?.0)
        }

        fn h_to_v_with_library(
            &self,
            h: &HMatrix,
        ) -> Result<(Generators, &'static str), BackendError> {
            let (v, e) = co_poly::h_to_v_with(&to_hrep(h)?, self.choice, co_poly::Redundancy::None)
                .map_err(|e| BackendError(e.to_string()))?;
            Ok((generators(&v), e.backend.library()))
        }

        fn v_to_h(&self, dim: usize, points: &[Vec<Q>]) -> Result<HMatrix, BackendError> {
            match self.choice {
                #[cfg(feature = "lrs")]
                BackendChoice::Lrs => poly_v_to_h(&co_poly::Lrs, dim, points),
                #[cfg(not(feature = "lrs"))]
                BackendChoice::Lrs => Err(BackendError(
                    "lrslib is not available (built without the `lrs` feature)".into(),
                )),
                _ => CddBackend.v_to_h(dim, points),
            }
        }

        fn canonicalize_h(&self, h: &HMatrix) -> Result<HMatrix, BackendError> {
            CddBackend.canonicalize_h(h)
        }

        fn is_feasible(&self, h: &HMatrix) -> Result<bool, BackendError> {
            CddBackend.is_feasible(h)
        }

        fn lp(
            &self,
            h: &HMatrix,
            objective: &[Q],
            maximize: bool,
        ) -> Result<LpOutcome, BackendError> {
            CddBackend.lp(h, objective, maximize)
        }
    }

    /// The lrslib backend (feature `lrs`): H→V and V→H by reverse search (`co_poly::Lrs`);
    /// redundancy removal and LPs through cddlib.
    #[cfg(feature = "lrs")]
    #[derive(Clone, Copy, Debug, Default)]
    pub struct LrsBackend;

    #[cfg(feature = "lrs")]
    impl PolyBackend for LrsBackend {
        fn name(&self) -> &'static str {
            "lrslib"
        }

        fn h_to_v(&self, h: &HMatrix) -> Result<Generators, BackendError> {
            use co_poly::PolyBackend as _;
            let v = co_poly::Lrs
                .h_to_v(&to_hrep(h)?)
                .map_err(|e| BackendError(e.to_string()))?;
            Ok(generators(&v))
        }

        fn v_to_h(&self, dim: usize, points: &[Vec<Q>]) -> Result<HMatrix, BackendError> {
            poly_v_to_h(&co_poly::Lrs, dim, points)
        }

        fn canonicalize_h(&self, h: &HMatrix) -> Result<HMatrix, BackendError> {
            CddBackend.canonicalize_h(h)
        }

        fn is_feasible(&self, h: &HMatrix) -> Result<bool, BackendError> {
            CddBackend.is_feasible(h)
        }

        fn lp(
            &self,
            h: &HMatrix,
            objective: &[Q],
            maximize: bool,
        ) -> Result<LpOutcome, BackendError> {
            CddBackend.lp(h, objective, maximize)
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

#[cfg(feature = "lrs")]
pub use cdd::LrsBackend;
#[cfg(feature = "cdd")]
pub use cdd::{AutoBackend, BackendChoice, CddBackend};
