//! Certificates with inequality (and equality) constraint rows `B q (≤|=) d` (card C1
//! acceptance: at least three inequality-constraint cases are certified; 1.x rejected them).
//!
//! | case | constraint rows |
//! |---|---|
//! | `iv_defier_cap` | IV, `p{X(Z = 1) = 0; X(Z = 0) = 1} <= 1/10` (at most 10% defiers) |
//! | `iv_effect_cap` | IV, `p{Y(X = 1) = 1; Y(X = 0) = 0} <= 1/10` (binds the upper bound) |
//! | `iv_ge_and_eq` | IV, a `>=` row (negated to `<=`) and an `==` row |
//! | `iv_monotone_as_row` | IV, monotonicity written as `p{X(Z = 1) = 0; X(Z = 0) = 1} <= 0`: more (unpruned) terms than corpus `iv_monotone`, the same values at every point of the model |
//! | `med_cde_capped` | mediator CDE, `p{Z(X = 1) = 0; Z(X = 0) = 1} <= 1/20` |
//! | `iv_helped_floor` | IV, `p{Y(X = 1) = 1; Y(X = 0) = 0} >= 1/5` (binds the lower bound; dominated terms reported unattained) |
//! | `med_cde_effect_cap` | mediator CDE, `p{Y(X = 1, Z = 0) = 1; Y(X = 0, Z = 0) = 0} <= 1/10` |
//!
//! The rows of `iv_effect_cap`, `iv_helped_floor` and `med_cde_effect_cap` bind: some validity
//! certificates there need a nonzero inequality multiplier. The other rows only add testable
//! implications (the terms keep `y_B = 0`).
//!
//! For each case: every term has a verifying validity certificate (the inequality multipliers
//! carry the required signs and are nonzero somewhere), every term has a witness or is
//! reported unattained, the JSON round trip re-verifies, and at feasible points `p = P q`
//! (vertices of the constrained simplex for several objectives, and their midpoints) the
//! active terms have verifying witnesses, the certified value equals `mint_at`, and `αᵀq` lies
//! between the bounds. Tampered certificates are rejected.

use std::path::Path;

use co_bounds::num::{self, Q};
use co_bounds::{
    solve, BoundResult, CddBackend, LpOutcome, PolyBackend, Side, SolveOptions, Solved,
};
use co_cert::{
    active_vertex, attach_certificates, cell_certificate_at_p, certify, certify_at, mint_at,
    prepare_certificates, validity_certificate, verify, verify_bound_result, verify_validity,
    verify_witness, BoundsLp, CertError, CertifyOptions,
};
use co_model::Model;
use num_traits::Zero;

const IV: &str = r#""variables": [{"name": "Z", "levels": 2}, {"name": "X", "levels": 2}, {"name": "Y", "levels": 2}],
  "edges": [{"from": "Z", "to": "X"}, {"from": "X", "to": "Y"}],
  "latent_sets": [{"members": ["X", "Y"]}], "query": "ATE(X -> Y)""#;

const MED: &str = r#""variables": [{"name": "X", "levels": 2}, {"name": "Z", "levels": 2}, {"name": "Y", "levels": 2}],
  "edges": [{"from": "X", "to": "Y"}, {"from": "X", "to": "Z"}, {"from": "Z", "to": "Y"}],
  "latent_sets": [{"members": ["Y", "Z"]}], "sides": {"left": ["X"], "right": ["Y", "Z"]},
  "query": "p{Y(X = 1, Z = 0) = 1} - p{Y(X = 0, Z = 0) = 1}""#;

fn model(body: &str, constraints: &[&str]) -> Model {
    let cs: Vec<String> = constraints.iter().map(|c| format!("{c:?}")).collect();
    Model::from_json_str(&format!(
        r#"{{"schema_version": "1.0.0", {body}, "constraints": [{}]}}"#,
        cs.join(", ")
    ))
    .unwrap()
}

fn cases() -> Vec<(&'static str, Model)> {
    vec![
        (
            "iv_defier_cap",
            model(IV, &["p{X(Z = 1) = 0; X(Z = 0) = 1} <= 1/10"]),
        ),
        (
            "iv_effect_cap",
            model(IV, &["p{Y(X = 1) = 1; Y(X = 0) = 0} <= 1/10"]),
        ),
        (
            "iv_ge_and_eq",
            model(
                IV,
                &[
                    "p{X(Z = 1) = 1} >= p{X(Z = 0) = 1} + 1/5",
                    "p{Y(X = 1) = 1; Y(X = 0) = 0} == 2*p{Y(X = 1) = 0; Y(X = 0) = 1}",
                ],
            ),
        ),
        (
            "iv_monotone_as_row",
            model(IV, &["p{X(Z = 1) = 0; X(Z = 0) = 1} <= 0"]),
        ),
        (
            "med_cde_capped",
            model(MED, &["p{Z(X = 1) = 0; Z(X = 0) = 1} <= 1/20"]),
        ),
        (
            "iv_helped_floor",
            model(IV, &["p{Y(X = 1) = 1; Y(X = 0) = 0} >= 1/5"]),
        ),
        (
            "med_cde_effect_cap",
            model(
                MED,
                &["p{Y(X = 1, Z = 0) = 1; Y(X = 0, Z = 0) = 0} <= 1/10"],
            ),
        ),
    ]
}

/// Feasible response-type distributions: vertices of `{q ≥ 0, 1ᵀq = 1, B q (≤|=) d}` for a few
/// objectives, and their midpoints.
fn feasible_qs(lp: &BoundsLp) -> Vec<Vec<Q>> {
    let n = lp.n_cols();
    let cols: Vec<usize> = (0..n).collect();
    let mut vs: Vec<Vec<Q>> = Vec::new();
    for k in 0..6usize {
        let h = region(lp, &cols);
        let c: Vec<Q> = std::iter::once(num::zero())
            .chain((0..n).map(|j| num::int(((j * 7 + k * 13) % 11) as i64 - 5)))
            .collect();
        match CddBackend.lp(&h, &c, true).unwrap() {
            LpOutcome::Optimal { x, .. } => vs.push(x),
            o => panic!("{o:?}"),
        }
    }
    let mut out = vs.clone();
    for i in 0..vs.len() {
        let j = (i + 1) % vs.len();
        out.push(
            vs[i]
                .iter()
                .zip(&vs[j])
                .map(|(a, b)| (a + b) / num::int(2))
                .collect(),
        );
    }
    out
}

/// `{q ≥ 0, 1ᵀq = 1, B q (≤|=) d}` in cdd convention.
fn region(lp: &BoundsLp, cols: &[usize]) -> co_bounds::HMatrix {
    let n = cols.len();
    let mut rows = Vec::new();
    let mut lin = std::collections::BTreeSet::new();
    for v in 0..n {
        let mut r = vec![num::zero(); n + 1];
        r[v + 1] = num::one();
        rows.push(r);
    }
    let mut r = vec![num::int(-1); n + 1];
    r[0] = num::one();
    lin.insert(rows.len());
    rows.push(r);
    for row in &lp.rows {
        let mut r = vec![row.d.clone()];
        r.extend(cols.iter().map(|&j| -row.b[j].clone()));
        if row.rel == co_lp::RowRel::Eq {
            lin.insert(rows.len());
        }
        rows.push(r);
    }
    co_bounds::HMatrix {
        dim: n,
        rows,
        linearity: lin,
    }
}

fn solved(m: &Model) -> Solved {
    solve(m, &SolveOptions::default(), &CddBackend).unwrap()
}

#[test]
fn inequality_constraint_cases_are_certified() {
    let mut n_certified = 0;
    let mut uses_multipliers: Vec<&str> = Vec::new();
    for (id, m) in cases() {
        let mut s = solved(&m);
        let lp = BoundsLp::from_problem(s.compiled.problem()).unwrap();
        assert!(
            lp.rows.iter().any(|r| r.rel == co_lp::RowRel::Le),
            "{id}: no inequality row"
        );
        let c = certify(&s, &CertifyOptions::default(), &CddBackend)
            .unwrap_or_else(|e| panic!("{id}: {e}"));
        let terms = s.result.lower.terms.len() + s.result.upper.terms.len();
        assert_eq!(c.validity.len(), terms, "{id}");
        assert_eq!(c.sharpness.len() + c.unattained.len(), terms, "{id}");
        // the multipliers of the inequality rows carry the right signs; record whether a
        // certificate needs one (a non-binding row, e.g. the defier cap, leaves the terms alone)
        let m_obs = lp.n_obs();
        let mut used = false;
        for v in &c.validity {
            for (l, r) in lp.rows.iter().enumerate() {
                let yl = &v.y[1 + m_obs + l];
                if r.rel == co_lp::RowRel::Le && !yl.is_zero() {
                    used = true;
                    match v.side {
                        Side::Lower => assert!(*yl < num::zero(), "{id}"),
                        Side::Upper => assert!(*yl > num::zero(), "{id}"),
                    }
                }
            }
        }
        if used {
            uses_multipliers.push(id);
        }
        // JSON round trip, re-verified from the JSON alone
        attach_certificates(&mut s, &CddBackend).unwrap();
        let back = BoundResult::from_json_str(&s.result.to_json_pretty()).unwrap();
        let rep = verify_bound_result(&back, &lp).unwrap_or_else(|e| panic!("{id}: {e:?}"));
        assert_eq!(rep.terms, terms);
        // sharpness at feasible points
        let ctx_l = prepare_certificates(&s, Side::Lower).unwrap();
        let ctx_u = prepare_certificates(&s, Side::Upper).unwrap();
        for q in feasible_qs(&lp) {
            let p = lp.p_of(&q);
            let truth = lp.objective(&q);
            let ws =
                certify_at(&lp, &s.result, &p, &CddBackend).unwrap_or_else(|e| panic!("{id}: {e}"));
            let mut vals = Vec::new();
            for w in &ws {
                let b = if w.side == Side::Lower {
                    &s.result.lower
                } else {
                    &s.result.upper
                };
                let t = lp.dense_term(&b.terms[w.term]).unwrap();
                verify_witness(&lp, &t, &p, &w.q).unwrap();
                let v = lp.eval_term(&t, &p);
                assert_eq!(
                    mint_at(&lp, w.side, &p, &CddBackend).unwrap().value,
                    v,
                    "{id}"
                );
                vals.push(v);
            }
            assert!(
                vals[0] <= truth && truth <= vals[1],
                "{id}: alpha'q outside the bounds"
            );
            for ctx in [&ctx_l, &ctx_u] {
                let (_, i) = active_vertex(ctx, &p).unwrap();
                let pc = cell_certificate_at_p(ctx, i, &p, &CddBackend)
                    .unwrap_or_else(|e| panic!("{id}: {e}"));
                assert!(verify(&lp, &pc, &p).all(), "{id}");
            }
        }
        eprintln!(
            "{id}: {} rows, {terms} terms certified, {} witnesses, {} unattained",
            lp.rows.len(),
            c.sharpness.len(),
            c.unattained.len()
        );
        n_certified += 1;
    }
    eprintln!("inequality multipliers needed in: {uses_multipliers:?}");
    assert!(n_certified >= 3);
    for id in ["iv_effect_cap", "iv_helped_floor", "med_cde_effect_cap"] {
        assert!(uses_multipliers.contains(&id), "{id}: {uses_multipliers:?}");
    }
}

#[test]
fn monotonicity_as_an_inequality_row_matches_the_response_function_constraint() {
    let s = solved(&model(IV, &["p{X(Z = 1) = 0; X(Z = 0) = 1} <= 0"]));
    let mono = solve(
        &Model::from_path(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/cases/iv_monotone.cobound"),
        )
        .unwrap(),
        &SolveOptions::default(),
        &CddBackend,
    )
    .unwrap();
    let lp = BoundsLp::from_problem(s.compiled.problem()).unwrap();
    let c = certify(&s, &CertifyOptions::default(), &CddBackend).unwrap();
    // Card P3: dominance pruning (default) now applies to the constraint-row path too,
    // so the pruned inequality version has the same term count as the response-function
    // version; the unpruned inequality version has strictly more terms, with the same
    // values on the model.
    assert_eq!(s.result.lower.terms.len(), mono.result.lower.terms.len());
    let unpruned = solve(
        &model(IV, &["p{X(Z = 1) = 0; X(Z = 0) = 1} <= 0"]),
        &SolveOptions {
            prune: false,
            ..SolveOptions::default()
        },
        &CddBackend,
    )
    .unwrap();
    assert!(unpruned.result.lower.terms.len() > mono.result.lower.terms.len());
    assert_eq!(
        c.sharpness.len() + c.unattained.len(),
        s.result.lower.terms.len() + s.result.upper.terms.len()
    );
    for q in feasible_qs(&lp) {
        let p = lp.p_of(&q);
        let get = |k: &str| lp.symbols.iter().position(|x| x == k).map(|i| p[i].clone());
        for (a, b) in [
            (&s.result.lower, &mono.result.lower),
            (&s.result.upper, &mono.result.upper),
        ] {
            assert_eq!(a.eval(&get).unwrap().value, b.eval(&get).unwrap().value);
        }
        // only attained terms are active at points of the model
        for w in certify_at(&lp, &s.result, &p, &CddBackend).unwrap() {
            assert!(!c.unattained.contains(&(w.side, w.term)));
        }
    }
}

#[test]
fn validity_lp_path_without_hints() {
    for (id, m) in cases() {
        let s = solved(&m);
        let lp = BoundsLp::from_problem(s.compiled.problem()).unwrap();
        let c = certify(&s, &CertifyOptions::default(), &CddBackend).unwrap();
        for side in [Side::Lower, Side::Upper] {
            let b = if side == Side::Lower {
                &s.result.lower
            } else {
                &s.result.upper
            };
            for (k, term) in b.terms.iter().enumerate() {
                let t = lp.dense_term(term).unwrap();
                // no vertex hint: the LP over y_B finds the certificate
                let y = validity_certificate(&lp, side, &t, None, &CddBackend)
                    .unwrap_or_else(|e| panic!("{id} {side:?} term {k}: {e}"));
                verify_validity(&lp, side, &t, &y).unwrap();
                // a strictly better term at a point where it is attained is not valid
                if c.sharpness.iter().any(|w| w.side == side && w.term == k) {
                    let mut t2 = t.clone();
                    match side {
                        Side::Lower => t2[0] += num::one(),
                        Side::Upper => t2[0] -= num::one(),
                    }
                    assert!(
                        matches!(
                            validity_certificate(&lp, side, &t2, None, &CddBackend),
                            Err(CertError::NotValid(_))
                        ),
                        "{id} {side:?} term {k}"
                    );
                }
            }
        }
    }
}

#[test]
fn tampered_certificates_are_rejected() {
    let mut s = solved(&model(IV, &["p{Y(X = 1) = 1; Y(X = 0) = 0} <= 1/10"]));
    let lp = BoundsLp::from_problem(s.compiled.problem()).unwrap();
    let c = certify(&s, &CertifyOptions::default(), &CddBackend).unwrap();
    let m = lp.n_obs();
    // a certificate with a nonzero inequality multiplier
    let v = c
        .validity
        .iter()
        .find(|v| !v.y[1 + m].is_zero())
        .expect("an inequality multiplier");
    let b = if v.side == Side::Lower {
        &s.result.lower
    } else {
        &s.result.upper
    };
    let t = lp.dense_term(&b.terms[v.term]).unwrap();
    verify_validity(&lp, v.side, &t, &v.y).unwrap();
    // wrong sign of the inequality multiplier (term kept equal by adjusting y0)
    let mut y = v.y.clone();
    let yl = y[1 + m].clone();
    y[1 + m] = -yl.clone();
    y[0] += &lp.rows[0].d * (&yl + &yl);
    assert!(verify_validity(&lp, v.side, &t, &y).is_err());
    // a different term
    let mut t2 = t.clone();
    t2[0] += num::one();
    assert!(verify_validity(&lp, v.side, &t2, &v.y).is_err());
    // a perturbed witness
    let w = &c.sharpness[0];
    let b = if w.side == Side::Lower {
        &s.result.lower
    } else {
        &s.result.upper
    };
    let t = lp.dense_term(&b.terms[w.term]).unwrap();
    verify_witness(&lp, &t, &w.at, &w.q).unwrap();
    let mut p2 = w.at.clone();
    p2[0] += Q::new(1.into(), 1000.into());
    assert!(verify_witness(&lp, &t, &p2, &w.q).is_err());
    // the JSON: one changed dual entry is caught
    attach_certificates(&mut s, &CddBackend).unwrap();
    let text = s.result.to_json_pretty();
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let dual = v["certificates"]["validity"][0]["dual"]
        .as_object_mut()
        .unwrap();
    let key = dual.keys().next().unwrap().clone();
    dual.insert(key, serde_json::Value::String("1000".into()));
    let bad = BoundResult::from_json_str(&v.to_string()).unwrap();
    let errs = verify_bound_result(&bad, &lp).unwrap_err();
    assert!(errs.iter().any(|e| e.contains("validity[0]")), "{errs:?}");
    // removing a certificate leaves a term uncovered
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["certificates"]["validity"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    let bad = BoundResult::from_json_str(&v.to_string()).unwrap();
    let errs = verify_bound_result(&bad, &lp).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("no verified validity certificate")),
        "{errs:?}"
    );
}
