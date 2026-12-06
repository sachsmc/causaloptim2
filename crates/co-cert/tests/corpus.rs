//! Certificate property over the original 42-case golden corpus (card C1 acceptance).
//! E6 differential cases have separate parity and property tests; they are not part of
//! this fixed C1 reference set.
//!
//! * every term of every solvable corpus case (36 ok cases, the two path-completion cases and
//!   the D4 case `interventional_direct`) has a validity certificate that verifies exactly,
//!   and every term has a sharpness witness (or is reported unattained, which only happens
//!   with constraint rows; the corpus has none);
//! * the certificates survive the bound-result JSON round trip and re-verify from the JSON
//!   alone ([`co_cert::verify_bound_result`]);
//! * at every stored sample point and extra point, both sides get a sharpness witness for the
//!   active term that verifies, the certified value equals the symbolic bound and the exact
//!   primal LP ([`co_cert::mint_at`]), and, except for the upper bound of
//!   `interventional_direct` (invalid in 1.x, deviation D4), the stored 1.x value;
//! * at the first sample point, the point certificate of the active dual vertex (1.x
//!   `cell_certificate_at_p`) verifies, and every vertex is dual feasible.
//!
//! The sample points are the 1.x points of the corpus (`sample_distribution_rational`
//! draws), so every one lies in the model; the witnesses certify LP attainment there. Whether
//! the bound is sharp for the drawn model as well is the separate `sharpness` label.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use co_bounds::num::{self, Q};
use co_bounds::{solve, AutoBackend, BoundResult, Side, SolveOptions};
use co_cert::{
    active_vertex, attach_certificates, cell_certificate_at_p, certify, certify_at, lp_of_result,
    mint_at, prepare_certificates, verify, verify_bound_result, verify_witness, BoundsLp,
    CertError, CertifyOptions,
};
use co_model::Model;
use serde_json::Value;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn q(v: &Value) -> Q {
    num::parse_canonical(v.as_str().expect("rational string")).expect("canonical rational")
}

fn read(p: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// The sample points of a case as maps symbol -> value, with the stored 1.x bounds (absent
/// for the path-completion cases, which 1.x rejects) and whether the point satisfies the
/// observable constraints (lies in the model).
type Point = (BTreeMap<String, Q>, Option<Q>, Option<Q>, bool);

fn points(exp: &Value) -> Vec<Point> {
    let params: Vec<String> = exp["parameters"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|p| p["symbol"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default();
    exp["sample_points"]
        .as_array()
        .map_or(&[][..], |v| v.as_slice())
        .iter()
        .chain(
            exp["extra_points"]
                .as_array()
                .map_or(&[][..], |v| v.as_slice())
                .iter(),
        )
        .map(|pt| {
            (
                params
                    .iter()
                    .cloned()
                    .zip(pt["p"].as_array().unwrap().iter().map(q))
                    .collect(),
                pt["lower"].as_str().map(|_| q(&pt["lower"])),
                pt["upper"].as_str().map(|_| q(&pt["upper"])),
                pt["satisfies_observable_constraints"]
                    .as_bool()
                    .unwrap_or(true),
            )
        })
        .collect()
}

#[test]
fn every_corpus_term_is_certified_and_sharp_at_every_sample_point() {
    let dir = repo_root().join("corpus/cases");
    let fixtures = repo_root().join("crates/co-bounds/tests/data");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".expected.json"))
        .filter(|p| {
            !p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("diff-")
        })
        .collect();
    paths.sort();
    // 38 cases from 1.x plus the 4 observation-regime cases of card X1
    assert_eq!(paths.len(), 42, "corpus case count");
    let (mut n_cases, mut n_terms, mut n_points, mut n_rejected, mut n_outside) = (0, 0, 0, 0, 0);
    let mut failures = Vec::new();
    for path in &paths {
        let exp = read(path);
        let id = exp["case"].as_str().unwrap().to_string();
        // cases without a corpus `.cobound` (latent variables) run from the co-bounds fixtures,
        // which leave those variables out of the observed table (`marginal` regime, card X1)
        let model = match exp["model"]["cobound"].as_str() {
            Some(f) => Model::from_path(dir.join(f)).unwrap(),
            None => Model::from_path(fixtures.join(format!("{id}.cobound")))
                .unwrap_or_else(|e| panic!("{id}: no model: {e}")),
        };
        let opts = SolveOptions::default();
        let mut s = match solve(&model, &opts, &AutoBackend::default()) {
            Ok(s) => s,
            Err(e) => {
                assert_eq!(exp["status"], "expected_error", "{id}: {e}");
                n_rejected += 1;
                continue;
            }
        };
        n_cases += 1;
        let lp = BoundsLp::from_problem(s.compiled.problem()).unwrap();

        // ---- validity and per-term witnesses ----
        let c = certify(&s, &CertifyOptions::default(), &AutoBackend::default())
            .unwrap_or_else(|e| panic!("{id}: {e}"));
        let terms = s.result.lower.terms.len() + s.result.upper.terms.len();
        n_terms += terms;
        assert_eq!(c.validity.len(), terms, "{id}");
        assert_eq!(c.sharpness.len() + c.unattained.len(), terms, "{id}");
        assert!(
            c.unattained.is_empty(),
            "{id}: unattained terms without constraint rows"
        );

        // ---- JSON round trip and re-verification from the JSON alone ----
        attach_certificates(&mut s, &AutoBackend::default()).unwrap();
        let text = s.result.to_json_pretty();
        let back = BoundResult::from_json_str(&text).unwrap_or_else(|e| panic!("{id}: {e}"));
        // the LP is rebuilt from the model and the provenance options alone
        let lp2 = lp_of_result(&model, &back).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(lp2, lp, "{id}: LP rebuilt from the bound result");
        let report = verify_bound_result(&back, &lp2).unwrap_or_else(|e| panic!("{id}: {e:?}"));
        assert_eq!(report.terms, terms);
        assert_eq!(report.sharpness, terms);

        // ---- sample points ----
        let mut pts = points(&exp);
        let mut stored = id != "interventional_direct";
        if pts.is_empty() {
            stored = false;
        }
        if id == "iv_med_implicit" || id == "med_xleft_implicit" {
            // path completion: 1.x rejected the query; use the explicit case's points
            let ex = id.replace("implicit", "explicit");
            pts = points(&read(&dir.join(format!("{ex}.expected.json"))));
        }
        assert!(!pts.is_empty(), "{id}: no sample points");
        let ctx_l = prepare_certificates(&s, Side::Lower).unwrap();
        let ctx_u = prepare_certificates(&s, Side::Upper).unwrap();
        for ctx in [&ctx_l, &ctx_u] {
            for y in &ctx.vertices {
                lp.check_dual(ctx.side, y)
                    .unwrap_or_else(|e| panic!("{id}: vertex not dual feasible: {e}"));
            }
        }
        for (k, (pmap, lo1x, up1x, inside)) in pts.iter().enumerate() {
            let missing: Vec<&String> = lp
                .symbols
                .iter()
                .filter(|s| !pmap.contains_key(*s))
                .collect();
            assert!(missing.is_empty(), "{id}: point {k} lacks {missing:?}");
            let p = lp
                .dense_p(
                    pmap.iter()
                        .filter(|(s, _)| lp.symbols.contains(s))
                        .map(|(s, x)| (s.as_str(), x.clone())),
                )
                .unwrap();
            if !inside {
                // outside the model (violates the observable constraints): no witness, and the
                // exact primal LP is infeasible (test-certification.R:162-203)
                n_outside += 1;
                assert!(
                    matches!(
                        certify_at(&lp, &s.result, &p, &AutoBackend::default()),
                        Err(CertError::NoWitness(_))
                    ),
                    "{id} point {k}: a witness outside the model"
                );
                for side in [Side::Lower, Side::Upper] {
                    assert!(
                        matches!(
                            mint_at(&lp, side, &p, &AutoBackend::default()),
                            Err(CertError::Infeasible(_))
                        ),
                        "{id} point {k}: mint_at outside the model"
                    );
                }
                continue;
            }
            n_points += 1;
            let ws = match certify_at(&lp, &s.result, &p, &AutoBackend::default()) {
                Ok(w) => w,
                Err(e) => {
                    failures.push(format!("{id} point {k}: {e}"));
                    continue;
                }
            };
            for w in &ws {
                let b = if w.side == Side::Lower {
                    &s.result.lower
                } else {
                    &s.result.upper
                };
                let t = lp.dense_term(&b.terms[w.term]).unwrap();
                verify_witness(&lp, &t, &p, &w.q).unwrap();
                let value = lp.eval_term(&t, &p);
                let get = |sym: &str| pmap.get(sym).cloned();
                assert_eq!(b.eval(&get).unwrap().value, value, "{id} point {k}");
                let mint = mint_at(&lp, w.side, &p, &AutoBackend::default()).unwrap();
                assert_eq!(mint.value, value, "{id} point {k}: mint_at");
                if stored {
                    let one_x = if w.side == Side::Lower { lo1x } else { up1x };
                    assert_eq!(Some(&value), one_x.as_ref(), "{id} point {k}: 1.x value");
                }
            }
            if id == "interventional_direct" {
                let lo = lp.eval_term(
                    &lp.dense_term(&s.result.lower.terms[ws[0].term]).unwrap(),
                    &p,
                );
                assert_eq!(Some(&lo), lo1x.as_ref());
            }
            if k == 0 {
                for ctx in [&ctx_l, &ctx_u] {
                    let (v, active) = active_vertex(ctx, &p).unwrap();
                    let b = if ctx.side == Side::Lower {
                        &s.result.lower
                    } else {
                        &s.result.upper
                    };
                    assert_eq!(
                        b.eval(&|sym: &str| pmap.get(sym).cloned()).unwrap().value,
                        v
                    );
                    let pc = cell_certificate_at_p(ctx, active, &p, &AutoBackend::default())
                        .unwrap_or_else(|e| panic!("{id}: {e}"));
                    let checks = verify(&lp, &pc, &p);
                    assert!(checks.all(), "{id}: point certificate {checks:?}");
                }
            }
        }
    }
    eprintln!(
        "certificates: {n_cases} cases, {n_terms} terms certified, {n_points} sample points with verified witnesses (both sides), {n_outside} points outside the model rejected; {n_rejected} cases rejected as expected"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // 36 solvable 1.x cases plus the 4 observation-regime cases of card X1; the points outside
    // the model are the infeasible extra point of iv_ate and that of iv_experimental_arm
    assert_eq!(n_cases, 40);
    assert_eq!(n_rejected, 2);
    assert_eq!(n_outside, 2);
}
