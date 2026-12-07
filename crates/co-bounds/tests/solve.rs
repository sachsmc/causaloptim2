//! Solve-level tests: the dual construction generalised to constraint rows (`B q ≤ d`,
//! `B q = d`) checked against the exact primal LP (tightness) and random response-type
//! distributions (validity); symbolic parameters are rejected (Q121, card X2); serde round
//! trip and the normative checks of the bound result; evaluation on counts; the
//! intermediates dump.

use std::collections::BTreeMap;

use co_bounds::num::{self, Q};
use co_bounds::{eval, matrices, solve, BoundResult, CddBackend, SolveOptions, Solved};
use co_model::Model;
use co_poly::{solve_lp, HRep, Lp, LpStatus, Rational, Sense};
use proptest::prelude::*;

fn model(extra: &str) -> Model {
    let text = format!(
        r#"{{
  "schema_version": "1.0.0",
  "variables": [{{"name": "Z", "levels": 2}}, {{"name": "X", "levels": 2}}, {{"name": "Y", "levels": 2}}],
  "edges": [{{"from": "Z", "to": "X"}}, {{"from": "X", "to": "Y"}}],
  "latent_sets": [{{"members": ["X", "Y"]}}],
  "query": "ATE(X -> Y)"{extra}
}}"#
    );
    Model::from_json_str(&text).unwrap()
}

fn solved(m: &Model) -> Solved {
    solve(m, &SolveOptions::default(), &CddBackend).unwrap()
}

fn pr(q: &Q) -> Rational {
    Rational::from(q.clone())
}

/// The primal region `{q ≥ 0, 1ᵀq = 1, B q (≤|=) d}` plus, if `p` is given, `P q = p`.
fn primal_region(s: &Solved, p: Option<&[Q]>) -> HRep {
    let lp = s.compiled.problem();
    let n = lp.n_cols();
    let mut rows: Vec<Vec<Rational>> = Vec::new();
    let mut lin = Vec::new();
    for j in 0..n {
        let mut r = vec![Rational::zero(); n + 1];
        r[j + 1] = Rational::one();
        rows.push(r);
    }
    let mut r = vec![Rational::one(); n + 1];
    r[0] = Rational::from(-1i64);
    lin.push(rows.len());
    rows.push(r);
    if let Some(p) = p {
        for (i, pi) in p.iter().enumerate() {
            let mut r = vec![Rational::zero(); n + 1];
            r[0] = -pr(pi);
            for (j, col) in lp.p.columns.iter().enumerate() {
                if col.contains(&(i as u32)) {
                    r[j + 1] = Rational::one();
                }
            }
            lin.push(rows.len());
            rows.push(r);
        }
    }
    for c in &lp.constraint_rows {
        let d = pr(&c.d.constant.0);
        let mut r = vec![Rational::zero(); n + 1];
        match c.rel {
            co_lp::RowRel::Le => {
                r[0] = d;
                for j in 0..n {
                    r[j + 1] = -pr(&c.b[j].0);
                }
            }
            co_lp::RowRel::Eq => {
                r[0] = -d;
                for j in 0..n {
                    r[j + 1] = pr(&c.b[j].0);
                }
                lin.push(rows.len());
            }
        }
        rows.push(r);
    }
    HRep::new(n, rows, lin).unwrap()
}

fn objective(s: &Solved) -> Vec<Rational> {
    let lp = s.compiled.problem();
    std::iter::once(Rational::zero())
        .chain(
            lp.objective
                .as_ref()
                .unwrap()
                .alpha
                .iter()
                .map(|a| pr(&a.0)),
        )
        .collect()
}

fn p_of(s: &Solved, q: &[Rational]) -> Vec<Q> {
    let lp = s.compiled.problem();
    (0..lp.p.n_rows())
        .map(|i| {
            lp.p.columns
                .iter()
                .zip(q)
                .filter(|(c, _)| c.contains(&(i as u32)))
                .map(|(_, x)| x.as_big_rational().clone())
                .sum()
        })
        .collect()
}

fn as_map(s: &Solved, p: &[Q]) -> BTreeMap<String, Q> {
    s.compiled
        .problem()
        .p
        .rows
        .iter()
        .map(|o| o.symbol.clone())
        .zip(p.iter().cloned())
        .collect()
}

/// Feasible response-type distributions: vertices of the primal region for a few objectives,
/// and their midpoints.
fn feasible_qs(s: &Solved) -> Vec<Vec<Rational>> {
    let region = primal_region(s, None);
    let n = region.dim();
    let mut vs = Vec::new();
    for k in 0..6u64 {
        let c: Vec<Rational> = std::iter::once(Rational::zero())
            .chain((0..n).map(|j| Rational::from(((j as u64 * 7 + k * 13) % 11) as i64 - 5)))
            .collect();
        let sol = solve_lp(&Lp::new(region.clone(), c, Sense::Maximize).unwrap()).unwrap();
        assert_eq!(sol.status, LpStatus::Optimal);
        vs.push(sol.primal.unwrap());
    }
    let mut out = vs.clone();
    for i in 0..vs.len() {
        let j = (i + 1) % vs.len();
        out.push(
            vs[i]
                .iter()
                .zip(&vs[j])
                .map(|(a, b)| (a.clone() + b.clone()) / Rational::from(2i64))
                .collect(),
        );
    }
    out
}

/// Tightness: at feasible p the symbolic bounds equal the exact primal LP optima.
fn check_tight(s: &Solved) {
    for q in feasible_qs(s) {
        let p = p_of(s, &q);
        let region = primal_region(s, Some(&p));
        let lo =
            solve_lp(&Lp::new(region.clone(), objective(s), Sense::Minimize).unwrap()).unwrap();
        let up = solve_lp(&Lp::new(region, objective(s), Sense::Maximize).unwrap()).unwrap();
        assert_eq!(lo.status, LpStatus::Optimal);
        assert_eq!(up.status, LpStatus::Optimal);
        let m = as_map(s, &p);
        let row = eval::evaluate(&s.result, &m).unwrap();
        assert_eq!(Some(pr(&row.lower)), lo.optimum, "lower bound at {p:?}");
        assert_eq!(Some(pr(&row.upper)), up.optimum, "upper bound at {p:?}");
        assert!(
            row.valid,
            "a feasible point violates the observable constraints"
        );
    }
}

#[test]
fn inequality_constraint_dual_is_tight() {
    let s = solved(&model(
        r#", "constraints": ["p{X(Z = 1) = 0; X(Z = 0) = 1} <= 1/10"]"#,
    ));
    assert_eq!(s.compiled.problem().constraint_rows.len(), 1);
    // one sign-restriction row per inequality in the dual
    assert_eq!(
        s.lower.problem.h.rows.len(),
        s.compiled.problem().n_cols() + 1
    );
    check_tight(&s);
    // the constraint loosens to Balke-Pearl as the bound grows: with "<= 1" nothing changes
    let loose = solved(&model(
        r#", "constraints": ["p{X(Z = 1) = 0; X(Z = 0) = 1} <= 1"]"#,
    ));
    let bp = solved(&model(""));
    assert!(loose.result.same_bounds(&bp.result));
    // a binding constraint on the effect itself changes the upper bound
    let capped = solved(&model(
        r#", "constraints": ["p{Y(X = 1) = 1; Y(X = 0) = 0} <= 1/10"]"#,
    ));
    assert!(!capped.result.upper.same_as(&bp.result.upper));
    check_tight(&capped);
    // with constraints, the observable constraints describe {Pq : q feasible}: the defier
    // cap is testable
    assert!(s.result.observable_constraints.len() > bp.result.observable_constraints.len());
}

#[test]
fn ge_and_equality_constraints_are_tight() {
    let s = solved(&model(
        r#", "constraints": ["p{X(Z = 1) = 1} >= p{X(Z = 0) = 1} + 1/5", "p{Y(X = 1) = 1; Y(X = 0) = 0} == 2*p{Y(X = 1) = 0; Y(X = 0) = 1}"]"#,
    ));
    let rows = &s.compiled.problem().constraint_rows;
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|r| r.rel == co_lp::RowRel::Eq));
    check_tight(&s);
}

#[test]
fn unconstrained_iv_is_tight_and_valid() {
    let s = solved(&model(""));
    assert_eq!(s.result.lower.terms.len(), 8);
    assert_eq!(s.result.upper.terms.len(), 8);
    check_tight(&s);
}

#[test]
fn optional_reductions_preserve_exact_bounds_and_mappings() {
    for extra in [
        "",
        r#", "constraints": ["p{X(Z = 1) = 0; X(Z = 0) = 1} <= 1/10"]"#,
    ] {
        let m = model(extra);
        for hyperarc in [None, Some(100_000)] {
            for prune in [false, true] {
                let opts = SolveOptions {
                    hyperarc_max_work: hyperarc,
                    prune,
                    ..SolveOptions::default()
                };
                let s = solve(&m, &opts, &CddBackend).unwrap();
                check_tight(&s);
                assert_eq!(s.hyperarc.is_some(), hyperarc.is_some());
                let options = s.result.provenance.options.as_ref().unwrap();
                assert_eq!(options["prune"], prune);
                assert_eq!(options["hyperarc"], hyperarc.is_some());
                for (ds, bound) in [(&s.lower, &s.result.lower), (&s.upper, &s.result.upper)] {
                    assert_eq!(ds.old_to_new.len(), ds.unpruned_bound.terms.len());
                    assert_eq!(ds.kept_indices.len(), bound.terms.len());
                    for (new, &old) in ds.kept_indices.iter().enumerate() {
                        assert_eq!(ds.old_to_new[old], Some(new));
                        assert_eq!(ds.unpruned_bound.terms[old], bound.terms[new]);
                    }
                    for &old in &ds.term_of_vertex {
                        assert!(old < ds.unpruned_bound.terms.len());
                    }
                }
            }
        }
    }
    let opts = SolveOptions {
        hyperarc_max_work: Some(0),
        ..SolveOptions::default()
    };
    assert!(solve(&model(""), &opts, &CddBackend)
        .unwrap_err()
        .codes()
        .contains(&"B306"));
}

#[test]
fn hyperarc_direction_specific_objectives_are_used() {
    let m = Model::from_json_str(
        r#"{
        "schema_version":"1.0.0",
        "variables":[{"name":"Z","levels":2},{"name":"X","levels":2},{"name":"Y","levels":2}],
        "edges":[{"from":"Z","to":"X"},{"from":"X","to":"Y"}],
        "latent_sets":[{"members":["X","Y"]}],
        "sides":{"left":["Z"],"right":["X","Y"]},
        "query":"p{Y(X = 1) = 1}"
    }"#,
    )
    .unwrap();
    let opts = SolveOptions {
        hyperarc_max_work: Some(32),
        prune: true,
        ..SolveOptions::default()
    };
    let s = solve(&m, &opts, &CddBackend).unwrap();
    let h = s.hyperarc.as_ref().unwrap();
    assert_eq!(h.n_hyperarcs, 12);
    assert!(h.lower.objective.as_ref().unwrap().alpha != h.upper.objective.as_ref().unwrap().alpha);
    assert_eq!(
        s.lower.problem.h,
        co_bounds::DualProblem::new(&h.lower, co_bounds::Side::Lower).h
    );
    assert_eq!(
        s.upper.problem.h,
        co_bounds::DualProblem::new(&h.upper, co_bounds::Side::Upper).h
    );
    check_tight(&s);
}

#[test]
fn parameterized_models_skip_pruning_and_reject_hyperarc() {
    let m = Model::from_json_str(include_str!("data/iv_sensitivity.cobound")).unwrap();
    // Default prune=true, but pruning is skipped for parameterised models and
    // provenance records what actually ran.
    let s = solve(&m, &SolveOptions::default(), &CddBackend).unwrap();
    let options = s.result.provenance.options.as_ref().unwrap();
    assert_eq!(options["prune"], false);
    for (ds, bound) in [(&s.lower, &s.result.lower), (&s.upper, &s.result.upper)] {
        assert_eq!(ds.kept_indices, (0..bound.terms.len()).collect::<Vec<_>>());
        assert_eq!(
            ds.old_to_new,
            (0..bound.terms.len()).map(Some).collect::<Vec<_>>()
        );
        assert_eq!(ds.unpruned_bound.terms, bound.terms);
        // Every vertex maps through the identity old_to_new.
        for v in 0..ds.term_of_vertex.len() {
            assert_eq!(ds.result_term_of_vertex(v), Some(ds.term_of_vertex[v]));
        }
    }
    // Hyperarc + parameters is rejected.
    let opts = SolveOptions {
        hyperarc_max_work: Some(100_000),
        ..SolveOptions::default()
    };
    let err = solve(&m, &opts, &CddBackend).unwrap_err();
    assert!(err.codes().contains(&"B307"), "{err}");
    // evaluate_with_parameters composes active-term indices with parameter values.
    let p: std::collections::BTreeMap<String, co_bounds::num::Q> = s
        .result
        .observables
        .symbols()
        .map(|sym| {
            (
                sym.to_string(),
                co_bounds::num::parse_canonical("1/4").unwrap(),
            )
        })
        .collect();
    let theta = std::collections::BTreeMap::from([(
        "delta".to_string(),
        co_bounds::num::parse_canonical("1/2").unwrap(),
    )]);
    let row = co_bounds::evaluate_with_parameters(&s.result, &p, &theta).unwrap();
    assert_eq!(row.lower_term, row.lower_active[0]);
    assert_eq!(row.upper_term, row.upper_active[0]);
    assert!(!row.lower_active.is_empty() && !row.upper_active.is_empty());
    // The reported indices attain the reported values.
    for i in &row.lower_active {
        let t = &s.result.lower.terms[*i];
        let mut v = t.constant.0.clone();
        for (k, c) in &t.coefficients {
            v += &c.0 * &p[k];
        }
        for (k, c) in &t.parameter_coefficients {
            v += &c.0 * &theta[k];
        }
        assert_eq!(v, row.lower);
    }
    for i in &row.upper_active {
        let t = &s.result.upper.terms[*i];
        let mut v = t.constant.0.clone();
        for (k, c) in &t.coefficients {
            v += &c.0 * &p[k];
        }
        for (k, c) in &t.parameter_coefficients {
            v += &c.0 * &theta[k];
        }
        assert_eq!(v, row.upper);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// Validity: for any response-type distribution q, L(Pq) ≤ αᵀq ≤ U(Pq).
    #[test]
    fn bounds_are_valid_for_random_q(w in proptest::collection::vec(0u32..20, 16)) {
        let s = solved(&model(""));
        let n = s.compiled.problem().n_cols();
        prop_assume!(w.iter().take(n).any(|&x| x > 0));
        let tot: u32 = w.iter().take(n).sum();
        let q: Vec<Rational> = w.iter().take(n).map(|&x| Rational::new(x as i64, tot as i64)).collect();
        let p = p_of(&s, &q);
        let alpha: Rational = objective(&s)[1..].iter().zip(&q).map(|(a, b)| a.clone() * b.clone()).sum();
        let row = eval::evaluate(&s.result, &as_map(&s, &p)).unwrap();
        prop_assert!(pr(&row.lower) <= alpha);
        prop_assert!(alpha <= pr(&row.upper));
        prop_assert!(row.valid);
    }
}

fn solve_err(m: &Model) -> co_bounds::SolveError {
    match solve(m, &SolveOptions::default(), &CddBackend) {
        Ok(_) => panic!("expected the solve to fail"),
        Err(e) => e,
    }
}

#[test]
fn symbolic_parameters_are_supported() {
    let m = model(
        r#", "constraints": ["p{X(Z = 1) = 0; X(Z = 0) = 1} <= delta"], "parameters": [{"name": "delta", "lower": "0", "upper": "1"}]"#,
    );
    let result = solve(&m, &SolveOptions::default(), &CddBackend)
        .unwrap()
        .result;
    assert_eq!(result.schema_version, "1.2.0");
    assert!(result.joint_domain.is_some());
}

#[test]
fn contradictory_constraints_give_a_structured_error() {
    let m = model(r#", "constraints": ["p{X(Z = 1) = 1} >= 1", "p{X(Z = 1) = 1} <= 1/2"]"#);
    let e = solve_err(&m);
    assert_eq!(e.codes(), vec!["B305"]);
    assert!(e.diagnostics[0].is_error());
}

#[test]
fn unmerged_and_merged_problems_give_the_same_bounds() {
    for case in ["iv_complier_defier", "med_cde", "ods_iv"] {
        let m = Model::from_path(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../corpus/cases/{case}.cobound")),
        )
        .unwrap();
        let merged = solved(&m);
        let mut o = SolveOptions::default();
        o.compile.merge_columns = false;
        let full = solve(&m, &o, &CddBackend).unwrap();
        assert!(merged.result.same_bounds(&full.result), "{case}");
        assert_eq!(
            merged.result.observable_constraints, full.result.observable_constraints,
            "{case}"
        );
        assert!(
            merged.compiled.problem().n_cols() < full.compiled.problem().n_cols(),
            "{case}"
        );
    }
}

#[test]
fn bound_result_round_trips_and_validates() {
    let s = solved(&model(""));
    let text = s.result.to_json_pretty();
    let back = BoundResult::from_json_str(&text).unwrap();
    assert_eq!(back, s.result);
    assert_eq!(back.to_json_pretty(), text);
    // observable dictionary keeps the engine order
    let keys: Vec<&str> = back.observables.symbols().collect();
    assert_eq!(keys[0], "p_X_0_Y_0__Z_0");
    assert_eq!(keys[1], "p_X_1_Y_0__Z_0");

    let bad = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        BoundResult::from_json_str(&text.replacen(from, to, 1)).unwrap_err()
    };
    // non-reduced rational
    let e = bad("\"constant\": \"1\"", "\"constant\": \"2/2\"");
    assert!(e.to_string().contains("canonical"), "{e}");
    // unknown bound kind
    let e = bad("\"kind\": \"max\"", "\"kind\": \"support_function\"");
    assert!(e.to_string().contains("support_function"), "{e}");
    // newer minor version (this reader implements 1.3: the relaxation report, card X3)
    let e = bad(
        "\"schema_version\": \"1.0.0\"",
        "\"schema_version\": \"1.4.0\"",
    );
    assert!(e.to_string().contains("upgrade"), "{e}");
    // key that is not the identifier form of its event
    let e = bad("\"p_X_0_Y_0__Z_0\": {", "\"p_X_0_Y_0__Z_9\": {");
    assert!(e.to_string().contains("identifier form"), "{e}");
    // unknown field
    let e = bad("\"query\":", "\"queri\":");
    assert!(!e.problems.is_empty());
    // swapped kinds
    let e = bad("\"kind\": \"min\"", "\"kind\": \"max\"");
    assert!(e.to_string().contains("min"), "{e}");
}

#[test]
fn normalization_is_idempotent_and_order_free() {
    let s = solved(&model(""));
    let mut b = s.result.lower.clone();
    b.terms.reverse();
    b.terms.push(b.terms[0].clone());
    assert!(b.same_as(&s.result.lower));
    let n1 = b.normalized();
    assert_eq!(n1, n1.normalized());
    assert_eq!(n1, s.result.lower);
}

#[test]
fn evaluation_from_counts_equals_probabilities() {
    let s = solved(&model(""));
    // counts n(Z, X, Y)
    let rows: Vec<(Vec<u32>, Q)> = vec![
        (vec![0, 0, 0], num::int(30)),
        (vec![0, 0, 1], num::int(10)),
        (vec![0, 1, 0], num::int(5)),
        (vec![0, 1, 1], num::int(55)),
        (vec![1, 0, 0], num::int(20)),
        (vec![1, 0, 1], num::int(20)),
        (vec![1, 1, 0], num::int(10)),
        (vec![1, 1, 1], num::int(50)),
    ];
    let vars: Vec<String> = ["Z", "X", "Y"].iter().map(|s| s.to_string()).collect();
    let p = eval::probabilities_from_counts(&s.result, &vars, &rows).unwrap();
    assert_eq!(p["p_X_0_Y_0__Z_0"], Q::new(30.into(), 100.into()));
    let r = eval::evaluate(&s.result, &p).unwrap();
    // the same data as a JSON request and as CSV
    let v: serde_json::Value = serde_json::json!({"counts": {"variables": ["Z", "X", "Y"],
        "rows": [[0,0,0,30],[0,0,1,10],[0,1,0,5],[0,1,1,55],[1,0,0,20],[1,0,1,20],[1,1,0,10],[1,1,1,50]]}});
    let d = eval::distributions_from_json(&s.result, &v).unwrap();
    assert_eq!(eval::evaluate(&s.result, &d[0]).unwrap(), r);
    let csv = "Z,X,Y,count\n0,0,0,30\n0,0,1,10\n0,1,0,5\n0,1,1,55\n1,0,0,20\n1,0,1,20\n1,1,0,10\n1,1,1,50\n";
    let d = eval::distributions_from_csv(&s.result, csv).unwrap();
    assert_eq!(eval::evaluate(&s.result, &d[0]).unwrap(), r);
    assert!(r.lower <= r.upper);
    // display-form keys and decimals
    let v = serde_json::json!({"probabilities": {"p[X=0,Y=0|Z=0]": 0.3, "p_X_0_Y_0__Z_1": "1/5",
        "p_X_1_Y_0__Z_0": 0.05, "p_X_1_Y_0__Z_1": "0.1", "p_X_0_Y_1__Z_0": 0.1, "p_X_0_Y_1__Z_1": 0.2,
        "p_X_1_Y_1__Z_0": 0.55, "p_X_1_Y_1__Z_1": 0.5}});
    let d = eval::distributions_from_json(&s.result, &v).unwrap();
    assert_eq!(eval::evaluate(&s.result, &d[0]).unwrap(), r);
    // unknown observable
    let v = serde_json::json!({"p_X_9_Y_0__Z_0": 1});
    assert!(eval::distributions_from_json(&s.result, &v).is_err());
}

#[test]
fn matrices_dump_has_every_intermediate() {
    let s = solved(&model(""));
    let v = matrices::to_json(&s);
    for k in [
        "response_types",
        "P",
        "P_full",
        "Lambda",
        "objective",
        "dual",
        "observable_constraints",
        "identities",
        "bounds",
    ] {
        assert!(!v[k].is_null(), "{k}");
    }
    assert_eq!(v["dual"]["lower"]["vertices"].as_array().unwrap().len(), 8);
    assert_eq!(v["identities"].as_array().unwrap().len(), 2);
    let files = matrices::to_csv(&s);
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    for n in [
        "P.csv",
        "P_full.csv",
        "alpha.csv",
        "response_types.csv",
        "dual_lower_hrep.csv",
        "dual_upper_vertices.csv",
        "observable_hrep.csv",
    ] {
        assert!(names.contains(&n), "{n}");
    }
}

#[test]
fn provenance_hash_and_sharpness() {
    let s = solved(&model(""));
    let p = &s.result.provenance;
    assert_eq!(p.engine, "causaloptim2");
    assert!(co_bounds::ast::valid_model_hash(&p.model_hash));
    assert_eq!(p.backend.as_deref(), Some("cddlib"));
    assert_eq!(s.result.sharpness.label, co_bounds::SharpnessLabel::Sharp);
    // without the X-Y latent set the per-side merge adds right-side confounding
    let m = Model::from_json_str(
        r#"{"schema_version": "1.0.0",
        "variables": [{"name": "Z", "levels": 2}, {"name": "X", "levels": 2}, {"name": "Y", "levels": 2}],
        "edges": [{"from": "Z", "to": "X"}, {"from": "X", "to": "Y"}],
        "sides": {"left": ["Z"], "right": ["X", "Y"]},
        "query": "ATE(X -> Y)"}"#,
    )
    .unwrap();
    let s2 = solved(&m);
    assert_eq!(
        s2.result.sharpness.label,
        co_bounds::SharpnessLabel::ValidNotGuaranteedSharp
    );
    assert!(s2
        .result
        .sharpness
        .reasons
        .iter()
        .any(|r| r.code == "r_confounding_added"));
    assert_ne!(s2.result.provenance.model_hash, p.model_hash);
}
