//! cm / ca / co side by side, their comparison at data, and the validity and sharpness
//! audits (proposal §6, items 2 and 5–6; `spec/api.md` §10 `covariate_bounds`,
//! `audit_covariate`).

use std::collections::BTreeMap;

use co_bounds::ast::{AnyBoundResult, BoundResult, SharpnessLabel, ValueDetail};
use co_bounds::eval::evaluate_any;
use co_bounds::num::{self, Q};
use co_bounds::{solve, PolyBackend, Side, SolveOptions, Solved};
use co_lp::Diagnostic;
use co_model::Model;
use num_traits::{Signed, Zero};

use crate::average::average_bounds;
use crate::hint::{validity_hint, Hint};
use crate::joint::Joint;
use crate::sampler::{Mode, Rng, ScmSampler};
use crate::CovError;

/// How the covariate enters the analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Position in the DAG unspecified (Levis et al.'s model, assumptions 1–2 only): cm and
    /// ca, no co and no audits.
    Ancillary,
    /// Placed in the DAG: the S-augmented model gives co (when admissible) and the audits.
    Placed,
}

impl Role {
    /// `ancillary` or `placed`.
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Ancillary => "ancillary",
            Role::Placed => "placed",
        }
    }
}

/// Options of [`covariate_bounds`].
#[derive(Clone, Debug)]
pub struct CovariateOptions {
    /// Options of the base and augmented solves (`compile.relax_sides` is forced off for the
    /// augmented model: co must come from the admissible partition itself). If observable
    /// constraints are disabled, co compatibility is unchecked and no at-data sharpness
    /// verdict is issued.
    pub solve: SolveOptions,
    /// Number of `P_V` draws for the audits (0: no audit).
    pub samples: usize,
    /// Seed of the draws.
    pub seed: u64,
}

impl Default for CovariateOptions {
    fn default() -> Self {
        CovariateOptions {
            solve: SolveOptions::default(),
            samples: 200,
            seed: 1,
        }
    }
}

/// The input of [`covariate_bounds`].
#[derive(Clone, Copy, Debug, Default)]
pub struct CovariateRequest<'a> {
    /// The base model (without `S`). Optional with an augmented model: then it is the
    /// augmented model with `S` deleted (deletion, not latent projection).
    pub base: Option<&'a Model>,
    /// The S-augmented model (role placed). `None`: role ancillary.
    pub augmented: Option<&'a Model>,
    /// The covariate's name.
    pub covariate: &'a str,
    /// Its number of levels (required for role ancillary; checked against the augmented
    /// model otherwise).
    pub levels: Option<u32>,
    /// Data: a joint distribution or counts over the observed variables, including `S`.
    pub data: Option<&'a Joint>,
}

/// The covariate-optimal bound.
#[derive(Clone, Debug)]
pub enum CoStatus {
    /// Solved from the S-augmented model with its admissible partition.
    Available(Box<Solved>),
    /// The S-augmented model is not admissible in 2.0 (or failed to solve).
    Unavailable {
        /// Why.
        reason: String,
        /// The engine's diagnostics.
        diagnostics: Vec<Diagnostic>,
    },
    /// Role ancillary: there is no S-augmented model.
    NotApplicable,
}

impl CoStatus {
    /// The bound result, if available.
    pub fn result(&self) -> Option<&BoundResult> {
        match self {
            CoStatus::Available(s) => Some(&s.result),
            _ => None,
        }
    }

    /// True if co is available and labelled sharp (Prop. 4 applies to the drawn model).
    pub fn is_sharp(&self) -> bool {
        self.result()
            .is_some_and(|r| r.sharpness.label == SharpnessLabel::Sharp)
    }

    /// Whether co's observable constraints were computed, rather than disabled.
    pub fn constraints_checked(&self) -> bool {
        matches!(self, CoStatus::Available(s) if s.observable.is_some())
    }
}

/// A closed interval `[lower, upper]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interval {
    /// Lower end.
    pub lower: Q,
    /// Upper end.
    pub upper: Q,
}

impl Interval {
    /// `self ⊆ outer`.
    pub fn within(&self, outer: &Interval) -> bool {
        outer.lower <= self.lower && self.upper <= outer.upper
    }

    /// Width (may be negative if the data are outside the model).
    pub fn width(&self) -> Q {
        &self.upper - &self.lower
    }
}

/// cm, ca and co at one joint distribution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comparison {
    /// Covariate-marginal.
    pub cm: Interval,
    /// Covariate-averaged.
    pub ca: Interval,
    /// Covariate-optimal, if available.
    pub co: Option<Interval>,
    /// Per level: `p(S = s)` and the conditional bounds (`None` when `p(S = s) = 0`).
    pub strata: Vec<(u32, Q, Option<Interval>)>,
    /// Observable constraints of cm violated at the data (indices).
    pub cm_violations: Vec<usize>,
    /// Conditioned observable constraints of ca violated at the data.
    pub ca_violations: Vec<usize>,
    /// Observable constraints of co violated at the data; an empty list is not evidence
    /// of compatibility if constraint computation was disabled.
    pub co_violations: Vec<usize>,
}

impl Comparison {
    /// `co.lower − ca.lower` and `ca.upper − co.upper` (positive: ca is wider than co).
    pub fn gaps(&self) -> Option<(Q, Q)> {
        self.co
            .as_ref()
            .map(|co| (&co.lower - &self.ca.lower, &self.ca.upper - &co.upper))
    }
}

/// A validity counterexample: a sampled `P_V` of the augmented model at which a bound
/// excludes the true value of its query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidityCounterexample {
    /// Which bound: `conditional_lower`, `conditional_upper`, `ca_lower`, `ca_upper`,
    /// `cm_lower`, `cm_upper`, `co_lower`, `co_upper`.
    pub bound: String,
    /// The covariate level (conditional bounds).
    pub level: Option<u32>,
    /// The bound's value.
    pub value: Q,
    /// The true value (`θ_s` or `θ`).
    pub truth: Q,
    /// Index of the draw.
    pub draw: usize,
    /// The observed joint distribution `o(P_V)`.
    pub joint: Joint,
    /// `P_V` as a distribution over joint response types (zeros omitted).
    pub q: Vec<(String, Q)>,
}

/// A sampled discrepancy between ca and co, with signed endpoint gaps and exact data.
/// A positive gap proves ca's end is unattainable (co is valid). A negative gap proves
/// ca is invalid only when co is sharp; otherwise it is just a discrepancy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharpnessCounterexample {
    /// Index of the draw.
    pub draw: usize,
    /// `P_O`.
    pub joint: Joint,
    /// A `P_V` with this `P_O` (the draw), over joint response types.
    pub q: Vec<(String, Q)>,
    /// ca at `P_O`.
    pub ca: Interval,
    /// co at `P_O`.
    pub co: Interval,
    /// `co.lower − ca.lower`.
    pub gap_lower: Q,
    /// `ca.upper − co.upper`.
    pub gap_upper: Q,
    /// The exact LP optimum of the relevant co side at `P_O` (co-cert `mint_at`)
    /// and an optimal response-type distribution of the co model, when available.
    pub co_attained: Option<CoAttained>,
}

/// An end of co attained at a `P_O`: the exact LP optimum (co-cert `mint_at`, verified).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoAttained {
    /// `lower` or `upper`.
    pub side: String,
    /// The LP optimum (equal to co's end at `P_O`).
    pub value: Q,
    /// An optimal response-type distribution of the co LP (zeros omitted).
    pub q: Vec<(String, Q)>,
}

/// Validity audit counts and the first counterexample.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ValidityAudit {
    /// Strata `(draw, s)` with `p(S = s) > 0` checked.
    pub strata_checked: usize,
    /// Strata where `L_s > θ_s` or `U_s < θ_s`.
    pub conditional_violations: usize,
    /// Draws where ca excludes `θ`.
    pub ca_violations: usize,
    /// Draws where cm excludes `θ`.
    pub cm_violations: usize,
    /// Draws where co excludes `θ` (impossible by Prop. 4 validity; a sanity check).
    pub co_violations: usize,
    /// The first counterexample (conditional bounds first).
    pub counterexample: Option<ValidityCounterexample>,
}

/// Sharpness audit (co available).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharpnessAudit {
    /// Draws where ca is strictly wider than co at either end.
    pub gap_draws: usize,
    /// Draws with `ca.lower < co.lower`.
    pub lower_gaps: usize,
    /// Draws with `ca.upper > co.upper`.
    pub upper_gaps: usize,
    /// Draws where ca is strictly narrower than co at some end. This proves ca invalid
    /// only if co is sharp.
    pub ca_narrower: usize,
    /// The largest positive lower gap, or zero when no positive lower gap was found.
    pub max_gap_lower: Q,
    /// The largest positive upper gap, or zero when no positive upper gap was found.
    pub max_gap_upper: Q,
    /// The draw with the largest total positive gap.
    pub counterexample: Option<SharpnessCounterexample>,
    /// An exact draw with a negative gap, maximizing the magnitude of a negative endpoint.
    pub narrower_counterexample: Option<SharpnessCounterexample>,
}

/// Containment counts over the used draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Containment {
    /// Draws compared.
    pub n: usize,
    /// `ca ⊆ cm`.
    pub ca_in_cm: usize,
    /// `ca = cm`.
    pub ca_eq_cm: usize,
    /// `co ⊆ cm`.
    pub co_in_cm: usize,
    /// `co ⊆ ca`.
    pub co_in_ca: usize,
    /// `co = ca`.
    pub co_eq_ca: usize,
    /// `co = cm`.
    pub co_eq_cm: usize,
    /// Mean of width(co)/width(cm) over draws with width(cm) > 0.
    pub width_co_cm: Option<f64>,
    /// Mean of width(co)/width(ca).
    pub width_co_ca: Option<f64>,
    /// Mean of width(ca)/width(cm).
    pub width_ca_cm: Option<f64>,
    /// The first draw at which ca is not contained in cm (Cai et al. 2007 show `ca ⊆ cm`
    /// when `S ⫫ Z` in the IV setting; without that it can fail).
    pub ca_not_in_cm: Option<OrderingExample>,
}

/// A draw at which an inclusion between two bounds fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderingExample {
    /// Index of the draw.
    pub draw: usize,
    /// The observed joint distribution.
    pub joint: Joint,
    /// cm at the draw.
    pub cm: Interval,
    /// ca at the draw.
    pub ca: Interval,
}

/// The audits over sampled `P_V` of the augmented model.
#[derive(Clone, Debug, PartialEq)]
pub struct Audit {
    /// Draws requested.
    pub requested: usize,
    /// Draws used.
    pub used: usize,
    /// Draws rejected by a probability constraint row.
    pub rejected: usize,
    /// Draws skipped because an observable was undefined (an empty conditioning stratum).
    pub skipped: usize,
    /// Seed.
    pub seed: u64,
    /// Validity.
    pub validity: ValidityAudit,
    /// Sharpness (co available).
    pub sharpness: Option<SharpnessAudit>,
    /// Containment and widths.
    pub containment: Containment,
    /// Draws at which the symbolic ca equals numeric averaging of the base bound over the
    /// strata (both ends, exactly); should equal `used`.
    pub average_matches: usize,
}

/// The covariate analysis: cm, ca, co, the hint, the comparison at data and the audits.
#[derive(Clone, Debug)]
pub struct CovariateAnalysis {
    /// The covariate.
    pub covariate: String,
    /// Its levels.
    pub levels: u32,
    /// Ancillary or placed.
    pub role: Role,
    /// True if the base model was derived from the augmented one by deleting `S`.
    pub base_derived: bool,
    /// The base model.
    pub base_model: Model,
    /// The base solve (cm is `cm.result`).
    pub cm: Solved,
    /// The covariate-averaged bound.
    pub ca: AnyBoundResult,
    /// The covariate-optimal bound.
    pub co: CoStatus,
    /// The graphical validity hint (role placed).
    pub hint: Option<Hint>,
    /// cm, ca, co at the data.
    pub at_data: Option<Comparison>,
    /// The audits (role placed, `samples > 0`).
    pub audit: Option<Audit>,
    /// Notes (e.g. the base was derived by deletion; the audit could not run).
    pub notes: Vec<String>,
}

/// The augmented model with `covariate` deleted: the variable, its edges, its monotone edges
/// and its membership of latent sets (sets left with fewer than two members are dropped).
/// This is **not** a latent projection: when `S` mediates between base variables, pass the
/// base model explicitly.
pub fn delete_covariate(aug: &Model, covariate: &str) -> Result<Model, CovError> {
    if aug.id(covariate).is_none() {
        return Err(CovError::input(format!(
            "the model has no variable {covariate}"
        )));
    }
    let mut doc = aug.document().clone();
    doc.variables.retain(|v| v.name != covariate);
    doc.edges
        .retain(|e| e.from != covariate && e.to != covariate);
    doc.monotone_edges
        .retain(|e| e.from != covariate && e.to != covariate);
    for ls in &mut doc.latent_sets {
        ls.members.retain(|m| m != covariate);
    }
    doc.latent_sets.retain(|ls| ls.members.len() >= 2);
    if let Some(s) = &mut doc.sides {
        s.left.retain(|m| m != covariate);
        s.right.retain(|m| m != covariate);
    }
    Model::from_cobound(doc).map_err(|e| CovError::Engine {
        message: format!(
            "the model without {covariate} is invalid (does the query or a constraint mention {covariate}?)"
        ),
        diagnostics: e.diagnostics.into_iter().map(Diagnostic::from_model).collect(),
    })
}

fn with_query(m: &Model, query: &str) -> Result<Model, CovError> {
    let mut doc = m.document().clone();
    doc.query = Some(query.to_string());
    Model::from_cobound(doc).map_err(|e| CovError::Engine {
        message: "the augmented model with the base query is invalid".into(),
        diagnostics: e
            .diagnostics
            .into_iter()
            .map(Diagnostic::from_model)
            .collect(),
    })
}

fn interval_of(lower: &Q, upper: &Q) -> Interval {
    Interval {
        lower: lower.clone(),
        upper: upper.clone(),
    }
}

fn eval_affine(b: &BoundResult, joint: &Joint) -> Result<(Interval, Vec<usize>), String> {
    let p = joint.observables(&b.observables, false)?;
    let r = co_bounds::eval::evaluate(b, &p)?;
    Ok((interval_of(&r.lower, &r.upper), r.violations))
}

type StratumInterval = (u32, Q, Option<Interval>);

fn eval_average(
    ca: &AnyBoundResult,
    joint: &Joint,
) -> Result<(Interval, Vec<StratumInterval>, Vec<usize>), String> {
    let p = joint.observables(&ca.observables, true)?;
    let r = evaluate_any(ca, &p)?;
    let (ValueDetail::Average(lo), ValueDetail::Average(up)) = (&r.lower.detail, &r.upper.detail)
    else {
        return Err("ca is not an averaged bound".into());
    };
    let strata = lo
        .iter()
        .zip(up)
        .map(|(l, u)| {
            (
                l.level,
                l.weight.clone(),
                match (&l.value, &u.value) {
                    (Some(a), Some(b)) => Some(interval_of(&a.value, &b.value)),
                    _ => None,
                },
            )
        })
        .collect();
    Ok((
        interval_of(&r.lower.value, &r.upper.value),
        strata,
        r.violations,
    ))
}

/// cm, ca and co (if given) at a joint distribution of the observed variables.
pub fn compare_at(
    cm: &BoundResult,
    ca: &AnyBoundResult,
    co: Option<&BoundResult>,
    joint: &Joint,
) -> Result<Comparison, String> {
    let (cm_i, cm_v) = eval_affine(cm, joint).map_err(|e| format!("cm: {e}"))?;
    let (ca_i, strata, ca_v) = eval_average(ca, joint).map_err(|e| format!("ca: {e}"))?;
    let (co_i, co_v) = match co {
        Some(b) => {
            let (i, v) = eval_affine(b, joint).map_err(|e| format!("co: {e}"))?;
            (Some(i), v)
        }
        None => (None, Vec::new()),
    };
    Ok(Comparison {
        cm: cm_i,
        ca: ca_i,
        co: co_i,
        strata,
        cm_violations: cm_v,
        ca_violations: ca_v,
        co_violations: co_v,
    })
}

/// `Σ_s p(S = s) · base(p(· | S = s))`, computed numerically from the joint by conditioning
/// it on each level and evaluating the base bound (independent of the symbolic `average`
/// node; used to check it).
pub fn average_numeric(
    base: &BoundResult,
    covariate: &str,
    levels: u32,
    joint: &Joint,
) -> Result<Interval, String> {
    let mut lo = num::zero();
    let mut up = num::zero();
    for s in 0..levels {
        let w = joint.marginal(covariate, s)?;
        if w.is_zero() {
            continue;
        }
        let part = joint.restrict(covariate, s)?;
        let (i, _) = eval_affine(base, &part)?;
        lo += &w * &i.lower;
        up += &w * &i.upper;
    }
    Ok(Interval {
        lower: lo,
        upper: up,
    })
}

/// Run the covariate analysis: cm (base bound), ca (symbolic average), co (S-augmented
/// model, when admissible), the hint, the comparison at the data and the audits.
pub fn covariate_bounds(
    req: &CovariateRequest<'_>,
    opts: &CovariateOptions,
    backend: &dyn PolyBackend,
) -> Result<CovariateAnalysis, CovError> {
    let s = req.covariate;
    if !co_model::model::is_valid_name(s) {
        return Err(CovError::input(format!(
            "{s:?} is not a valid variable name"
        )));
    }
    let mut notes = Vec::new();
    let (role, base_model, base_derived, levels) = match (req.augmented, req.base) {
        (None, None) => {
            return Err(CovError::input(
                "give a base model (role ancillary) or an S-augmented model (role placed)",
            ))
        }
        (None, Some(base)) => {
            if base.id(s).is_some() {
                return Err(CovError::input(format!(
                    "the model contains {s}: pass it as the S-augmented model (role placed), or rename the covariate"
                )));
            }
            let levels = req.levels.ok_or_else(|| {
                CovError::input(format!("role ancillary: give the number of levels of {s}"))
            })?;
            (Role::Ancillary, base.clone(), false, levels)
        }
        (Some(aug), base) => {
            let sid = aug.id(s).ok_or_else(|| {
                CovError::input(format!("the S-augmented model has no variable {s}"))
            })?;
            let levels = aug.var(sid).levels;
            if let Some(l) = req.levels {
                if l != levels {
                    return Err(CovError::input(format!(
                        "{s} has {levels} levels in the S-augmented model, not {l}"
                    )));
                }
            }
            let (base, derived) = match base {
                Some(b) => (b.clone(), false),
                None => {
                    notes.push(format!(
                        "The base model is the S-augmented model with {s} deleted (not a latent projection); pass the base model explicitly if {s} mediates between base variables."
                    ));
                    (delete_covariate(aug, s)?, true)
                }
            };
            if base.id(s).is_some() {
                return Err(CovError::input(format!(
                    "the base model must not contain the covariate {s}"
                )));
            }
            for v in base.variables() {
                match aug.id(&v.name) {
                    Some(a) if aug.var(a).levels == v.levels => {}
                    Some(a) => {
                        return Err(CovError::input(format!(
                            "{} has {} levels in the base model but {} in the S-augmented model",
                            v.name,
                            v.levels,
                            aug.var(a).levels
                        )))
                    }
                    None => {
                        return Err(CovError::input(format!(
                            "the S-augmented model has no variable {} of the base model",
                            v.name
                        )))
                    }
                }
            }
            if aug.n_vars() != base.n_vars() + 1 {
                return Err(CovError::input(format!(
                    "the S-augmented model must have exactly the base variables plus {s}"
                )));
            }
            (Role::Placed, base, derived, levels)
        }
    };
    if levels < 2 {
        return Err(CovError::input(format!("{s} needs at least 2 levels")));
    }
    let base_query = base_model
        .query()
        .ok_or_else(|| CovError::input("the base model has no query"))?
        .to_string();

    let cm = solve(&base_model, &opts.solve, backend).map_err(|e| CovError::Engine {
        message: "the base model (cm) could not be solved".into(),
        diagnostics: e.diagnostics,
    })?;
    let ca = average_bounds(&cm.result, s, levels)?;

    let (co, hint, aug_model) = match req.augmented {
        None => (CoStatus::NotApplicable, None, None),
        Some(aug) => {
            let aug = match aug.query() {
                None => with_query(aug, &base_query)?,
                Some(q) if q.trim() == base_query.trim() => aug.clone(),
                Some(q) => {
                    return Err(CovError::input(format!(
                        "the S-augmented model's query {q:?} differs from the base query {base_query:?}; cm, ca and co must bound the same query"
                    )))
                }
            };
            let mut so = opts.solve.clone();
            so.compile.relax_sides = false;
            let co = match solve(&aug, &so, backend) {
                Ok(solved) => CoStatus::Available(Box::new(solved)),
                Err(e) => {
                    let only_r = e.codes().contains(&"Q120");
                    CoStatus::Unavailable {
                        reason: if only_r {
                            format!(
                                "co unavailable in 2.0: in the S-augmented model the query does not satisfy OnlyR for the admissible partition (it depends on a left-side variable such as {s} through its observed distribution). That needs a data-weighted objective (proposal §5 B1 / §10.5), a future project."
                            )
                        } else {
                            "co unavailable in 2.0: the S-augmented model is not admissible (Conditions 1-2 with OnlyR) or could not be solved; see the diagnostics.".to_string()
                        },
                        diagnostics: e.diagnostics,
                    }
                }
            };
            let sides = &cm.compiled.model_used.sides;
            let hint = validity_hint(&aug, &base_model, s, &sides.left, &sides.right);
            (co, Some(hint), Some(aug))
        }
    };

    let at_data = match req.data {
        None => None,
        Some(j) => Some(
            compare_at(&cm.result, &ca, co.result(), j)
                .map_err(|e| CovError::input(format!("data: {e}")))?,
        ),
    };

    let audit = match (&aug_model, opts.samples) {
        (Some(aug), n) if n > 0 => match ScmSampler::new(aug) {
            Ok(sampler) => Some(run_audit(
                &sampler, &cm.result, &ca, &co, s, levels, n, opts.seed, backend,
            )),
            Err(e) => {
                notes.push(format!("The audits could not run: {e}"));
                None
            }
        },
        _ => None,
    };

    Ok(CovariateAnalysis {
        covariate: s.to_string(),
        levels,
        role,
        base_derived,
        base_model,
        cm,
        ca,
        co,
        hint,
        at_data,
        audit,
        notes,
    })
}

fn ratio(a: &Q, b: &Q) -> Option<f64> {
    if b.is_positive() {
        Some(num::to_f64(a) / num::to_f64(b))
    } else {
        None
    }
}

#[derive(Default)]
struct Mean(f64, usize);

impl Mean {
    fn add(&mut self, x: Option<f64>) {
        if let Some(x) = x {
            self.0 += x;
            self.1 += 1;
        }
    }
    fn get(&self) -> Option<f64> {
        (self.1 > 0).then(|| self.0 / self.1 as f64)
    }
}

#[allow(clippy::too_many_arguments)]
fn run_audit(
    sampler: &ScmSampler,
    cm: &BoundResult,
    ca: &AnyBoundResult,
    co: &CoStatus,
    s: &str,
    levels: u32,
    n: usize,
    seed: u64,
    backend: &dyn PolyBackend,
) -> Audit {
    let mut rng = Rng::new(seed);
    let co_result = co.result();
    let mut audit = Audit {
        requested: n,
        used: 0,
        rejected: 0,
        skipped: 0,
        seed,
        validity: ValidityAudit::default(),
        sharpness: co_result.map(|_| SharpnessAudit {
            gap_draws: 0,
            lower_gaps: 0,
            upper_gaps: 0,
            ca_narrower: 0,
            max_gap_lower: num::zero(),
            max_gap_upper: num::zero(),
            counterexample: None,
            narrower_counterexample: None,
        }),
        containment: Containment::default(),
        average_matches: 0,
    };
    let (mut w_co_cm, mut w_co_ca, mut w_ca_cm) =
        (Mean::default(), Mean::default(), Mean::default());
    let mut best_gap: Option<Q> = None;
    let mut worst_negative: Option<Q> = None;
    for i in 0..n {
        let mode = Mode::of_draw(i);
        let Some(draw) = sampler.draw(mode, &mut rng) else {
            audit.rejected += 1;
            continue;
        };
        let Ok(c) = compare_at(cm, ca, co_result, &draw.joint) else {
            audit.skipped += 1;
            continue;
        };
        audit.used += 1;
        let bad = |audit: &mut Audit, bound: &str, level: Option<u32>, value: &Q, truth: &Q| {
            if audit.validity.counterexample.is_none() {
                audit.validity.counterexample = Some(ValidityCounterexample {
                    bound: bound.to_string(),
                    level,
                    value: value.clone(),
                    truth: truth.clone(),
                    draw: i,
                    joint: draw.joint.clone(),
                    q: sampler.named_q(&draw.q),
                });
            }
        };
        // validity: conditional bounds
        for (level, w, iv) in &c.strata {
            let (Some(iv), false) = (iv, w.is_zero()) else {
                continue;
            };
            let Some(theta_s) = sampler.theta_given(&draw.q, s, *level) else {
                continue;
            };
            audit.validity.strata_checked += 1;
            if iv.lower > theta_s {
                audit.validity.conditional_violations += 1;
                bad(
                    &mut audit,
                    "conditional_lower",
                    Some(*level),
                    &iv.lower,
                    &theta_s,
                );
            } else if iv.upper < theta_s {
                audit.validity.conditional_violations += 1;
                bad(
                    &mut audit,
                    "conditional_upper",
                    Some(*level),
                    &iv.upper,
                    &theta_s,
                );
            }
        }
        let theta = &draw.theta;
        let check = |audit: &mut Audit, name: &str, iv: &Interval| -> bool {
            if iv.lower > *theta {
                bad(audit, &format!("{name}_lower"), None, &iv.lower, theta);
                true
            } else if iv.upper < *theta {
                bad(audit, &format!("{name}_upper"), None, &iv.upper, theta);
                true
            } else {
                false
            }
        };
        if check(&mut audit, "ca", &c.ca) {
            audit.validity.ca_violations += 1;
        }
        if check(&mut audit, "cm", &c.cm) {
            audit.validity.cm_violations += 1;
        }
        if let Some(coi) = &c.co {
            if check(&mut audit, "co", coi) {
                audit.validity.co_violations += 1;
            }
        }
        // symbolic average = numeric average
        if average_numeric(cm, s, levels, &draw.joint).is_ok_and(|a| a == c.ca) {
            audit.average_matches += 1;
        }
        // containment
        let k = &mut audit.containment;
        k.n += 1;
        k.ca_in_cm += usize::from(c.ca.within(&c.cm));
        if !c.ca.within(&c.cm) && k.ca_not_in_cm.is_none() {
            k.ca_not_in_cm = Some(OrderingExample {
                draw: i,
                joint: draw.joint.clone(),
                cm: c.cm.clone(),
                ca: c.ca.clone(),
            });
        }
        k.ca_eq_cm += usize::from(c.ca == c.cm);
        w_ca_cm.add(ratio(&c.ca.width(), &c.cm.width()));
        if let Some(coi) = &c.co {
            k.co_in_cm += usize::from(coi.within(&c.cm));
            k.co_in_ca += usize::from(coi.within(&c.ca));
            k.co_eq_ca += usize::from(*coi == c.ca);
            k.co_eq_cm += usize::from(*coi == c.cm);
            w_co_cm.add(ratio(&coi.width(), &c.cm.width()));
            w_co_ca.add(ratio(&coi.width(), &c.ca.width()));
        }
        // sharpness: gaps between ca and co
        if let (Some(sh), Some((gl, gu)), Some(coi)) = (&mut audit.sharpness, c.gaps(), &c.co) {
            if gl.is_positive() {
                sh.lower_gaps += 1;
            }
            if gu.is_positive() {
                sh.upper_gaps += 1;
            }
            if gl.is_positive() || gu.is_positive() {
                sh.gap_draws += 1;
            }
            if gl.is_negative() || gu.is_negative() {
                sh.ca_narrower += 1;
            }
            if gl > sh.max_gap_lower {
                sh.max_gap_lower = gl.clone();
            }
            if gu > sh.max_gap_upper {
                sh.max_gap_upper = gu.clone();
            }
            let total = num_traits::clamp_min(gl.clone(), num::zero())
                + num_traits::clamp_min(gu.clone(), num::zero());
            if total.is_positive() && best_gap.as_ref().is_none_or(|b| total > *b) {
                best_gap = Some(total);
                sh.counterexample = Some(SharpnessCounterexample {
                    draw: i,
                    joint: draw.joint.clone(),
                    q: sampler.named_q(&draw.q),
                    ca: c.ca.clone(),
                    co: coi.clone(),
                    gap_lower: gl.clone(),
                    gap_upper: gu.clone(),
                    co_attained: None,
                });
            }
            let min_gap = std::cmp::min(&gl, &gu);
            if min_gap.is_negative() && worst_negative.as_ref().is_none_or(|b| min_gap < b) {
                worst_negative = Some(min_gap.clone());
                sh.narrower_counterexample = Some(SharpnessCounterexample {
                    draw: i,
                    joint: draw.joint.clone(),
                    q: sampler.named_q(&draw.q),
                    ca: c.ca.clone(),
                    co: coi.clone(),
                    gap_lower: gl,
                    gap_upper: gu,
                    co_attained: None,
                });
            }
        }
    }
    let k = &mut audit.containment;
    k.width_co_cm = w_co_cm.get();
    k.width_co_ca = w_co_ca.get();
    k.width_ca_cm = w_ca_cm.get();
    // the co end of the sharpness counterexample is attained: exact LP at P_O (co-cert)
    if let (Some(sh), CoStatus::Available(solved)) = (&mut audit.sharpness, co) {
        if let Some(cx) = &mut sh.counterexample {
            cx.co_attained = attained(solved, cx, backend, false);
        }
        if co.is_sharp() {
            if let Some(cx) = &mut sh.narrower_counterexample {
                cx.co_attained = attained(solved, cx, backend, true);
            }
        }
    }
    audit
}

fn attained(
    solved: &Solved,
    cx: &SharpnessCounterexample,
    backend: &dyn PolyBackend,
    negative: bool,
) -> Option<CoAttained> {
    let lp = co_cert::BoundsLp::from_problem(solved.compiled.problem()).ok()?;
    let p = cx
        .joint
        .observables(&solved.result.observables, false)
        .ok()?;
    let dense = lp
        .dense_p(p.iter().map(|(k, v)| (k.as_str(), v.clone())))
        .ok()?;
    let side = if (negative && cx.gap_lower <= cx.gap_upper)
        || (!negative && cx.gap_lower >= cx.gap_upper)
    {
        Side::Lower
    } else {
        Side::Upper
    };
    let m = co_cert::mint_at(&lp, side, &dense, backend).ok()?;
    let q: Vec<(String, Q)> = lp
        .column_names
        .iter()
        .zip(&m.q)
        .filter(|(_, x)| !x.is_zero())
        .map(|(n, x)| (n.clone(), x.clone()))
        .collect();
    Some(CoAttained {
        side: side.as_str().to_string(),
        value: m.value,
        q,
    })
}

impl CovariateAnalysis {
    /// One-line summary of the containment pattern over the audit draws (or at the data).
    pub fn ordering(&self) -> String {
        match &self.audit {
            Some(a) => ordering_summary(&a.containment, self.co.result().is_some()),
            None => match &self.at_data {
                Some(c) => {
                    let mut parts = vec![if c.ca == c.cm {
                        "ca = cm".to_string()
                    } else if c.ca.within(&c.cm) {
                        "ca ⊊ cm".to_string()
                    } else {
                        "ca ⊄ cm".to_string()
                    }];
                    if let Some(co) = &c.co {
                        parts.push(rel("co", co, "ca", &c.ca));
                        parts.push(rel("co", co, "cm", &c.cm));
                    }
                    format!("at the data: {}", parts.join(", "))
                }
                None => "no data and no audit".into(),
            },
        }
    }

    /// The sharpness verdict of the audit and at the data (Prop. 2 made computational).
    pub fn sharpness_verdict(&self) -> String {
        let Some(co) = self.co.result() else {
            return match &self.co {
                CoStatus::NotApplicable => {
                    "not auditable: role ancillary (no S-augmented model)".into()
                }
                _ => "not auditable: co unavailable in 2.0".into(),
            };
        };
        let co_sharp = co.sharpness.label == SharpnessLabel::Sharp;
        let mut out = Vec::new();
        if let Some(c) = &self.at_data {
            if !self.co.constraints_checked() {
                out.push("no at-data sharpness verdict: co compatibility is unchecked because observable constraints were disabled".into());
            } else if !c.co_violations.is_empty() {
                out.push("no at-data sharpness verdict: the data violate co's observable constraints and are incompatible with the S-augmented model".into());
            } else if let Some((gl, gu)) = c.gaps() {
                if gl.is_positive() || gu.is_positive() {
                    out.push(format!(
                        "ca is not sharp at these data: gap = {} (lower), {} (upper)",
                        num::to_string(&gl),
                        num::to_string(&gu)
                    ));
                }
                if gl.is_negative() || gu.is_negative() {
                    out.push(format!("ca is narrower than co at these data: signed gaps = {} (lower), {} (upper); {}", num::to_string(&gl), num::to_string(&gu), if co_sharp { "ca is invalid here if the data are compatible with the S-augmented model" } else { "co is not guaranteed sharp, so this discrepancy alone does not establish invalidity" }));
                }
                if gl.is_zero() && gu.is_zero() && co_sharp {
                    out.push("ca is sharp at these data (ca = co, and co is sharp)".into());
                } else if gl.is_zero() && gu.is_zero() {
                    out.push("ca = co at these data, but co is not guaranteed sharp".into());
                }
            }
        }
        if let Some(a) = &self.audit {
            if let Some(sh) = &a.sharpness {
                if sh.ca_narrower > 0 {
                    let cx = sh
                        .narrower_counterexample
                        .as_ref()
                        .expect("negative gap has a witness");
                    out.push(format!(
                        "ca is narrower than co at {} of {} sampled distributions (signed gaps at exact witness: {} lower, {} upper): {}",
                        sh.ca_narrower,
                        a.used,
                        num::to_string(&cx.gap_lower),
                        num::to_string(&cx.gap_upper),
                        if co_sharp { "ca is not valid there because co is sharp" } else { "co is not guaranteed sharp; the discrepancy alone does not establish invalidity" }
                    ));
                }
                if sh.gap_draws > 0 {
                    out.push(format!(
                        "ca is not sharp: ca is strictly wider than co at {} of {} sampled distributions (largest gap {} lower, {} upper; exact counterexample in the audit)",
                        sh.gap_draws,
                        a.used,
                        num::to_string(&sh.max_gap_lower),
                        num::to_string(&sh.max_gap_upper)
                    ));
                }
                if a.used > 0 && a.containment.co_eq_ca == a.used && co_sharp {
                    out.push(format!(
                        "ca = co at all {} sampled distributions: consistent with ca sharp (uniformly sharp conditional bounds, Prop. 2), not a proof",
                        a.used
                    ));
                } else if a.used > 0 && a.containment.co_eq_ca == a.used {
                    out.push(
                        "no gap between ca and co at the samples, but co is not guaranteed sharp"
                            .into(),
                    );
                }
            }
        }
        if out.is_empty() {
            "no data and no samples".into()
        } else {
            out.join("; ")
        }
    }

    /// The validity verdict (hint and audit).
    pub fn validity_verdict(&self) -> String {
        match self.role {
            Role::Ancillary => format!(
                "role ancillary: ca is valid if the base model holds conditional on every level of {} (pointwise validity, Prop. 1); not checked",
                self.covariate
            ),
            Role::Placed => {
                let hint = self.hint.as_ref().map_or("", |h| {
                    if h.holds {
                        "graphical hint holds (hint, not a guarantee)"
                    } else {
                        "graphical hint fails (hint, not a guarantee)"
                    }
                });
                let audit = match &self.audit {
                    None => "no audit".to_string(),
                    Some(a) => match &a.validity.counterexample {
                        None => format!(
                            "checked by audit: no counterexample in {} sampled distributions ({} strata)",
                            a.used, a.validity.strata_checked
                        ),
                        Some(cx) => format!(
                            "counterexample found: {}{} = {} but the true value is {} (draw {})",
                            cx.bound,
                            cx.level.map_or(String::new(), |l| format!(" at {} = {l}", self.covariate)),
                            num::to_string(&cx.value),
                            num::to_string(&cx.truth),
                            cx.draw
                        ),
                    },
                };
                format!("{hint}; {audit}")
            }
        }
    }
}

fn rel(a: &str, x: &Interval, b: &str, y: &Interval) -> String {
    if x == y {
        format!("{a} = {b}")
    } else if x.within(y) {
        format!("{a} ⊊ {b}")
    } else {
        format!("{a} ⊄ {b}")
    }
}

/// A one-line summary of containment counts, e.g. `co = ca ⊊ cm (strict at 40/60); …`.
pub fn ordering_summary(k: &Containment, with_co: bool) -> String {
    let n = k.n;
    if n == 0 {
        return "no usable samples".into();
    }
    let frac = |m: usize| {
        if m == n {
            "all".to_string()
        } else {
            format!("{m}/{n}")
        }
    };
    let mut parts = Vec::new();
    if with_co {
        parts.push(format!("co ⊆ cm at {}", frac(k.co_in_cm)));
        parts.push(format!("co ⊆ ca at {}", frac(k.co_in_ca)));
    }
    parts.push(format!("ca ⊆ cm at {}", frac(k.ca_in_cm)));
    if with_co {
        parts.push(format!("co = ca at {}", frac(k.co_eq_ca)));
        parts.push(format!("co = cm at {}", frac(k.co_eq_cm)));
    }
    parts.push(format!("ca = cm at {}", frac(k.ca_eq_cm)));
    parts.join("; ")
}

/// Values of the observables of `b` at `joint`, for callers that evaluate bounds themselves.
pub fn observables_at(b: &BoundResult, joint: &Joint) -> Result<BTreeMap<String, Q>, String> {
    joint.observables(&b.observables, false)
}
