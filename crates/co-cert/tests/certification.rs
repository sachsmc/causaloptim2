//! Port of causaloptim 1.1.0 `tests/testthat/test-certification.R` (card C1).
//!
//! | 1.x test (`test-certification.R`) | here | notes |
//! |---|---|---|
//! | `confounded X->Y (binary): certification validity and bounds agreement` (l. 39) | [`confounded_xy_validity_and_bounds_agreement`] | corpus `confounded_xy`; every vertex certificate is dual feasible, one passes all four checks, the certified bound equals the symbolic bound (1.x `bounds_function`) and `mint_at` |
//! | `confounded X->Y (3-level Y): certification runs without error` (l. 82) | [`confounded_x3_certification_runs`] | corpus `confounded_x3_2v0` (the 3-level variable is X, as in the 1.x graph) |
//! | `IV graph (Z->X->Y): certification validity and bounds agreement` (l. 103) | [`iv_validity_degenerate_bases_and_point_certificate`] | corpus `iv_ate`; 8 dual vertices per side, the active vertex has more than one tight basis and verifies, the point certificate (`restricted_lp`) verifies, certified bound = symbolic bound = `mint_at` |
//! | `IV graph rejects a distribution violating instrumental inequalities` (l. 162) | [`iv_rejects_a_distribution_violating_the_instrumental_inequalities`] | same `p`; dual checks stay `p`-independent, no certificate verifies, the point witness and `mint_at` fail |
//! | `mediator controlled direct effect: dual certification and bounds agreement` (l. 206) | [`mediator_cde_bounded_enumeration_and_point_certificate`] | corpus `med_cde` on the **unmerged** LP (the 64 response types of 1.x's `R`), so that the tight-basis enumeration exceeds [`MAX_COMBINATIONS`] as in 1.x |
//! | `guard: obj structure and iqR is NULL` (l. 251) | [`guard_unsupported_problems_and_inequality_rows`] | a problem without a query or with symbolic parameters is rejected; the 1.x rejection of inequality constraints (`obj$iqR`) is **lifted**: an inequality row certifies |
//!
//! 1.x draws `p` with `sample_distribution_rational` after `set.seed`; R's RNG is not
//! reproduced. Here `p = P q` for a uniform `q` (1.x `make_p_full`) and for deterministic
//! rational draws of `q` (denominator ≤ 1000), several per test. The 1.x timing helper
//! (`timed`) only asserted finite elapsed times and has no counterpart.

use std::collections::BTreeMap;
use std::path::Path;

use co_bounds::num::{self, Q};
use co_bounds::{solve, CddBackend, Side, SolveOptions, Solved};
use co_cert::{
    active_vertex, cell_certificate, cell_certificate_at_p, certified_bound, certify, mint_at,
    prepare_certificates, verify, BoundsLp, CellCertificate, CertError, CertifyOptions,
    MAX_COMBINATIONS,
};
use co_model::Model;

fn corpus_model(id: &str) -> Model {
    Model::from_path(
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../corpus/cases/{id}.cobound")),
    )
    .unwrap()
}

fn solved(id: &str, merge: bool) -> Solved {
    let mut o = SolveOptions::default();
    o.compile.merge_columns = merge;
    solve(&corpus_model(id), &o, &CddBackend).unwrap()
}

/// Deterministic rational draws of q (denominator ≤ 1000 per weight), the first one uniform.
fn draws(n: usize, count: usize, seed: u64) -> Vec<Vec<Q>> {
    let mut s = seed;
    let mut out = vec![vec![Q::new(1.into(), (n as i64).into()); n]];
    for _ in 1..count {
        let w: Vec<i64> = (0..n)
            .map(|_| {
                s = s
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((s >> 33) % 1000) as i64 + 1
            })
            .collect();
        let tot: i64 = w.iter().sum();
        out.push(w.iter().map(|&x| Q::new(x.into(), tot.into())).collect());
    }
    out
}

fn as_map(lp: &BoundsLp, p: &[Q]) -> BTreeMap<String, Q> {
    lp.symbols.iter().cloned().zip(p.iter().cloned()).collect()
}

/// The symbolic bound of `side` at `p` (1.x `bounds_function`).
fn bound_at(s: &Solved, lp: &BoundsLp, side: Side, p: &[Q]) -> Q {
    let m = as_map(lp, p);
    let b = match side {
        Side::Lower => &s.result.lower,
        Side::Upper => &s.result.upper,
    };
    b.eval(&|k: &str| m.get(k).cloned()).unwrap().value
}

fn all_certs(s: &Solved, side: Side) -> (co_cert::CertContext, Vec<CellCertificate>) {
    let ctx = prepare_certificates(s, side).unwrap();
    let certs = (0..ctx.vertices.len())
        .map(|i| cell_certificate(&ctx, i).unwrap())
        .collect();
    (ctx, certs)
}

/// The checks shared by the 1.x tests with a valid `p`: all certificates dual feasible, one
/// passes all checks, certified bound = symbolic bound = `mint_at`.
fn validity_and_agreement(
    s: &Solved,
    side: Side,
    p: &[Q],
) -> (co_cert::CertContext, Vec<CellCertificate>) {
    let (ctx, certs) = all_certs(s, side);
    let lp = &ctx.lp;
    assert!(
        certs.iter().all(|c| verify(lp, c, p).dual),
        "dual check failed, {side:?}"
    );
    assert!(
        certs.iter().any(|c| verify(lp, c, p).all()),
        "no certificate passed all verify checks, {side:?}"
    );
    let (cb, _) = certified_bound(lp, &certs, p).unwrap();
    assert_eq!(
        cb,
        bound_at(s, lp, side, p),
        "certified bound != symbolic bound, {side:?}"
    );
    let mint = mint_at(lp, side, p, &CddBackend).unwrap();
    assert_eq!(mint.value, cb, "mint_at != certified bound, {side:?}");
    (ctx, certs)
}

#[test]
fn confounded_xy_validity_and_bounds_agreement() {
    let s = solved("confounded_xy", true);
    let lp = BoundsLp::from_problem(s.compiled.problem()).unwrap();
    // the observables are the 4 cells of (X, Y); 1.x adds the normalisation row
    assert_eq!(lp.n_obs(), 4);
    for q in draws(lp.n_cols(), 5, 39) {
        let p = lp.p_of(&q);
        for side in [Side::Upper, Side::Lower] {
            validity_and_agreement(&s, side, &p);
        }
    }
}

#[test]
fn confounded_x3_certification_runs() {
    let s = solved("confounded_x3_2v0", true);
    let lp = BoundsLp::from_problem(s.compiled.problem()).unwrap();
    let p = lp.p_of(&draws(lp.n_cols(), 2, 701)[1]);
    for side in [Side::Upper, Side::Lower] {
        let (ctx, certs) = all_certs(&s, side);
        assert!(!certs.is_empty());
        assert!(
            certs.iter().all(|c| verify(&ctx.lp, c, &p).dual),
            "{side:?}"
        );
    }
}

#[test]
fn iv_validity_degenerate_bases_and_point_certificate() {
    let s = solved("iv_ate", true);
    let lp = BoundsLp::from_problem(s.compiled.problem()).unwrap();
    for q in draws(lp.n_cols(), 4, 7011) {
        let p = lp.p_of(&q);
        for side in [Side::Upper, Side::Lower] {
            let (ctx, certs) = validity_and_agreement(&s, side, &p);
            // Balke-Pearl: 8 dual vertices on each side
            assert_eq!(certs.len(), 8, "{side:?}");
            let (_, active) = certified_bound(&lp, &certs, &p).unwrap();
            assert_eq!(active_vertex(&ctx, &p).unwrap().1, active);
            assert!(
                certs[active].witnesses.len() > 1,
                "active IV certificate should expose degenerate bases, {side:?}"
            );
            assert!(certs[active].witnesses_complete);
            assert!(
                verify(&lp, &certs[active], &p).all(),
                "active certificate, {side:?}"
            );
            let point = cell_certificate_at_p(&ctx, active, &p, &CddBackend).unwrap();
            assert!(verify(&lp, &point, &p).all(), "point certificate, {side:?}");
            assert_eq!(point.witnesses[0].method(), "restricted_lp");
        }
    }
}

#[test]
fn iv_rejects_a_distribution_violating_the_instrumental_inequalities() {
    let s = solved("iv_ate", true);
    let lp = BoundsLp::from_problem(s.compiled.problem()).unwrap();
    // X is always 0 but Y flips with Z: p00_0 = p01_1 = 1 (1.x names p<X><Y>_<Z>)
    let p = lp
        .dense_p([
            ("p_X_0_Y_0__Z_0", num::one()),
            ("p_X_0_Y_1__Z_1", num::one()),
        ])
        .unwrap();
    // the observable constraints are violated (1.x check_constraints_violated)
    let row = co_bounds::evaluate(&s.result, &as_map(&lp, &p)).unwrap();
    assert!(!row.valid);
    for side in [Side::Upper, Side::Lower] {
        let (ctx, certs) = all_certs(&s, side);
        assert!(
            certs.iter().all(|c| verify(&lp, c, &p).dual),
            "dual check should remain p-independent, {side:?}"
        );
        assert!(
            !certs.iter().any(|c| verify(&lp, c, &p).all()),
            "an invalid IV p should not verify, {side:?}"
        );
        let (_, active) = certified_bound(&lp, &certs, &p).unwrap();
        match cell_certificate_at_p(&ctx, active, &p, &CddBackend) {
            Err(CertError::NoWitness(m)) => {
                assert!(m.contains("no nonnegative tight-column witness"), "{m}")
            }
            other => panic!("point witness should be infeasible, {side:?}: {other:?}"),
        }
        assert!(
            matches!(mint_at(&lp, side, &p, &CddBackend), Err(CertError::Infeasible(m)) if m.contains("Optimal")),
            "the full primal LP should be infeasible, {side:?}"
        );
    }
}

#[test]
fn mediator_cde_bounded_enumeration_and_point_certificate() {
    // the unmerged LP has 1.x's 64 response types
    let s = solved("med_cde", false);
    let lp = BoundsLp::from_problem(s.compiled.problem()).unwrap();
    assert_eq!(lp.n_cols(), 64);
    for q in draws(lp.n_cols(), 3, 701) {
        let p = lp.p_of(&q);
        for side in [Side::Upper, Side::Lower] {
            let (ctx, certs) = all_certs(&s, side);
            assert!(certs.iter().all(|c| verify(&lp, c, &p).dual), "{side:?}");
            assert!(
                certs.iter().any(|c| !c.witnesses_complete
                    && c.witness_candidate_count > MAX_COMBINATIONS
                    && c.witnesses.len() == 1),
                "mediator should exercise bounded witness enumeration, {side:?}"
            );
            let (cb, active) = certified_bound(&lp, &certs, &p).unwrap();
            let point = cell_certificate_at_p(&ctx, active, &p, &CddBackend).unwrap();
            assert!(
                verify(&lp, &point, &p).all(),
                "point mediator certificate, {side:?}"
            );
            assert_eq!(cb, bound_at(&s, &lp, side, &p));
            assert_eq!(mint_at(&lp, side, &p, &CddBackend).unwrap().value, cb);
        }
    }
    // merging the columns changes nothing in the values
    let sm = solved("med_cde", true);
    let lpm = BoundsLp::from_problem(sm.compiled.problem()).unwrap();
    assert!(lpm.n_cols() < 64);
    let p = lp.p_of(&draws(64, 2, 5)[1]);
    for side in [Side::Upper, Side::Lower] {
        assert_eq!(
            mint_at(&lpm, side, &p, &CddBackend).unwrap().value,
            bound_at(&s, &lp, side, &p)
        );
    }
}

fn iv_model(extra: &str) -> Model {
    Model::from_json_str(&format!(
        r#"{{"schema_version": "1.0.0",
  "variables": [{{"name": "Z", "levels": 2}}, {{"name": "X", "levels": 2}}, {{"name": "Y", "levels": 2}}],
  "edges": [{{"from": "Z", "to": "X"}}, {{"from": "X", "to": "Y"}}],
  "latent_sets": [{{"members": ["X", "Y"]}}]{extra}}}"#
    ))
    .unwrap()
}

#[test]
fn guard_unsupported_problems_and_inequality_rows() {
    // no query: nothing to certify (1.x: "obj must be a linearcausalproblem")
    let c = co_lp::compile(
        &iv_model(r#", "sides": {"left": ["Z"], "right": ["X", "Y"]}"#),
        &co_lp::CompileOptions::default(),
    )
    .unwrap();
    assert!(matches!(
        BoundsLp::from_problem(c.problem()),
        Err(CertError::Unsupported(_))
    ));
    // symbolic parameters (card X2)
    let c = co_lp::compile(
        &iv_model(
            r#", "query": "ATE(X -> Y)", "constraints": ["p{X(Z = 1) = 0; X(Z = 0) = 1} <= delta"], "parameters": [{"name": "delta", "lower": "0", "upper": "1"}]"#,
        ),
        &co_lp::CompileOptions::default(),
    )
    .unwrap();
    assert!(matches!(
        BoundsLp::from_problem(c.problem()),
        Err(CertError::Unsupported(_))
    ));
    // 1.x rejected inequality constraints (obj$iqR); 2.0 certifies them
    let s = solve(
        &iv_model(
            r#", "query": "ATE(X -> Y)", "constraints": ["p{X(Z = 1) = 0; X(Z = 0) = 1} <= 1/10"]"#,
        ),
        &SolveOptions::default(),
        &CddBackend,
    )
    .unwrap();
    let lp = BoundsLp::from_problem(s.compiled.problem()).unwrap();
    assert_eq!(lp.rows.len(), 1);
    assert_eq!(lp.rows[0].rel, co_lp::RowRel::Le);
    let ctx = prepare_certificates(&s, Side::Upper).unwrap();
    assert!(ctx
        .vertices
        .iter()
        .all(|y| lp.check_dual(Side::Upper, y).is_ok()));
    let c = certify(&s, &CertifyOptions::default(), &CddBackend).unwrap();
    assert_eq!(
        c.validity.len(),
        s.result.lower.terms.len() + s.result.upper.terms.len()
    );
}
