//! The dual H-representation of the bounds LP (causaloptim 1.x `opt_effect`, generalised to
//! the constraint rows `B q (≤|=) d` of co-lp) and the translation of its vertices into bound
//! terms.
//!
//! Primal (lower bound): minimise `αᵀq` subject to `1ᵀq = 1`, `P q = p`, `B_≤ q ≤ d_≤`,
//! `B_= q = d_=`, `q ≥ 0`. Its dual is: maximise `y₀ + pᵀy_P + dᵀy_B` subject to
//! `y₀ 1 + Pᵀ y_P + Bᵀ y_B ≤ α` and `y_≤ ≤ 0` (`y_=` free). For every `p` the primal optimum
//! is the maximum of the dual objective over the vertices of this polyhedron (the polyhedron
//! does not depend on `p`), so the lower bound is `max_v (y₀ + d·y_B + p·y_P)(v)`. The upper
//! bound negates: maximise `αᵀq`, dual `y₀ 1 + Pᵀy_P + Bᵀy_B ≥ α`, `y_≤ ≥ 0`, and the bound is
//! the minimum over vertices.
//!
//! Dual coordinates: `y = [y₀, y_P (one per row of P, in P's row order), y_B (one per
//! constraint row)]`. Rays are not terms: they only matter for `p` outside the model (where
//! the primal is infeasible). Lines (the lineality space) change a term only by an identity
//! of the observable domain, which [`crate::normalize::Domain`] removes.

use std::collections::BTreeSet;

use co_lp::{LinearProblem, RowRel};

use crate::backend::HMatrix;
use crate::num::{self, Q};

/// Which bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// Lower bound (primal minimisation; terms combine by max).
    Lower,
    /// Upper bound (primal maximisation; terms combine by min).
    Upper,
}

impl Side {
    /// `"lower"` / `"upper"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Lower => "lower",
            Side::Upper => "upper",
        }
    }
}

/// The dual polyhedron of one side, with what each coordinate means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DualProblem {
    /// Which bound.
    pub side: Side,
    /// `{y : rows}` in cdd convention (rows `[b, r…]`: `b + r·y ≥ 0`).
    pub h: HMatrix,
    /// Number of rows of `P` (`y_P` has this length, after `y₀`).
    pub n_obs: usize,
    /// The constant parts `d_l` of the constraint rows (coordinates `1 + n_obs + l`).
    pub d: Vec<Q>,
    /// Names of the coordinates (`1`, observable symbols, `constraint <i>`), for exports.
    pub coordinate_names: Vec<String>,
}

impl DualProblem {
    /// Build the dual polyhedron of `lp` for `side`. Constraint rows must have constant
    /// right-hand sides (parameters are rejected before, card X2).
    pub fn new(lp: &LinearProblem, side: Side) -> DualProblem {
        let n = lp.n_cols();
        let m = lp.p.n_rows();
        let k = lp.constraint_rows.len();
        let dim = 1 + m + k;
        let alpha: Vec<Q> = match &lp.objective {
            Some(o) => o.alpha.iter().map(|a| a.0.clone()).collect(),
            None => vec![num::zero(); n],
        };
        // sign: lower bound rows are  α_j - (y0 + P_j·y_P + B_j·y_B) ≥ 0,
        // upper bound rows are  -α_j + (y0 + P_j·y_P + B_j·y_B) ≥ 0.
        let s = match side {
            Side::Lower => num::int(-1),
            Side::Upper => num::one(),
        };
        let neg_s = -s.clone();
        let mut rows: Vec<Vec<Q>> = Vec::with_capacity(n + k);
        for (j, (a, col)) in alpha.iter().zip(&lp.p.columns).enumerate() {
            let mut r = vec![num::zero(); dim + 1];
            r[0] = &neg_s * a;
            r[1] = s.clone();
            for &i in col {
                r[2 + i as usize] = s.clone();
            }
            for (l, row) in lp.constraint_rows.iter().enumerate() {
                let b = &row.b[j].0;
                if !num_traits::Zero::is_zero(b) {
                    r[2 + m + l] = &s * b;
                }
            }
            rows.push(r);
        }
        // sign restrictions of the inequality multipliers: y_l ≤ 0 (lower), y_l ≥ 0 (upper)
        for (l, row) in lp.constraint_rows.iter().enumerate() {
            if row.rel == RowRel::Le {
                let mut r = vec![num::zero(); dim + 1];
                r[2 + m + l] = s.clone();
                rows.push(r);
            }
        }
        let mut coordinate_names = vec!["1".to_string()];
        coordinate_names.extend(lp.p.rows.iter().map(|o| o.symbol.clone()));
        coordinate_names.extend(
            lp.constraint_rows
                .iter()
                .map(|r| format!("constraint {}", r.constraint)),
        );
        DualProblem {
            side,
            h: HMatrix {
                dim,
                rows,
                linearity: BTreeSet::new(),
            },
            n_obs: m,
            d: lp
                .constraint_rows
                .iter()
                .map(|r| r.d.constant.0.clone())
                .collect(),
            coordinate_names,
        }
    }

    /// The bound term of a dual point `y`, as a dense vector `[constant, coefficient per row
    /// of P]`: constant `y₀ + Σ_l d_l y_l`, coefficients `y_P`.
    pub fn term_of(&self, y: &[Q]) -> Vec<Q> {
        let mut v = Vec::with_capacity(self.n_obs + 1);
        let mut c = y[0].clone();
        for (l, d) in self.d.iter().enumerate() {
            c += d * &y[1 + self.n_obs + l];
        }
        v.push(c);
        v.extend(y[1..=self.n_obs].iter().cloned());
        v
    }
}
