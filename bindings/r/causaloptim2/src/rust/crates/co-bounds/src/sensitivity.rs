//! Exact sensitivity bounds and their joint feasibility domain.
//!
//! Unlike the legacy bound-result format, this API retains the complete joint
//! feasible domain in observables and parameters. It never evaluates outside it.
use std::collections::{BTreeMap, BTreeSet};

use co_lp::{CompileOptions, Compiled};
use co_model::Model;
use num_traits::Zero;

use crate::backend::{Generators, HMatrix, PolyBackend};
use crate::dual::{DualProblem, Side};
use crate::num::{self, Q};

/// One exact affine function of observable and parameter coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JointAffine {
    /// Constant.
    pub constant: Q,
    /// Observable coefficients, in [`Sensitivity::observables`] order.
    pub observables: Vec<Q>,
    /// Parameter coefficients, in [`Sensitivity::parameters`] order.
    pub parameters: Vec<Q>,
}

impl JointAffine {
    fn value(&self, p: &[Q], theta: &[Q]) -> Q {
        self.observables
            .iter()
            .zip(p)
            .chain(self.parameters.iter().zip(theta))
            .fold(self.constant.clone(), |v, (a, x)| v + a * x)
    }
}

/// A joint constraint: affine expression is nonnegative, or zero when `equality`.
#[derive(Clone, Debug)]
pub struct JointConstraint {
    /// Affine expression.
    pub expression: JointAffine,
    /// True for an equality; false for a nonnegative inequality.
    pub equality: bool,
}

/// Parameter definition and closed range.
#[derive(Clone, Debug)]
pub struct ParameterRange {
    /// Name.
    pub name: String,
    /// Minimum.
    pub lower: Q,
    /// Maximum.
    pub upper: Q,
}

/// Exact symbolic bounds and their joint feasibility domain.
#[derive(Clone, Debug)]
pub struct Sensitivity {
    /// Compilation used for the construction.
    pub compiled: Compiled,
    /// Observable symbols in coordinate order.
    pub observables: Vec<String>,
    /// All declared parameters, even unused ones.
    pub parameters: Vec<ParameterRange>,
    /// Max of lower affine terms.
    pub lower: Vec<JointAffine>,
    /// Min of upper affine terms.
    pub upper: Vec<JointAffine>,
    /// Complete joint domain, including dual rays, lines, and parameter ranges.
    pub domain: Vec<JointConstraint>,
}

/// Error instead of a misleading bound at an invalid or infeasible point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SensitivityError {
    /// Model compilation or polyhedral backend failed.
    Construction(String),
    /// An input is missing or unknown.
    Input(String),
    /// The joint point is outside the model's feasible domain.
    Infeasible,
}

impl std::fmt::Display for SensitivityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for SensitivityError {}

fn ratio(pair: (i128, i128)) -> Q {
    Q::new(pair.0.into(), pair.1.into())
}

pub(crate) fn image(
    lp: &co_lp::LinearProblem,
    dual: &DualProblem,
    names: &[ParameterRange],
    y: &[Q],
) -> JointAffine {
    let v = dual.term_of(y);
    let mut parameters = vec![num::zero(); names.len()];
    for (l, row) in lp.constraint_rows.iter().enumerate() {
        for (name, coeff) in &row.d.parameters {
            let i = names
                .iter()
                .position(|p| &p.name == name)
                .expect("compiled parameter declared");
            parameters[i] += &coeff.0 * &y[1 + dual.n_obs + l];
        }
    }
    JointAffine {
        constant: v[0].clone(),
        observables: v[1..].to_vec(),
        parameters,
    }
}

/// Compile and enumerate the exact dual; requires a backend with H→V support.
/// This intermediate API does not produce certificates; [`crate::solve`] serializes it as schema 1.2.
pub fn sensitivity(
    model: &Model,
    opts: &CompileOptions,
    backend: &dyn PolyBackend,
) -> Result<Sensitivity, SensitivityError> {
    let compiled = co_lp::compile(model, opts)
        .map_err(|e| SensitivityError::Construction(format!("{:?}", e.diagnostics)))?;
    let lp = compiled.problem();
    if lp.objective.is_none() {
        return Err(SensitivityError::Construction("model has no query".into()));
    }
    let lower_dual = DualProblem::new(lp, Side::Lower);
    let upper_dual = DualProblem::new(lp, Side::Upper);
    let lg = backend
        .h_to_v(&lower_dual.h)
        .map_err(|e| SensitivityError::Construction(e.to_string()))?;
    let ug = backend
        .h_to_v(&upper_dual.h)
        .map_err(|e| SensitivityError::Construction(e.to_string()))?;
    if lg.points.is_empty() || ug.points.is_empty() {
        return Err(SensitivityError::Construction("dual has no vertex".into()));
    }
    from_enumerated(model, compiled, &lower_dual, &lg, &upper_dual, &ug, backend)
}

/// Build sensitivity data from the already selected and enumerated duals.
pub(crate) fn from_enumerated(
    model: &Model,
    compiled: Compiled,
    lower_dual: &DualProblem,
    lg: &Generators,
    upper_dual: &DualProblem,
    ug: &Generators,
    backend: &dyn PolyBackend,
) -> Result<Sensitivity, SensitivityError> {
    let lp = compiled.problem();
    let parameters: Vec<_> = model
        .parameters()
        .iter()
        .map(|p| ParameterRange {
            name: p.name.clone(),
            lower: ratio(p.lower),
            upper: ratio(p.upper),
        })
        .collect();
    let observables =
        lp.p.rows
            .iter()
            .map(|p| p.symbol.clone())
            .collect::<Vec<_>>();
    let lower = lg
        .points
        .iter()
        .map(|y| image(lp, lower_dual, &parameters, y))
        .collect();
    let upper = ug
        .points
        .iter()
        .map(|y| image(lp, upper_dual, &parameters, y))
        .collect();
    let mut domain = Vec::new();
    for (generators, equality) in [(&lg.rays, false), (&lg.lines, true)] {
        for y in generators {
            let mut a = image(lp, lower_dual, &parameters, y);
            a.constant = -a.constant;
            for x in a.observables.iter_mut().chain(a.parameters.iter_mut()) {
                *x = -x.clone();
            }
            domain.push(JointConstraint {
                expression: a,
                equality,
            });
        }
    }
    for (i, p) in parameters.iter().enumerate() {
        for (constant, coefficient) in [
            (-p.lower.clone(), num::one()),
            (p.upper.clone(), -num::one()),
        ] {
            let mut a = JointAffine {
                constant,
                observables: vec![num::zero(); observables.len()],
                parameters: vec![num::zero(); parameters.len()],
            };
            a.parameters[i] = coefficient;
            domain.push(JointConstraint {
                expression: a,
                equality: false,
            });
        }
    }
    // Check existence within the declared parameter ranges, not at an arbitrary zero.
    let rows = domain
        .iter()
        .map(|c| {
            std::iter::once(c.expression.constant.clone())
                .chain(c.expression.observables.iter().cloned())
                .chain(c.expression.parameters.iter().cloned())
                .collect()
        })
        .collect();
    let linearity: BTreeSet<_> = domain
        .iter()
        .enumerate()
        .filter_map(|(i, c)| c.equality.then_some(i))
        .collect();
    let h = HMatrix {
        dim: observables.len() + parameters.len(),
        rows,
        linearity,
    };
    if !backend
        .is_feasible(&h)
        .map_err(|e| SensitivityError::Construction(e.to_string()))?
    {
        return Err(SensitivityError::Infeasible);
    }
    Ok(Sensitivity {
        compiled,
        observables,
        parameters,
        lower,
        upper,
        domain,
    })
}

impl Sensitivity {
    /// Evaluate exactly. Every declared parameter and observable must be supplied, no extras.
    /// An infeasible point is an error, never a pair of pseudo-bounds.
    pub fn evaluate(
        &self,
        p: &BTreeMap<String, Q>,
        theta: &BTreeMap<String, Q>,
    ) -> Result<(Q, Q), SensitivityError> {
        fn ordered(
            names: impl Iterator<Item = String>,
            values: &BTreeMap<String, Q>,
        ) -> Result<Vec<Q>, SensitivityError> {
            let names: Vec<_> = names.collect();
            if values.len() != names.len() || values.keys().any(|k| !names.contains(k)) {
                return Err(SensitivityError::Input(
                    "missing or unknown coordinate".into(),
                ));
            }
            names
                .iter()
                .map(|n| {
                    values
                        .get(n)
                        .cloned()
                        .ok_or_else(|| SensitivityError::Input(format!("missing {n}")))
                })
                .collect()
        }
        let p = ordered(self.observables.iter().cloned(), p)?;
        let theta = ordered(self.parameters.iter().map(|x| x.name.clone()), theta)?;
        if self.domain.iter().any(|c| {
            let v = c.expression.value(&p, &theta);
            if c.equality {
                !v.is_zero()
            } else {
                v < num::zero()
            }
        }) {
            return Err(SensitivityError::Infeasible);
        }
        let lower = self
            .lower
            .iter()
            .map(|a| a.value(&p, &theta))
            .max()
            .ok_or_else(|| SensitivityError::Construction("no lower terms".into()))?;
        let upper = self
            .upper
            .iter()
            .map(|a| a.value(&p, &theta))
            .min()
            .ok_or_else(|| SensitivityError::Construction("no upper terms".into()))?;
        Ok((lower, upper))
    }

    /// Evaluate a parameter grid, preserving individual errors, including infeasible points.
    pub fn grid(
        &self,
        p: &BTreeMap<String, Q>,
        points: &[BTreeMap<String, Q>],
    ) -> Vec<Result<(Q, Q), SensitivityError>> {
        points.iter().map(|theta| self.evaluate(p, theta)).collect()
    }
}
