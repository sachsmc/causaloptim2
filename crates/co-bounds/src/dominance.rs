//! Exact pruning of affine max/min terms over the feasible response-type simplex.
//!
//! This module is deliberately independent of the solve pipeline. It accepts a concrete
//! `LinearProblem`; symbolic right-hand sides are rejected, not silently evaluated at zero.

use std::collections::{BTreeMap, BTreeSet};

use co_lp::{LinearProblem, RowRel};
use num_traits::{One, ToPrimitive, Zero};

use crate::ast::{Bound, BoundKind, Term};
use crate::backend::{BackendError, HMatrix, LpOutcome, PolyBackend};
use crate::num::Q;

/// The pruned bound and its indices in the original bound. `old_to_new` is `None` for
/// deleted terms: a jointly dominated term need not have a single dominating replacement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrunedBound {
    pub bound: Bound,
    pub kept_indices: Vec<usize>,
    pub old_to_new: Vec<Option<usize>>,
}

/// Prune sequentially, testing each term against the *currently* retained alternatives.
/// The result has the same value throughout `{Pq : q >= 0, sum(q) = 1, Bq <=/= d}`.
/// Terms tied everywhere can be removed, but the last term is never removed. Backend errors,
/// infeasibility and malformed inputs are reported rather than silently skipping pruning.
pub fn prune_bound(
    bound: &Bound,
    problem: &LinearProblem,
    backend: &dyn PolyBackend,
) -> Result<PrunedBound, BackendError> {
    if bound.terms.is_empty() {
        return Err(BackendError("cannot prune an empty bound".into()));
    }
    let n = problem.n_cols();
    let mut symbols = BTreeMap::new();
    for (i, obs) in problem.p.rows.iter().enumerate() {
        if symbols.insert(obs.symbol.as_str(), i).is_some() {
            return Err(BackendError(format!("duplicate observable {}", obs.symbol)));
        }
    }
    for col in &problem.p.columns {
        let mut seen = BTreeSet::new();
        for &i in col {
            if i as usize >= problem.p.rows.len() || !seen.insert(i) {
                return Err(BackendError("invalid P column indices".into()));
            }
        }
    }
    for r in &problem.constraint_rows {
        if !r.d.parameters.is_empty() {
            return Err(BackendError(
                "dominance pruning does not support symbolic parameters".into(),
            ));
        }
        if r.b.len() != n {
            return Err(BackendError("constraint row has wrong length".into()));
        }
    }
    // Substitute p = Pq once. Terms are (constant, coefficients of q).
    let mut affine = Vec::with_capacity(bound.terms.len());
    for term in &bound.terms {
        affine.push(substitute(term, problem, &symbols)?);
    }
    // Exact feasible witnesses can certify strict activity without any LP. In particular,
    // simplex vertices and their midpoints often expose all terms. A missed witness is
    // never grounds for deletion: the exact LP below remains the fallback.
    let (active, feasible) = simplex_witnesses(bound.kind, &affine, problem);
    if active.iter().all(|x| *x) {
        return Ok(PrunedBound {
            bound: bound.clone(),
            kept_indices: (0..bound.terms.len()).collect(),
            old_to_new: (0..bound.terms.len()).map(Some).collect(),
        });
    }
    // q coordinates followed by a free delta coordinate; cdd inequalities are b + r*x >= 0.
    let dim = n + 1;
    let mut base = HMatrix {
        dim,
        rows: Vec::new(),
        linearity: BTreeSet::new(),
    };
    for j in 0..n {
        let mut row = vec![Q::zero(); dim + 1];
        row[1 + j] = Q::one();
        base.rows.push(row);
    }
    let mut simplex = vec![Q::zero(); dim + 1];
    simplex[0] = -Q::one();
    for v in &mut simplex[1..=n] {
        *v = Q::one();
    }
    base.linearity.insert(base.rows.len());
    base.rows.push(simplex);
    for r in &problem.constraint_rows {
        let mut row = vec![Q::zero(); dim + 1];
        row[0] = r.d.constant.0.clone();
        for (j, b) in r.b.iter().enumerate() {
            row[1 + j] = -b.0.clone();
        }
        if r.rel == RowRel::Eq {
            base.linearity.insert(base.rows.len());
        }
        base.rows.push(row);
    }
    let mut zero_objective = vec![Q::zero(); dim + 1];
    if !feasible {
        match backend.lp(&base, &zero_objective, true)? {
            LpOutcome::Optimal { .. } => (),
            LpOutcome::Infeasible => {
                return Err(BackendError("dominance domain is infeasible".into()))
            }
            LpOutcome::Unbounded => {
                return Err(BackendError("unexpected unbounded feasibility LP".into()))
            }
        }
    }
    zero_objective[dim] = Q::one();
    let mut kept: Vec<usize> = (0..bound.terms.len()).collect();
    let mut pos = 0;
    while pos < kept.len() && kept.len() > 1 {
        let i = kept[pos];
        if active[i] {
            pos += 1;
            continue;
        }
        // A single retained term that dominates on every simplex vertex also
        // dominates on every constrained subset. This certificate is exact and
        // is evaluated in the same sequential order as the LP algorithm, so
        // ties keep precisely the same representative as before.
        let dominated = kept.iter().copied().any(|j| {
            if i == j {
                return false;
            }
            let (a, b) = if bound.kind == BoundKind::Max {
                (&affine[i], &affine[j])
            } else {
                (&affine[j], &affine[i])
            };
            a.1.iter().zip(&b.1).all(|(x, y)| &a.0 + x <= &b.0 + y)
        });
        if dominated {
            kept.remove(pos);
            continue;
        }
        let mut h = base.clone();
        for &j in &kept {
            if i == j {
                continue;
            }
            // Max: term_i - term_j >= delta. Min: term_j - term_i >= delta.
            let (a, b) = if bound.kind == BoundKind::Max {
                (&affine[i], &affine[j])
            } else {
                (&affine[j], &affine[i])
            };
            let mut row = vec![Q::zero(); dim + 1];
            row[0] = &a.0 - &b.0;
            for k in 0..n {
                row[1 + k] = &a.1[k] - &b.1[k];
            }
            row[dim] = -Q::one();
            h.rows.push(row);
        }
        match backend.lp(&h, &zero_objective, true)? {
            LpOutcome::Optimal { value, .. } if value <= Q::zero() => {
                kept.remove(pos);
            }
            LpOutcome::Optimal { .. } => {
                pos += 1;
            }
            LpOutcome::Infeasible => {
                return Err(BackendError("unexpected infeasible dominance LP".into()))
            }
            LpOutcome::Unbounded => {
                return Err(BackendError("unexpected unbounded dominance LP".into()))
            }
        }
    }
    let mut old_to_new = vec![None; bound.terms.len()];
    for (new, &old) in kept.iter().enumerate() {
        old_to_new[old] = Some(new);
    }
    Ok(PrunedBound {
        bound: Bound {
            kind: bound.kind,
            terms: kept.iter().map(|&i| bound.terms[i].clone()).collect(),
        },
        kept_indices: kept,
        old_to_new,
    })
}

/// Search an exact, bounded set of feasible simplex points. Columns with identical
/// term values and constraint coefficients are interchangeable for this purpose.
fn simplex_witnesses(
    kind: BoundKind,
    affine: &[(Q, Vec<Q>)],
    problem: &LinearProblem,
) -> (Vec<bool>, bool) {
    let mut active = vec![false; affine.len()];
    let mut feasible = false;
    let mut signatures = BTreeSet::new();
    let mut columns = Vec::new();
    for j in 0..problem.n_cols() {
        let signature: Vec<Q> = affine
            .iter()
            .map(|(c, a)| c + &a[j])
            .chain(problem.constraint_rows.iter().map(|r| r.b[j].0.clone()))
            .collect();
        if signatures.insert(signature.clone()) {
            columns.push(signature);
        }
        // Avoid quadratic work on exceptionally large models; unresolved cases use the LP.
        if columns.len() == 128 {
            break;
        }
    }
    let m = affine.len();
    if m <= 10 || !problem.constraint_rows.is_empty() {
        for i in 0..columns.len() {
            for j in i..columns.len() {
                let a = &columns[i];
                let b = &columns[j];
                if !problem.constraint_rows.iter().enumerate().all(|(k, r)| {
                    let lhs = &a[m + k] + &b[m + k];
                    let rhs = &r.d.constant.0 + &r.d.constant.0;
                    if r.rel == RowRel::Eq {
                        lhs == rhs
                    } else {
                        lhs <= rhs
                    }
                }) {
                    continue;
                }
                feasible = true;
                let values: Vec<Q> = (0..m).map(|k| &a[k] + &b[k]).collect();
                let mut best = 0;
                let mut tied = false;
                for k in 1..m {
                    let cmp = values[k].cmp(&values[best]);
                    let better = if kind == BoundKind::Max {
                        cmp.is_gt()
                    } else {
                        cmp.is_lt()
                    };
                    if better {
                        best = k;
                        tied = false;
                    } else if cmp.is_eq() {
                        tied = true;
                    }
                }
                if !tied {
                    active[best] = true;
                }
                if active.iter().all(|x| *x) {
                    return (active, feasible);
                }
            }
        }
    }
    // Floating point is only a search filter: every proposed witness is rechecked in
    // exact arithmetic, so rounding can only miss opportunities, never change the result.
    // Sparse integer mixtures find interior exposed regions missed by pairs.
    if problem.constraint_rows.is_empty() && !columns.is_empty() {
        feasible = true;
    }
    if problem.constraint_rows.is_empty() && columns.len() > 2 && m > 2 {
        let floats: Option<Vec<Vec<f64>>> = columns
            .iter()
            .map(|col| {
                col.iter()
                    .take(m)
                    .map(|x| x.to_f64().filter(|v| v.is_finite()))
                    .collect()
            })
            .collect();
        if let Some(floats) = floats {
            // i64 inputs and at most 12 weights <= 8 fit safely in i128.
            let integers: Option<Vec<Vec<i64>>> = columns
                .iter()
                .map(|col| {
                    col.iter()
                        .take(m)
                        .map(|x| {
                            if x.is_integer() {
                                x.numer().to_i64()
                            } else {
                                None
                            }
                        })
                        .collect()
                })
                .collect();
            let mut rng = 0x9e3779b97f4a7c15u64;
            let mut next = || {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                rng
            };
            let mut scores = vec![0.0; m];
            for round in 0..30000 {
                scores.fill(0.0);
                let size = 3 + round % 10;
                let mut selected = Vec::with_capacity(size);
                for _ in 0..size {
                    let j = next() as usize % columns.len();
                    let weight = 1 + next() % 8;
                    selected.push((j, weight));
                    for (s, v) in scores.iter_mut().zip(&floats[j]) {
                        *s += *v * weight as f64;
                    }
                }
                let mut best = 0;
                let mut tied = false;
                for k in 1..m {
                    let better = if kind == BoundKind::Max {
                        scores[k] > scores[best]
                    } else {
                        scores[k] < scores[best]
                    };
                    if better {
                        best = k;
                        tied = false;
                    } else if scores[k] == scores[best] {
                        tied = true;
                    }
                }
                if tied || active[best] {
                    continue;
                }
                let proved = if let Some(ints) = &integers {
                    let best_value: i128 = selected
                        .iter()
                        .map(|&(j, w)| ints[j][best] as i128 * w as i128)
                        .sum();
                    (0..m).all(|k| {
                        if k == best {
                            return true;
                        }
                        let value: i128 = selected
                            .iter()
                            .map(|&(j, w)| ints[j][k] as i128 * w as i128)
                            .sum();
                        if kind == BoundKind::Max {
                            best_value > value
                        } else {
                            best_value < value
                        }
                    })
                } else {
                    let exact: Vec<Q> = (0..m)
                        .map(|k| {
                            selected
                                .iter()
                                .map(|&(j, w)| &columns[j][k] * Q::from_integer(w.into()))
                                .sum()
                        })
                        .collect();
                    (0..m).all(|k| {
                        k == best
                            || if kind == BoundKind::Max {
                                exact[best] > exact[k]
                            } else {
                                exact[best] < exact[k]
                            }
                    })
                };
                if proved {
                    active[best] = true;
                    if active.iter().all(|x| *x) {
                        break;
                    }
                }
            }
        }
    }
    (active, feasible)
}

fn substitute(
    term: &Term,
    problem: &LinearProblem,
    symbols: &BTreeMap<&str, usize>,
) -> Result<(Q, Vec<Q>), BackendError> {
    let mut by_row = vec![Q::zero(); problem.p.n_rows()];
    for (symbol, coefficient) in &term.coefficients {
        let i = symbols
            .get(symbol.as_str())
            .ok_or_else(|| BackendError(format!("unknown observable {symbol}")))?;
        by_row[*i] = coefficient.0.clone();
    }
    let coefficients = problem
        .p
        .columns
        .iter()
        .map(|col| {
            col.iter()
                .fold(Q::zero(), |sum, &i| sum + &by_row[i as usize])
        })
        .collect();
    Ok((term.constant.0.clone(), coefficients))
}

#[cfg(all(test, feature = "cdd"))]
mod tests {
    use super::*;
    use crate::backend::{CddBackend, Generators};
    use co_lp::{Affine, ConstraintRow, PMatrix};
    use co_query::Rational;

    fn q(n: i64, d: i64) -> Q {
        Q::new(n.into(), d.into())
    }
    fn problem() -> LinearProblem {
        let obs = co_lp::Observable::new([(String::from("X"), 1)].into(), BTreeMap::new());
        LinearProblem {
            column_names: vec!["a".into(), "b".into()],
            p: PMatrix {
                rows: vec![obs],
                row_block: vec![None],
                left_marginals: vec![],
                columns: vec![vec![], vec![0]],
            },
            objective: None,
            constraint_rows: vec![],
        }
    }
    fn t(c: Q, x: Q) -> Term {
        Term::new(c, [("p_X_1".into(), x)])
    }
    fn row(rel: RowRel, rhs: Q) -> ConstraintRow {
        ConstraintRow {
            constraint: 0,
            text: String::new(),
            rel,
            b: vec![Rational(q(0, 1)), Rational(q(1, 1))],
            d: Affine {
                constant: Rational(rhs),
                parameters: vec![],
            },
        }
    }
    #[test]
    fn joint_dominance_both_sides_and_exact_values() {
        for kind in [BoundKind::Max, BoundKind::Min] {
            let bound = Bound {
                kind,
                terms: vec![
                    t(q(1, 2), q(0, 1)),
                    t(q(0, 1), q(1, 1)),
                    t(q(1, 1), q(-1, 1)),
                ],
            };
            let out = prune_bound(&bound, &problem(), &CddBackend).unwrap();
            assert_eq!(out.kept_indices, vec![1, 2]);
            assert_eq!(out.old_to_new, vec![None, Some(0), Some(1)]);
            for k in 0..=20 {
                let x = q(k, 20);
                assert_eq!(
                    bound.eval(&|_| Some(x.clone())).unwrap().value,
                    out.bound.eval(&|_| Some(x.clone())).unwrap().value
                );
            }
        }
    }
    #[test]
    fn ties_constraints_equalities_and_last_term() {
        let mut p = problem();
        p.constraint_rows.push(row(RowRel::Le, q(1, 4)));
        let bound = Bound {
            kind: BoundKind::Max,
            terms: vec![
                t(q(0, 1), q(1, 1)),
                t(q(1, 1), q(-1, 1)),
                t(q(1, 1), q(-1, 1)),
            ],
        };
        let result = prune_bound(&bound, &p, &CddBackend).unwrap();
        assert_eq!(result.kept_indices, vec![2]);
        p.constraint_rows = vec![row(RowRel::Eq, q(1, 2))];
        assert_eq!(
            prune_bound(&bound, &p, &CddBackend).unwrap().kept_indices,
            vec![2]
        );
    }
    #[test]
    fn rejects_infeasible_parameters_and_unknown_symbols() {
        let b = Bound {
            kind: BoundKind::Max,
            terms: vec![t(q(0, 1), q(0, 1))],
        };
        let mut p = problem();
        p.constraint_rows.push(row(RowRel::Le, q(-1, 1)));
        assert!(prune_bound(&b, &p, &CddBackend)
            .unwrap_err()
            .0
            .contains("infeasible"));
        p.constraint_rows[0]
            .d
            .parameters
            .push(("theta".into(), Rational(q(1, 1))));
        assert!(prune_bound(&b, &p, &CddBackend)
            .unwrap_err()
            .0
            .contains("symbolic"));
        p.constraint_rows.clear();
        let bad = Bound {
            kind: BoundKind::Max,
            terms: vec![Term::new(q(0, 1), [("unknown".into(), q(1, 1))])],
        };
        assert!(prune_bound(&bad, &p, &CddBackend)
            .unwrap_err()
            .0
            .contains("unknown observable"));
    }
    struct Fails;
    impl PolyBackend for Fails {
        fn name(&self) -> &'static str {
            "fails"
        }
        fn h_to_v(&self, _: &HMatrix) -> Result<Generators, BackendError> {
            unreachable!()
        }
        fn v_to_h(&self, _: usize, _: &[Vec<Q>]) -> Result<HMatrix, BackendError> {
            unreachable!()
        }
        fn canonicalize_h(&self, _: &HMatrix) -> Result<HMatrix, BackendError> {
            unreachable!()
        }
        fn is_feasible(&self, _: &HMatrix) -> Result<bool, BackendError> {
            unreachable!()
        }
        fn lp(&self, _: &HMatrix, _: &[Q], _: bool) -> Result<LpOutcome, BackendError> {
            Err(BackendError("exact LP failure".into()))
        }
    }
    #[test]
    fn pairwise_certificates_avoid_lps_and_keep_last_tie() {
        for kind in [BoundKind::Max, BoundKind::Min] {
            let (worse, better) = if kind == BoundKind::Max {
                (q(0, 1), q(1, 1))
            } else {
                (q(1, 1), q(0, 1))
            };
            let bound = Bound {
                kind,
                terms: vec![
                    t(worse, q(1, 1)),
                    t(better.clone(), q(1, 1)),
                    t(better, q(1, 1)),
                ],
            };
            let result = prune_bound(&bound, &problem(), &Fails).unwrap();
            assert_eq!(result.kept_indices, vec![2]);
            assert_eq!(result.old_to_new, vec![None, None, Some(0)]);
        }
    }

    #[test]
    fn witnesses_obey_constraints_and_strictness() {
        let bound = Bound {
            kind: BoundKind::Max,
            terms: vec![
                t(q(0, 1), q(1, 1)),
                t(q(1, 1), q(-1, 1)),
                t(q(3, 5), q(0, 1)),
            ],
        };
        let mut p = problem();
        // The middle term is strictly active near 1/2, but not at a vertex.
        assert_eq!(
            prune_bound(&bound, &p, &CddBackend).unwrap().kept_indices,
            vec![0, 1, 2]
        );
        // Its midpoint witness is now infeasible and exact LP must remove it.
        p.constraint_rows.push(row(RowRel::Le, q(1, 4)));
        assert_eq!(
            prune_bound(&bound, &p, &CddBackend).unwrap().kept_indices,
            vec![1]
        );
        // A narrow active interval away from all searched points must fall back to LP.
        p.constraint_rows.clear();
        let narrow = Bound {
            kind: BoundKind::Max,
            terms: vec![
                t(q(1, 3), q(-1, 1)),
                t(q(-1, 3), q(1, 1)),
                t(q(1, 100), q(0, 1)),
            ],
        };
        assert_eq!(
            prune_bound(&narrow, &p, &CddBackend).unwrap().kept_indices,
            vec![0, 1, 2]
        );
    }

    #[test]
    #[ignore]
    fn timing_fast_corpus() {
        use std::time::Instant;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for id in [
            "iv_ate",
            "med_nde",
            "ods_iv",
            "iv_y3_true",
            "mr_ternary_iv",
            "two_ivs",
            "iv_z4",
        ] {
            let path = root.join("corpus/cases").join(format!("{id}.cobound"));
            if !path.exists() {
                eprintln!("{id}: no model file");
                continue;
            }
            let model = co_model::Model::from_path(path).unwrap();
            for prune in [false, true] {
                let options = crate::SolveOptions {
                    prune,
                    ..Default::default()
                };
                let now = Instant::now();
                let result =
                    crate::solve(&model, &options, &crate::AutoBackend::default()).unwrap();
                eprintln!(
                    "{id} prune={prune}: {:?} ({}+{} terms)",
                    now.elapsed(),
                    result.result.lower.terms.len(),
                    result.result.upper.terms.len()
                );
            }
        }
    }

    #[test]
    fn propagates_backend_failure() {
        let b = Bound {
            kind: BoundKind::Min,
            terms: vec![t(q(0, 1), q(0, 1))],
        };
        let mut p = problem();
        // Neither vertex nor midpoint satisfies this equality, forcing the LP fallback.
        p.constraint_rows.push(row(RowRel::Eq, q(1, 3)));
        assert_eq!(
            prune_bound(&b, &p, &Fails).unwrap_err(),
            BackendError("exact LP failure".into())
        );
    }
}
