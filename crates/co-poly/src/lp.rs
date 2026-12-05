//! Exact linear programs over an H-representation (the `rcdd::lpcdd` equivalent).

use serde::{Deserialize, Serialize};

use crate::error::PolyError;
use crate::rational::Rational;
use crate::rep::HRep;

/// Optimisation direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sense {
    /// Minimise the objective.
    Minimize,
    /// Maximise the objective.
    Maximize,
}

/// cddlib's LP algorithms (`dd_LPSolverType`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LpSolver {
    /// Dual simplex with lexicographic pivoting (cddlib's and rcdd's default).
    #[default]
    DualSimplex,
    /// Criss-cross method.
    CrissCross,
}

/// The LP `opt  c_0 + c·x  subject to x ∈ P`, where `P` is an [`HRep`].
///
/// `objective` has `d + 1` entries `(c_0, c_1, …, c_d)`, the same layout as an H-row (and as
/// rcdd's `objfun`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lp {
    /// The feasible region.
    pub constraints: HRep,
    /// `(c_0, c_1, …, c_d)`.
    pub objective: Vec<Rational>,
    /// Minimise or maximise.
    pub sense: Sense,
    /// Algorithm.
    #[serde(default)]
    pub solver: LpSolver,
}

impl Lp {
    /// Build an LP, checking that the objective has `d + 1` entries.
    pub fn new(
        constraints: HRep,
        objective: Vec<Rational>,
        sense: Sense,
    ) -> Result<Self, PolyError> {
        if objective.len() != constraints.dim() + 1 {
            return Err(PolyError::InvalidInput(format!(
                "objective has {} entries, expected {} (dimension {} + 1)",
                objective.len(),
                constraints.dim() + 1,
                constraints.dim()
            )));
        }
        Ok(Lp {
            constraints,
            objective,
            sense,
            solver: LpSolver::default(),
        })
    }

    /// Use a different algorithm.
    pub fn with_solver(mut self, solver: LpSolver) -> Self {
        self.solver = solver;
        self
    }
}

/// cddlib's `dd_LPStatusType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LpStatus {
    /// Not decided (should not be returned by a finished solve).
    Undecided,
    /// An optimal solution was found.
    Optimal,
    /// The LP is infeasible; [`LpSolution::dual_direction`] holds a certificate.
    Inconsistent,
    /// The LP is unbounded; [`LpSolution::primal_direction`] holds an improving direction.
    DualInconsistent,
    /// Structurally infeasible.
    StrucInconsistent,
    /// Structurally unbounded; [`LpSolution::primal_direction`] holds a direction.
    StrucDualInconsistent,
    /// Unbounded.
    Unbounded,
    /// Dual unbounded.
    DualUnbounded,
}

impl LpStatus {
    pub(crate) fn from_code(c: i32) -> Result<Self, PolyError> {
        use LpStatus::*;
        Ok(match c {
            0 => Undecided,
            1 => Optimal,
            2 => Inconsistent,
            3 => DualInconsistent,
            4 => StrucInconsistent,
            5 => StrucDualInconsistent,
            6 => Unbounded,
            7 => DualUnbounded,
            _ => return Err(PolyError::Backend(format!("unknown LP status code {c}"))),
        })
    }
}

/// Result of [`crate::PolyBackend::solve_lp`], with the same content as `rcdd::lpcdd`.
///
/// Write input row `i` as `H_i = (b_i, −A_i)`, i.e. the constraint `b_i − A_i x ≥ 0` (or `= 0`),
/// and the objective as `c_0 + c·x`. When `status` is [`LpStatus::Optimal`]:
///
/// * `optimum` is the optimal value and `primal` an optimal `x` (length `d`);
/// * `dual` has one multiplier `y_i` per input row (length `m`), in cddlib's (and rcdd's) sign
///   convention: `c = Σ_i y_i A_i` and `optimum = c_0 + Σ_i y_i b_i`, with `y_i ≥ 0` on
///   inequality rows when maximising, `y_i ≤ 0` when minimising, and free signs on equality
///   rows. [`LpSolution::check_optimal`] verifies exactly this.
///
/// When `status` is [`LpStatus::Inconsistent`], `dual_direction` is rcdd's `dual.direction`
/// (a Farkas certificate: a combination `Σ_i y_i H_i` with zero coefficients and a negative
/// constant, `y_i ≥ 0` on inequality rows). When it is [`LpStatus::DualInconsistent`] or
/// [`LpStatus::StrucDualInconsistent`], `primal_direction` is rcdd's `primal.direction`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LpSolution {
    /// Solution status.
    pub status: LpStatus,
    /// Optimal value (when optimal).
    pub optimum: Option<Rational>,
    /// Optimal primal solution `x` (when optimal).
    pub primal: Option<Vec<Rational>>,
    /// Optimal dual solution, one entry per input row (when optimal).
    pub dual: Option<Vec<Rational>>,
    /// Direction of unboundedness (when `DualInconsistent`/`StrucDualInconsistent`).
    pub primal_direction: Option<Vec<Rational>>,
    /// Certificate of infeasibility, one entry per input row (when `Inconsistent`).
    pub dual_direction: Option<Vec<Rational>>,
}

impl LpSolution {
    /// Verify an optimal solution exactly against its LP. With `H_i = (b_i, −A_i)` the input
    /// rows, it checks:
    ///
    /// * the primal solution is feasible and attains `optimum`;
    /// * the dual signs: on inequality rows, `y_i ≥ 0` when maximising and `y_i ≤ 0` when
    ///   minimising (equality rows are free);
    /// * the identity `c_0 + c·x = optimum − Σ_i y_i H_i·(1, x)`, coefficient by coefficient
    ///   (i.e. `c = Σ_i y_i A_i` and `optimum = c_0 + Σ_i y_i b_i`).
    ///
    /// Together these prove optimality: for every feasible `x`, `H_i·(1, x) ≥ 0` on inequality
    /// rows and `= 0` on equality rows, so the objective is `≤ optimum` (maximising) or
    /// `≥ optimum` (minimising).
    ///
    /// Returns a description of the first failed condition.
    pub fn check_optimal(&self, lp: &Lp) -> Result<(), String> {
        if self.status != LpStatus::Optimal {
            return Err(format!("status is {:?}", self.status));
        }
        let (Some(opt), Some(x), Some(y)) = (&self.optimum, &self.primal, &self.dual) else {
            return Err("missing optimum, primal or dual".into());
        };
        let h = &lp.constraints;
        if !h.contains(x) {
            return Err("primal solution is infeasible".into());
        }
        if y.len() != h.len() {
            return Err("dual has the wrong length".into());
        }
        let obj_at_x = &lp.objective[0] + crate::rational::dot(&lp.objective[1..], x);
        if &obj_at_x != opt {
            return Err(format!("objective at primal = {obj_at_x}, optimum = {opt}"));
        }
        for (i, yi) in y.iter().enumerate() {
            if h.is_linearity(i) {
                continue;
            }
            let bad = match lp.sense {
                Sense::Maximize => yi.is_negative(),
                Sense::Minimize => yi.is_positive(),
            };
            if bad {
                return Err(format!("dual {i} = {yi} has the wrong sign"));
            }
        }
        // c_0 + c·x ≡ optimum − Σ y_i H_i·(1, x)  as affine functions of x
        for j in 0..=h.dim() {
            let s: Rational = h.rows().iter().zip(y).map(|(r, yi)| &r[j] * yi).sum();
            let lhs = &lp.objective[j];
            let rhs = if j == 0 { opt - &s } else { -s };
            if lhs != &rhs {
                return Err(format!("dual identity fails in column {j}: {lhs} != {rhs}"));
            }
        }
        Ok(())
    }
}
