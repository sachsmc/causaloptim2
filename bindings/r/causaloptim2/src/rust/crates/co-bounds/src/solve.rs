//! The solve pipeline: `.cobound` model → co-lp construction (sides, response types, OnlyR,
//! `P`, α, `B`/`d`, merged columns) → dual H-representations → vertex enumeration (backend) →
//! canonical bound terms (max of lower terms, min of upper terms) → observable constraints →
//! bound result with sharpness and provenance. Every intermediate is kept in [`Solved`] (D11).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
use std::time::Instant;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
use web_time::Instant;

use co_lp::{CompileOptions, Compiled, Diagnostic};
use co_model::Model;
use co_query::Severity;
use serde_json::{json, Map, Value};

use crate::ast::{
    Bound, BoundKind, BoundResult, ModelUsed, Observable, ObservableDict, Provenance, Relaxation,
    Sharpness, SharpnessLabel, SharpnessReason, Term, SCHEMA_VERSION, SCHEMA_VERSION_1_1,
    SCHEMA_VERSION_1_2, SCHEMA_VERSION_1_3,
};
use crate::backend::{Generators, HMatrix, PolyBackend, Redundancy};
use crate::dual::{DualProblem, Side};
use crate::hash::model_hash;
use crate::normalize::Domain;
use crate::num::Q;
use crate::observable::{
    observable_constraints, observable_constraints_from_dual, ObservableConstraints,
};

/// Diagnostic codes added by co-bounds (`B3xx`).
pub mod codes {
    /// `B301`: the polyhedral backend failed.
    pub const BACKEND_FAILED: &str = "B301";
    /// `B302`: a dual polyhedron has no vertex (the primal LP is infeasible for every `p`,
    /// e.g. contradictory constraints).
    pub const NO_VERTEX: &str = "B302";
    /// `B303`: the model has no query, so there is nothing to bound.
    pub const NO_QUERY: &str = "B303";
    /// `B304`: the canonical model (hash) could not be built.
    pub const HASH_FAILED: &str = "B304";
    /// `B305`: the constraints are contradictory (no response-type distribution satisfies
    /// them).
    pub const INFEASIBLE_CONSTRAINTS: &str = "B305";
    /// `B306`: hyperarc construction exceeded its work limit or overflowed.
    pub const HYPERARC_LIMIT: &str = "B306";
    /// `B307`: hyperarc encoding requested for a model with symbolic parameters.
    pub const HYPERARC_PARAMETERS: &str = "B307";
    /// `W302`: dominance pruning skipped because its work budget was exceeded.
    pub const PRUNING_BUDGET: &str = "W302";
    /// `Q121`: a probability constraint with symbolic parameters (card X2; the bound-result
    /// schema 1.0 has no parameter coefficients).
    pub const PARAMETERS_UNSUPPORTED: &str = "Q121";
}

/// Options of [`solve`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolveOptions {
    /// Construction options (column merging, side relaxation, limits).
    pub compile: CompileOptions,
    /// Compute the observable constraints (V→H of the columns of `P`).
    pub observable_constraints: bool,
    /// `provenance.created`, if wanted (RFC 3339 text; omitted by default for reproducible
    /// output).
    pub created: Option<String>,
    /// Redundancy removal of the dual H-representations before vertex enumeration (1.x
    /// `redundant`; default [`Redundancy::Duplicates`], see
    /// `spec/decisions/backend-selection.md`). Recorded in `provenance.options`.
    pub redundancy: Redundancy,
    /// Reduce full response types into side-specific hyperarc fibers. None disables it;
    /// Some(limit) bounds full-type × left-configuration evaluations.
    pub hyperarc_max_work: Option<u64>,
    /// Remove terms dominated over the feasible observable domain (default true).
    pub prune: bool,
    /// Maximum estimated dense rational LP cells across both sides. This is a
    /// work estimate, not a timeout; `u64::MAX` lifts the cap.
    pub prune_budget: u64,
}

/// Default maximum estimated dominance LP matrix cells per solve.
pub const DEFAULT_PRUNE_BUDGET: u64 = 4_000_000;

impl Default for SolveOptions {
    fn default() -> Self {
        SolveOptions {
            compile: CompileOptions::default(),
            observable_constraints: true,
            created: None,
            redundancy: Redundancy::default(),
            hyperarc_max_work: None,
            prune: true,
            prune_budget: DEFAULT_PRUNE_BUDGET,
        }
    }
}

// Estimate dense dominance LP entries before witnesses and term deletions.
// One additional feasibility LP may be needed. Overflow safely exceeds the
// default budget.
fn pruning_work(terms: usize, columns: usize, constraints: usize) -> u64 {
    let m = terms as u64;
    let n = columns as u64;
    let rows = n
        .saturating_add(1)
        .saturating_add(constraints as u64)
        .saturating_add(m.saturating_sub(1));
    rows.saturating_mul(n.saturating_add(2)).saturating_mul(m)
}

/// A failed solve: structured diagnostics (errors first).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolveError {
    /// The diagnostics.
    pub diagnostics: Vec<Diagnostic>,
}

impl SolveError {
    fn one(code: &str, message: impl Into<String>) -> SolveError {
        SolveError {
            diagnostics: vec![Diagnostic::error(code, message)],
        }
    }

    /// The codes of all diagnostics.
    pub fn codes(&self) -> Vec<&str> {
        self.diagnostics.iter().map(|d| d.code.as_str()).collect()
    }
}

impl std::fmt::Display for SolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for d in &self.diagnostics {
            writeln!(f, "{} [{:?}]: {}", d.code, d.severity, d.message)?;
        }
        Ok(())
    }
}

impl std::error::Error for SolveError {}

/// One side of the dual: the polyhedron, its generators and the vertex → term map.
#[derive(Clone, Debug)]
pub struct DualSide {
    /// The dual polyhedron.
    pub problem: DualProblem,
    /// Its generators (backend order).
    pub generators: Generators,
    /// For each vertex, the index of its term in `unpruned_bound`.
    pub term_of_vertex: Vec<usize>,
    /// The canonical bound before dominance pruning.
    pub unpruned_bound: Bound,
    /// For each unpruned term, its result-bound index, or None if removed.
    pub old_to_new: Vec<Option<usize>>,
    /// Indices of retained terms in `unpruned_bound`.
    pub kept_indices: Vec<usize>,
    /// The library that enumerated the vertices (`"cddlib"`, `"lrslib"`).
    pub enumerated_by: &'static str,
    /// Rows of the dual H-representation the backend enumerated (after redundancy removal).
    pub rows_enumerated: usize,
}

impl DualSide {
    /// Result-bound term index for a vertex, or None when its term was pruned.
    pub fn result_term_of_vertex(&self, vertex: usize) -> Option<usize> {
        self.term_of_vertex
            .get(vertex)
            .and_then(|&old| self.old_to_new.get(old).copied().flatten())
    }
}

/// Wall-clock time of each stage.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timings {
    /// Model → LP (co-lp).
    pub compile: Duration,
    /// Lower-bound vertex enumeration.
    pub enumerate_lower: Duration,
    /// Upper-bound vertex enumeration.
    pub enumerate_upper: Duration,
    /// Observable constraints (V→H).
    pub observable_constraints: Duration,
    /// Everything in [`solve`].
    pub total: Duration,
}

/// A solved model with every intermediate.
#[derive(Clone, Debug)]
pub struct Solved {
    /// The bound result.
    pub result: BoundResult,
    /// The construction stage.
    pub compiled: Compiled,
    /// Side-specific hyperarc problems and full-type fiber mappings, when enabled.
    pub hyperarc: Option<co_lp::HyperarcEncoding>,
    /// The observable domain (identities used for canonical terms).
    pub domain: Domain,
    /// Lower-bound dual.
    pub lower: DualSide,
    /// Upper-bound dual.
    pub upper: DualSide,
    /// The observable constraints, if computed.
    pub observable: Option<ObservableConstraints>,
    /// Warnings and information from all stages.
    pub diagnostics: Vec<Diagnostic>,
    /// Stage timings.
    pub timings: Timings,
}

fn theorem(code: &str) -> Option<&'static str> {
    Some(match code {
        "conditions_hold" => "CausalOptim.Bound.proposition4_tight",
        "only_r_holds" => "CausalOptim.Query.AtomicQuery.proposition3",
        "r_confounding_added" => "CausalOptim.Bound.proposition4_valid",
        "l_confounding_added" => "CausalOptim.LR.condObs_realizable",
        _ => return None,
    })
}

/// The sharpness reason of a non-default observation regime (Tier A2): the data are a linear
/// map `m = K p` (plus experimental rows `α_j q = e_j`), so the feasible set is
/// `{q ∈ Δ : M q = m}` and Prop. 4 carries over (Lean L1, `CausalOptim/Observation.lean`).
fn regime_reason(compiled: &Compiled, regime: co_model::Regime) -> SharpnessReason {
    let p = &compiled.problem().p;
    let n_arm = p.rows.iter().filter(|o| !o.intervention.is_empty()).count();
    let n_obs = p.rows.len() - n_arm;
    let (theorem, what) = if n_arm > 0 {
        (
            "CausalOptim.Bound.proposition4Fused_tight",
            format!(
                "{n_obs} observational and {n_arm} experimental observables: the observational data are a linear map of p(W_R | W_L) and each experimental cell p{{O(V = v) = o}} is an equality row α_j q = e_j of an OnlyR event (data fusion)"
            ),
        )
    } else {
        (
            "CausalOptim.Bound.proposition4Obs_tight",
            format!(
                "{n_obs} observables, each a sum of cells of p(W_R | W_L) within one conditioning stratum (a linear observation map m = K p)"
            ),
        )
    };
    // Selection is covered only through the 1.x assumption that makes it a missing-cells map;
    // L1 does not cover data known only conditionally on the selection (comment on card X1).
    let selection = if regime == co_model::Regime::Selection {
        " Selection follows the causaloptim 1.x assumption: the selected cells p{W_R = w_R, S = s | W_L = w_L} are known as population probabilities, so the regime is the joint table with the unselected cells missing; data known only conditionally on the selection (P(. | S = s) with P(S = s) unknown) are not covered."
    } else {
        ""
    };
    // With right-side confounding added (Corollary 2), Prop. 4 holds for the relaxed model only:
    // the bounds stay valid for the drawn model but need not be attained.
    let relaxed = compiled
        .sharpness_reasons
        .iter()
        .any(|c| c == "r_confounding_added");
    let attained = if relaxed {
        "valid for every compatible m; attained by the model with the added right-side confounding, but not necessarily by the drawn model (see r_confounding_added)"
    } else {
        "valid and attained for every compatible m"
    };
    SharpnessReason {
        code: "regime_linear_map".into(),
        message: format!(
            "Observation regime with {what}. The bounds are the extremes of the query over {{q in the simplex : M q = m}}, {attained} (Prop. 4 for linear observation maps).{selection}"
        ),
        theorem: Some(theorem.to_string()),
        details: None,
    }
}

fn join(v: &[String]) -> String {
    v.join(", ")
}

fn sharpness(compiled: &Compiled, mu: &co_model::ModelUsed, regime: co_model::Regime) -> Sharpness {
    let mut reasons = Vec::new();
    let added = |side: co_model::Side| -> Vec<String> {
        mu.latent_sets_added
            .iter()
            .filter(|a| a.side == side)
            .map(|a| format!("{{{}}}", join(&a.members)))
            .collect()
    };
    let sides = format!(
        "Left side {{{}}}, right side {{{}}}.",
        join(&mu.sides.left),
        join(&mu.sides.right)
    );
    let mut codes: Vec<&str> = compiled
        .sharpness_reasons
        .iter()
        .map(String::as_str)
        .filter(|c| *c != "only_r_holds" && *c != "regime_linear_map")
        .collect();
    codes.dedup();
    for code in codes {
        let message = match code {
            "conditions_hold" => format!(
                "{sides} Conditions 1-4 hold for the drawn model: no edge from the right side to the left side, no latent set spans both sides, and the per-side merge of the latent sets adds no confounding."
            ),
            "r_confounding_added" => format!(
                "{sides} The per-side merge of Conditions 3-4 adds right-side confounding the drawn model does not assert ({}); the bounds are valid for the drawn model but may not be attained (Corollary 2).",
                join(&added(co_model::Side::Right))
            ),
            "l_confounding_added" => format!(
                "{sides} The per-side merge adds left-side confounding the drawn model does not assert ({}); this changes neither the bounds nor their sharpness: the bounds are conditional on the left side, Prop. 4 attains them with independent (uniform) left-side response functions, and the missing confounding only implies testable constraints on the distribution of the left side, which the bounds do not use.",
                join(&added(co_model::Side::Left))
            ),
            other => format!("{sides} {other}."),
        };
        reasons.push(SharpnessReason {
            code: code.to_string(),
            message,
            theorem: theorem(code).map(str::to_string),
            details: None,
        });
    }
    if !compiled.only_r.is_empty() {
        let syntactic = compiled.only_r.iter().all(|c| c.check.syntactic);
        reasons.push(SharpnessReason {
            code: "only_r_holds".into(),
            message: if syntactic {
                "Every probability in the query depends only on the right-side response functions (Conditions 5-6 hold syntactically; checked exactly by enumeration).".into()
            } else {
                "Every probability in the query depends only on the right-side response functions: the exact OnlyR check holds although the syntactic Conditions 5-6 do not.".into()
            },
            theorem: theorem("only_r_holds").map(str::to_string),
            details: None,
        });
    }
    if compiled
        .sharpness_reasons
        .iter()
        .any(|c| c == "regime_linear_map")
    {
        reasons.push(regime_reason(compiled, regime));
    }
    let label = if compiled
        .sharpness_reasons
        .iter()
        .any(|c| c == "r_confounding_added")
    {
        SharpnessLabel::ValidNotGuaranteedSharp
    } else {
        SharpnessLabel::Sharp
    };
    Sharpness { label, reasons }
}

/// What [`enumerate`] produced for one side.
struct Enumerated {
    problem: DualProblem,
    generators: Generators,
    library: &'static str,
    rows: usize,
}

fn enumerate(
    lp: &co_lp::LinearProblem,
    side: Side,
    redundancy: Redundancy,
    backend: &dyn PolyBackend,
) -> Result<Enumerated, SolveError> {
    let problem = DualProblem::new(lp, side);
    let fail = |what: &str, e: crate::backend::BackendError| {
        SolveError::one(
            codes::BACKEND_FAILED,
            format!(
                "{} {what} of the {} bound failed: {e}",
                backend.name(),
                side.as_str()
            ),
        )
    };
    let reduced;
    let h = match redundancy {
        Redundancy::None => &problem.h,
        Redundancy::Duplicates => {
            reduced = problem.h.without_duplicate_rows();
            &reduced
        }
        Redundancy::Full => {
            reduced = backend
                .canonicalize_h(&problem.h)
                .map_err(|e| fail("redundancy removal", e))?;
            &reduced
        }
    };
    let rows = h.rows.len();
    let (generators, library) = backend
        .h_to_v_with_library(h)
        .map_err(|e| fail("vertex enumeration", e))?;
    if generators.points.is_empty() {
        return Err(SolveError::one(
            codes::NO_VERTEX,
            format!(
                "The dual polyhedron of the {} bound has no vertex: the linear program is infeasible for every distribution of the observables (check the constraints).",
                side.as_str()
            ),
        ));
    }
    Ok(Enumerated {
        problem,
        generators,
        library,
        rows,
    })
}

/// The bound of one side: canonical terms of the dual vertices, sorted and deduplicated.
fn terms(e: Enumerated, domain: &Domain) -> (Bound, DualSide) {
    let Enumerated {
        problem,
        generators,
        library,
        rows,
    } = e;
    let mut keyed: Vec<(Term, usize)> = Vec::with_capacity(generators.points.len());
    for (k, y) in generators.points.iter().enumerate() {
        let mut v = problem.term_of(y);
        domain.reduce(&mut v);
        let (c, coeffs) = domain.sparse(&v);
        keyed.push((
            Term {
                constant: crate::ast::Rat(c),
                coefficients: coeffs,
                parameter_coefficients: BTreeMap::new(),
                label: None,
                active: None,
            },
            k,
        ));
    }
    keyed.sort_by(|a, b| a.0.sort_key().cmp(&b.0.sort_key()));
    let mut terms: Vec<Term> = Vec::new();
    let mut term_of_vertex = vec![0usize; generators.points.len()];
    for (t, k) in keyed {
        if terms
            .last()
            .is_some_and(|l: &Term| l.constant == t.constant && l.coefficients == t.coefficients)
        {
            term_of_vertex[k] = terms.len() - 1;
        } else {
            term_of_vertex[k] = terms.len();
            terms.push(t);
        }
    }
    let kind = match problem.side {
        Side::Lower => BoundKind::Max,
        Side::Upper => BoundKind::Min,
    };
    let bound = Bound { kind, terms };
    let kept_indices = (0..bound.terms.len()).collect::<Vec<_>>();
    let old_to_new = kept_indices.iter().copied().map(Some).collect();
    (
        bound.clone(),
        DualSide {
            problem,
            generators,
            term_of_vertex,
            unpruned_bound: bound,
            old_to_new,
            kept_indices,
            enumerated_by: library,
            rows_enumerated: rows,
        },
    )
}

fn joint_term(
    a: &crate::sensitivity::JointAffine,
    s: &crate::sensitivity::Sensitivity,
    domain: &Domain,
) -> Term {
    let mut v = std::iter::once(a.constant.clone())
        .chain(a.observables.iter().cloned())
        .collect::<Vec<_>>();
    domain.reduce(&mut v);
    let (constant, coefficients) = domain.sparse(&v);
    Term {
        constant: crate::ast::Rat(constant),
        coefficients,
        parameter_coefficients: s
            .parameters
            .iter()
            .zip(&a.parameters)
            .filter(|(_, c)| !num_traits::Zero::is_zero(*c))
            .map(|(p, c)| (p.name.clone(), crate::ast::Rat(c.clone())))
            .collect(),
        label: None,
        active: None,
    }
}

fn joint_terms(
    e: Enumerated,
    domain: &Domain,
    s: &crate::sensitivity::Sensitivity,
) -> (Bound, DualSide) {
    let Enumerated {
        problem,
        generators,
        library,
        rows,
    } = e;
    let lp = s.compiled.problem();
    let mut keyed: Vec<_> = generators
        .points
        .iter()
        .enumerate()
        .map(|(i, y)| {
            (
                joint_term(
                    &crate::sensitivity::image(lp, &problem, &s.parameters, y),
                    s,
                    domain,
                ),
                i,
            )
        })
        .collect();
    keyed.sort_by(|a, b| a.0.sort_key().cmp(&b.0.sort_key()));
    let mut ts: Vec<Term> = Vec::new();
    let mut mapping = vec![0; generators.points.len()];
    for (t, i) in keyed {
        if ts.last().is_none_or(|x| x.sort_key() != t.sort_key()) {
            ts.push(t);
        }
        mapping[i] = ts.len() - 1;
    }
    let kind = if problem.side == Side::Lower {
        BoundKind::Max
    } else {
        BoundKind::Min
    };
    let bound = Bound { kind, terms: ts };
    let kept_indices = (0..bound.terms.len()).collect::<Vec<_>>();
    let old_to_new = kept_indices.iter().copied().map(Some).collect();
    (
        bound.clone(),
        DualSide {
            problem,
            generators,
            term_of_vertex: mapping,
            unpruned_bound: bound,
            old_to_new,
            kept_indices,
            enumerated_by: library,
            rows_enumerated: rows,
        },
    )
}

/// Observable dictionary as stored in a bound result.
pub fn observable_dict(problem: &co_lp::LinearProblem) -> ObservableDict {
    ObservableDict(
        problem
            .p
            .rows
            .iter()
            .map(|o| {
                (
                    o.symbol.clone(),
                    Observable {
                        event: o.event.clone(),
                        given: o.given.clone(),
                        intervention: o.intervention.clone(),
                        display: Some(o.display.clone()),
                    },
                )
            })
            .collect(),
    )
}

/// Stratum sums proved equal to one on the compiled observable domain.
pub fn normalized_observable_groups(problem: &co_lp::LinearProblem) -> Vec<Vec<String>> {
    let symbols = problem.p.rows.iter().map(|o| o.symbol.clone()).collect();
    let domain = Domain::from_columns(symbols, &problem.p.columns);
    normalized_groups_on_domain(problem, &domain)
}

fn normalized_groups_on_domain(
    problem: &co_lp::LinearProblem,
    domain: &Domain,
) -> Vec<Vec<String>> {
    let givens: Vec<String> = problem.p.rows.iter().map(|o| o.stratum_key()).collect();
    let strata = crate::observable::strata(&givens);
    let mut groups = Vec::new();
    for s in 0..strata.iter().copied().max().map_or(0, |x| x + 1) {
        let mut identity = vec![crate::num::zero(); strata.len() + 1];
        identity[0] = -crate::num::one();
        let mut group = Vec::new();
        for (i, row) in problem.p.rows.iter().enumerate() {
            if strata[i] == s {
                identity[i + 1] = crate::num::one();
                group.push(row.symbol.clone());
            }
        }
        if domain.is_identity(&identity) {
            groups.push(group);
        }
    }
    groups
}

/// `{q ≥ 0, 1ᵀq = 1, B q (≤|=) d}` in cdd convention.
fn constrained_simplex(lp: &co_lp::LinearProblem) -> HMatrix {
    let n = lp.n_cols();
    let mut rows = Vec::new();
    let mut linearity = BTreeSet::new();
    for j in 0..n {
        let mut r = vec![crate::num::zero(); n + 1];
        r[j + 1] = crate::num::one();
        rows.push(r);
    }
    let mut r = vec![crate::num::one(); n + 1];
    r[0] = crate::num::int(-1);
    linearity.insert(rows.len());
    rows.push(r);
    for c in &lp.constraint_rows {
        // b·q (≤|=) d  ->  d - b·q (≥|=) 0
        let mut r = Vec::with_capacity(n + 1);
        r.push(c.d.constant.0.clone());
        r.extend(c.b.iter().map(|x| -x.0.clone()));
        if c.rel == co_lp::RowRel::Eq {
            linearity.insert(rows.len());
        }
        rows.push(r);
    }
    HMatrix {
        dim: n,
        rows,
        linearity,
    }
}

/// Solve a model: symbolic lower and upper bounds with every intermediate.
pub fn solve(
    model: &Model,
    opts: &SolveOptions,
    backend: &dyn PolyBackend,
) -> Result<Solved, SolveError> {
    let t0 = Instant::now();
    let hash = model_hash(model.document())
        .map_err(|e| SolveError::one(codes::HASH_FAILED, e.to_string()))?;
    let compiled = co_lp::compile(model, &opts.compile).map_err(|e| SolveError {
        diagnostics: e.diagnostics,
    })?;
    let t_compile = t0.elapsed();
    let Some(query) = model.query() else {
        return Err(SolveError::one(
            codes::NO_QUERY,
            "The model has no query, so there is nothing to bound.",
        ));
    };
    let problem = compiled.problem();
    if problem.objective.is_none() {
        return Err(SolveError::one(
            codes::NO_QUERY,
            "The model has no query, so there is nothing to bound.",
        ));
    }
    let parameterized = !model.parameters().is_empty();

    let symbols: Vec<String> = problem.p.rows.iter().map(|o| o.symbol.clone()).collect();
    let domain0 = Domain::from_columns(symbols, &problem.p.columns);
    let givens: Vec<String> = problem.p.rows.iter().map(|o| o.stratum_key()).collect();
    // Preserve each actual stratum sum, rather than its RREF (which mixes strata).
    // Test the identity on P itself, including missing cells and experimental arms.
    let normalized_groups = normalized_groups_on_domain(problem, &domain0);
    let has_rows = !problem.constraint_rows.is_empty();
    let backend_err = |what: &str, e: crate::backend::BackendError| {
        SolveError::one(
            codes::BACKEND_FAILED,
            format!("{} {what} failed: {e}", backend.name()),
        )
    };
    if has_rows && !parameterized {
        let feasible = backend
            .is_feasible(&constrained_simplex(problem))
            .map_err(|e| backend_err("feasibility check", e))?;
        if !feasible {
            return Err(SolveError::one(
                codes::INFEASIBLE_CONSTRAINTS,
                "No distribution of the response types satisfies the constraints together, so no distribution of the observables is compatible with the model.",
            ));
        }
    }

    if parameterized && opts.hyperarc_max_work.is_some() {
        return Err(SolveError::one(
            codes::HYPERARC_PARAMETERS,
            "Hyperarc encoding is not supported for a model with symbolic parameters: the side-specific hyperarc duals do not carry the full-LP coordinates the sensitivity construction needs. Solve without hyperarc, or drop the parameters.",
        ));
    }
    let hyperarc = opts
        .hyperarc_max_work
        .map(|limit| {
            compiled.hyperarc_encoding(limit).map_err(|e| {
                SolveError::one(
                    codes::HYPERARC_LIMIT,
                    format!("Hyperarc encoding failed: {e}"),
                )
            })
        })
        .transpose()?;
    let lower_lp = hyperarc.as_ref().map_or(problem, |h| &h.lower);
    let upper_lp = hyperarc.as_ref().map_or(problem, |h| &h.upper);
    let t1 = Instant::now();
    let lower_e = enumerate(lower_lp, Side::Lower, opts.redundancy, backend)?;
    let t_lower = t1.elapsed();
    let t2 = Instant::now();
    let upper_e = enumerate(upper_lp, Side::Upper, opts.redundancy, backend)?;
    let t_upper = t2.elapsed();

    let t3 = Instant::now();
    let sensitivity = if parameterized {
        Some(
            crate::sensitivity::from_enumerated(
                model,
                compiled.clone(),
                &lower_e.problem,
                &lower_e.generators,
                &upper_e.problem,
                &upper_e.generators,
                backend,
            )
            .map_err(|e| match e {
                crate::sensitivity::SensitivityError::Infeasible => SolveError::one(
                    codes::INFEASIBLE_CONSTRAINTS,
                    "No jointly feasible observable and parameter values",
                ),
                other => SolveError::one(codes::BACKEND_FAILED, other.to_string()),
            })?,
        )
    } else {
        None
    };
    let (observable, domain) = if !opts.observable_constraints || parameterized {
        (None, domain0)
    } else if has_rows {
        let (oc, d) = observable_constraints_from_dual(
            &domain0,
            &givens,
            &lower_e.problem,
            &lower_e.generators,
            backend,
        )
        .map_err(|e| backend_err("redundancy removal of the observable constraints", e))?;
        (Some(oc), d)
    } else {
        let oc = observable_constraints(&domain0, &givens, &problem.p.columns, backend)
            .map_err(|e| backend_err("V→H of the observable polytope", e))?;
        (Some(oc), domain0)
    };
    let t_obs = t3.elapsed();
    let libraries: BTreeSet<&str> = [lower_e.library, upper_e.library].into();
    // Pruning runs over the observable polytope only and does not handle
    // `parameter_coefficients` or the joint (observable, δ) domain, so it is skipped for
    // parameterised models; provenance records what actually ran.
    let mut prune_effective = opts.prune && !parameterized;
    let (mut lower_bound, mut lower) = if let Some(s) = &sensitivity {
        joint_terms(lower_e, &domain, s)
    } else {
        terms(lower_e, &domain)
    };
    let (mut upper_bound, mut upper) = if let Some(s) = &sensitivity {
        joint_terms(upper_e, &domain, s)
    } else {
        terms(upper_e, &domain)
    };
    let estimated_prune_work = pruning_work(
        lower_bound.terms.len(),
        lower_lp.n_cols(),
        lower_lp.constraint_rows.len(),
    )
    .saturating_add(pruning_work(
        upper_bound.terms.len(),
        upper_lp.n_cols(),
        upper_lp.constraint_rows.len(),
    ));
    let pruning_skipped_budget = prune_effective && estimated_prune_work > opts.prune_budget;
    if pruning_skipped_budget {
        // Decide for both sides before modifying either; never return a
        // partially pruned pair with misleading provenance.
        prune_effective = false;
    }
    if prune_effective {
        for (bound, side, lp) in [
            (&mut lower_bound, &mut lower, lower_lp),
            (&mut upper_bound, &mut upper, upper_lp),
        ] {
            let pruned = crate::dominance::prune_bound(bound, lp, backend)
                .map_err(|e| backend_err("dominance pruning", e))?;
            *bound = pruned.bound;
            side.kept_indices = pruned.kept_indices;
            side.old_to_new = pruned.old_to_new;
        }
    }

    let observables = observable_dict(problem);
    let model_used: ModelUsed = serde_json::to_value(&compiled.model_used)
        .ok()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    let mut options = Map::new();
    options.insert("merge_columns".into(), json!(opts.compile.merge_columns));
    options.insert("relax_sides".into(), json!(opts.compile.relax_sides));
    options.insert("prune".into(), json!(prune_effective));
    if pruning_skipped_budget {
        options.insert("prune_skipped_reason".into(), json!("budget_exceeded"));
    }
    if opts.prune_budget != DEFAULT_PRUNE_BUDGET {
        options.insert("prune_budget".into(), json!(opts.prune_budget));
    }
    options.insert("hyperarc".into(), json!(opts.hyperarc_max_work.is_some()));
    if let Some(limit) = opts.hyperarc_max_work {
        options.insert("hyperarc_max_work".into(), json!(limit));
    }
    // how the vertices were enumerated (does not change the bounds)
    options.insert("backend".into(), json!(backend.name()));
    options.insert("redundancy".into(), json!(opts.redundancy.as_str()));
    let libraries: Vec<&str> = libraries.into_iter().collect();
    let sharpness_value = {
        let mut s = sharpness(&compiled, &compiled.model_used, model.observation().regime);
        if sensitivity.is_some() {
            for reason in &mut s.reasons {
                if reason.theorem.is_some() {
                    reason.message.push_str(" This theorem reference concerns the underlying model. Weak duality for parameterized rows is covered separately by the pointwise certificate theorems, not by verification of engine enumeration or serialization.");
                }
            }
            s.reasons.push(SharpnessReason {
                code: "parameters_pointwise".into(),
                message: "For each fixed parameter value θ with a nonempty feasible set, Lean's dual_certificate_le_lowerBound and upperBound_le_dual_certificate validate any feasible dual certificate using d(θ); ≤ rows are negated to the Lean ≥ convention and equalities encoded as opposite inequalities. Engine enumeration, its completeness, joint-domain projection and Rust certificate serialization are not verified. Sharpness additionally depends on enumeration and the other reasons above.".into(),
                theorem: Some("CausalOptim.Bound.dual_certificate_le_lowerBound".into()),
                details: None,
            });
        }
        s
    };
    // The relaxation report (schema 1.3, card X3), only when the model used differs from the
    // drawn one; its label is the sharpness label (both decided by Condition 4 alone).
    let relaxation: Option<Relaxation> = compiled.relaxation.relaxed().then(|| {
        serde_json::to_value(&compiled.relaxation)
            .and_then(serde_json::from_value::<Relaxation>)
            .expect("the co-model relaxation report has the bound-result shape")
    });
    if let Some(r) = &relaxation {
        debug_assert_eq!(r.label, sharpness_value.label, "relaxation label");
    }
    let result = BoundResult {
        schema: None,
        schema_version: if relaxation.is_some() {
            SCHEMA_VERSION_1_3
        } else if parameterized {
            SCHEMA_VERSION_1_2
        } else if problem.p.rows.iter().any(|o| !o.intervention.is_empty()) {
            SCHEMA_VERSION_1_1
        } else {
            SCHEMA_VERSION
        }
        .to_string(),
        query: query.to_string(),
        query_expanded: compiled.query_expanded.clone(),
        constraints: model.constraints().to_vec(),
        lower: lower_bound,
        upper: upper_bound,
        observable_constraints: observable
            .as_ref()
            .map(|o| o.listed(&domain))
            .unwrap_or_default(),
        parameters: sensitivity
            .as_ref()
            .map(|s| {
                s.parameters
                    .iter()
                    .map(|p| {
                        (
                            p.name.clone(),
                            crate::ast::ParameterRange {
                                lower: crate::ast::Rat(p.lower.clone()),
                                upper: crate::ast::Rat(p.upper.clone()),
                            },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
        joint_domain: sensitivity.as_ref().map(|s| {
            s.domain
                .iter()
                .map(|c| {
                    let a = &c.expression;
                    let mut t = Term::new(
                        a.constant.clone(),
                        s.observables
                            .iter()
                            .cloned()
                            .zip(a.observables.iter().cloned()),
                    );
                    t.parameter_coefficients = s
                        .parameters
                        .iter()
                        .zip(&a.parameters)
                        .filter(|(_, x)| !num_traits::Zero::is_zero(*x))
                        .map(|(p, x)| (p.name.clone(), crate::ast::Rat(x.clone())))
                        .collect();
                    crate::ast::JointConstraint {
                        relation: if c.equality {
                            crate::ast::Relation::Eq
                        } else {
                            crate::ast::Relation::Ge
                        },
                        constant: t.constant,
                        coefficients: t.coefficients,
                        parameter_coefficients: t.parameter_coefficients,
                    }
                })
                .collect()
        }),
        observables,
        sharpness: sharpness_value,
        model_used: Some(model_used),
        relaxation,
        // No automatic embedding: callers opt in via `BoundResult::embed_model`.
        model: None,
        certificates: None,
        provenance: Provenance {
            engine: "causaloptim2".into(),
            engine_version: env!("CARGO_PKG_VERSION").into(),
            model_hash: hash,
            backend: Some(libraries.join("+")),
            options: Some(options),
            created: opts.created.clone(),
            note: None,
        },
        extensions: Some(
            [(
                crate::eval::NORMALIZED_GROUPS.to_string(),
                json!(normalized_groups),
            )]
            .into_iter()
            .collect(),
        ),
    };
    let mut diagnostics: Vec<Diagnostic> = compiled
        .diagnostics
        .iter()
        .filter(|d| d.severity != Severity::Error)
        .cloned()
        .collect();
    if pruning_skipped_budget {
        diagnostics.push(Diagnostic::new(
            codes::PRUNING_BUDGET,
            Severity::Warning,
            format!("Pruning skipped: estimated work {estimated_prune_work} exceeds budget {} (dense rational LP cells); both bounds are unpruned", opts.prune_budget),
        ));
    }
    Ok(Solved {
        result,
        compiled,
        hyperarc,
        domain,
        lower,
        upper,
        observable,
        diagnostics,
        timings: Timings {
            compile: t_compile,
            enumerate_lower: t_lower,
            enumerate_upper: t_upper,
            observable_constraints: t_obs,
            total: t0.elapsed(),
        },
    })
}

/// Dense term vectors of a bound over a domain (helper for comparisons).
pub fn dense_terms(domain: &Domain, b: &Bound) -> Result<Vec<Vec<Q>>, String> {
    b.terms
        .iter()
        .map(|t| {
            if !t.parameter_coefficients.is_empty() {
                return Err("dense observable-only terms cannot represent parameters".into());
            }
            let mut v = domain.dense(&t.constant.0, &t.coefficients)?;
            domain.reduce(&mut v);
            Ok(v)
        })
        .collect()
}

/// A JSON value with the stage timings in milliseconds.
pub fn timings_json(t: &Timings) -> Value {
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    json!({
        "compile_ms": ms(t.compile),
        "enumerate_lower_ms": ms(t.enumerate_lower),
        "enumerate_upper_ms": ms(t.enumerate_upper),
        "observable_constraints_ms": ms(t.observable_constraints),
        "total_ms": ms(t.total),
    })
}
