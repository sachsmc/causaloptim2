//! Relaxation corpus (card X3): Bellot's (2026) graphs outside the Sachs et al. class.
//!
//! Each `corpus/relaxation/<id>.cobound` is the drawn model (Bellot's latent sets, no sides
//! override); `<id>.expected.json` is causaloptim 1.1.0 on the per-side merge, the only model
//! 1.x can be given (`corpus/tools/extract_x3.R`). 2.0 must solve the same merged model, so per
//! case:
//!
//! * the lower and upper term sets equal the 1.x terms after canonical normalization;
//! * the bounds equal the exact 1.x values at the 20 sample points and at Bellot's table
//!   (extra point), with the same active terms;
//! * at Bellot's table the interval is the one the card names (mediated chain ATE
//!   [-0.48, 0.52]; pair chain PNS [0, 0.65] and P(Y(X = 1) = 1) [0.35, 0.85]; the joint
//!   instrument query [0.086, 0.558] of Bellot section 4.2), exactly;
//! * two independent instruments give exactly the bounds of corpus case `two_ivs` (1.x with
//!   the left-side latent drawn).
//!
//! The labels are checked by `tests/sharpness_labels.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use co_bounds::num::{self, Q};
use co_bounds::{solve, CddBackend, Domain, SolveOptions, Solved};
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

fn expected_terms(domain: &Domain, terms: &Value) -> Vec<Vec<Q>> {
    terms
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            let mut v = vec![num::zero(); domain.symbols().len() + 1];
            v[0] = q(&t["constant"]);
            for (s, c) in t["coefficients"].as_object().unwrap() {
                let i = domain.index_of(s).unwrap_or_else(|| {
                    panic!("1.x symbol {s} is not an observable of the 2.0 model")
                });
                v[i + 1] = &v[i + 1] + q(c);
            }
            domain.reduce(&mut v);
            v
        })
        .collect()
}

fn load(id: &str) -> (Solved, Value) {
    let dir = repo_root().join("corpus/relaxation");
    let exp: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(format!("{id}.expected.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(exp["case"].as_str(), Some(id));
    let model = Model::from_path(dir.join(exp["model"]["cobound"].as_str().unwrap())).unwrap();
    let s = solve(&model, &SolveOptions::default(), &CddBackend)
        .unwrap_or_else(|e| panic!("{id}: {e}"));
    (s, exp)
}

/// Term sets, sample points and extra points against the 1.x data; returns the interval at
/// the first extra point (Bellot's table).
fn parity(id: &str) -> (Q, Q) {
    let (s, exp) = load(id);
    let d = &s.domain;
    let r = &s.result;
    let mut exp_terms = BTreeMap::new();
    for (side, b) in [("lower", &r.lower), ("upper", &r.upper)] {
        let e = expected_terms(d, &exp["bounds"][side]["terms"]);
        let mine = co_bounds::solve::dense_terms(d, b).unwrap();
        let (a, b): (BTreeSet<_>, BTreeSet<_>) =
            (mine.iter().cloned().collect(), e.iter().cloned().collect());
        assert_eq!(a, b, "{id}: {side} term sets differ from 1.x");
        assert_eq!(mine.len(), a.len(), "{id}: duplicate {side} terms");
        exp_terms.insert(side, (mine, e));
    }
    let params: Vec<String> = exp["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["symbol"].as_str().unwrap().to_string())
        .collect();
    let pts: Vec<&Value> = exp["sample_points"]
        .as_array()
        .unwrap()
        .iter()
        .chain(exp["extra_points"].as_array().unwrap())
        .collect();
    assert_eq!(pts.len(), 21, "{id}: 20 sample points and Bellot's table");
    let mut at_table = None;
    for (k, pt) in pts.iter().enumerate() {
        let p: BTreeMap<String, Q> = params
            .iter()
            .cloned()
            .zip(pt["p"].as_array().unwrap().iter().map(q))
            .collect();
        let get = |s: &str| p.get(s).cloned();
        let lo = r.lower.eval(&get).unwrap();
        let up = r.upper.eval(&get).unwrap();
        assert_eq!(lo.value, q(&pt["lower"]), "{id}: point {k} lower");
        assert_eq!(up.value, q(&pt["upper"]), "{id}: point {k} upper");
        for (side, v) in [("lower", &lo), ("upper", &up)] {
            let (mine, e) = &exp_terms[side];
            let a: BTreeSet<&Vec<Q>> = v.active.iter().map(|&i| &mine[i]).collect();
            let b: BTreeSet<&Vec<Q>> = pt[format!("{side}_active_terms")]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| &e[i.as_u64().unwrap() as usize])
                .collect();
            assert_eq!(a, b, "{id}: point {k} {side} active terms");
        }
        if k == 20 {
            at_table = Some((lo.value, up.value));
        }
    }
    at_table.unwrap()
}

fn r(s: &str) -> Q {
    num::parse_canonical(s).unwrap()
}

#[test]
fn mediated_chain_ate() {
    let (lo, up) = parity("bellot_mediated_chain");
    assert_eq!((lo, up), (r("-12/25"), r("13/25")), "[-0.48, 0.52]");
}

#[test]
fn pair_chain_pns_and_py1() {
    assert_eq!(
        parity("bellot_pair_chain_pns"),
        (r("0"), r("13/20")),
        "[0, 0.65]"
    );
    assert_eq!(
        parity("bellot_pair_chain_py1"),
        (r("7/20"), r("17/20")),
        "[0.35, 0.85]"
    );
}

#[test]
fn instrument_confounded_with_treatment() {
    // P(Y(X = 1) = 1): natural bounds of the one-hyperedge model at Bellot's table (14)
    assert_eq!(parity("bellot_iv_zx"), (r("1539/10000"), r("7053/10000")));
    // P(Y(X = 1) = 1, Z = 0): Bellot's one-hyperedge interval [0.086, 0.558]
    assert_eq!(parity("bellot_iv_zx_joint"), (r("43/500"), r("697/1250")));
}

#[test]
fn stored_bound_results_are_current() {
    // corpus/relaxation/<id>.bound.json: fixtures of spec/tools/selftest.py and validate.py.
    // Regenerate from typed results to preserve the engine's observable order.
    for id in ["bellot_pair_chain_pns", "bellot_mediated_chain"] {
        let path = repo_root().join(format!("corpus/relaxation/{id}.bound.json"));
        let (s, _) = load(id);
        if std::env::var("CO_UPDATE_RELAXATION_BOUNDS").is_ok_and(|v| v == "1") {
            std::fs::write(&path, s.result.to_json_pretty()).unwrap();
        }
        let stored =
            co_bounds::BoundResult::from_json_str(&std::fs::read_to_string(&path).unwrap())
                .unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(
            stored, s.result,
            "{id}.bound.json is out of date; regenerate with `CO_UPDATE_RELAXATION_BOUNDS=1 cargo test -p co-bounds --test relaxation_corpus stored_bound_results_are_current`"
        );
    }
}

#[test]
fn relaxation_report_validation() {
    let (s, _) = load("bellot_pair_chain_pns");
    let good = s.result.clone();
    assert!(good.validate().is_empty());
    let bad = |f: &dyn Fn(&mut co_bounds::BoundResult), what: &str| {
        let mut r = good.clone();
        f(&mut r);
        let p = r.validate();
        assert!(
            p.iter().any(|x| x.contains(what)),
            "expected a problem containing {what:?}, got {p:?}"
        );
        // and the JSON reader rejects it
        assert!(co_bounds::BoundResult::from_json_str(&r.to_json_pretty()).is_err());
    };
    bad(
        &|r| r.schema_version = "1.2.0".into(),
        "requires schema 1.3",
    );
    bad(
        &|r| r.relaxation.as_mut().unwrap().label = co_bounds::SharpnessLabel::Sharp,
        "differs from sharpness.label",
    );
    bad(
        &|r| r.relaxation.as_mut().unwrap().summary = "sharp".into(),
        "display text",
    );
    bad(
        &|r| {
            r.sharpness.label = co_bounds::SharpnessLabel::Sharp;
            r.relaxation.as_mut().unwrap().label = co_bounds::SharpnessLabel::Sharp;
            r.relaxation.as_mut().unwrap().summary = "sharp (Prop. 4)".into();
        },
        "exactly when right-side confounding is added",
    );
    bad(
        &|r| r.relaxation.as_mut().unwrap().added_confounding.clear(),
        "relaxes nothing",
    );
    bad(
        &|r| {
            r.relaxation.as_mut().unwrap().added_confounding[0].members =
                vec!["W".into(), "X".into()]
        },
        "differs from model_used.latent_sets_added",
    );
    bad(
        &|r| {
            r.relaxation.as_mut().unwrap().dropped_assumptions[0]
                .variables
                .push("W".into())
        },
        "malformed",
    );
    bad(
        &|r| r.relaxation.as_mut().unwrap().side_origin = "drawn".into(),
        "side_origin",
    );
}

#[test]
fn two_independent_instruments_equal_1x() {
    parity("bellot_two_ivs");
    // and exactly the bounds of the 1.x corpus case with the left-side latent drawn
    let (s, _) = load("bellot_two_ivs");
    let two = Model::from_path(repo_root().join("corpus/cases/two_ivs.cobound")).unwrap();
    let t = solve(&two, &SolveOptions::default(), &CddBackend).unwrap();
    assert!(
        s.result.same_bounds(&t.result),
        "bounds differ from two_ivs"
    );
    assert_eq!(
        s.result.observable_constraints,
        t.result.observable_constraints
    );
}
