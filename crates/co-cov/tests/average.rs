//! The symbolic covariate-averaged bound (bound kind `average`, schema 1.1): conditioning
//! rewrites every observable, the symbolic `L̄` equals numeric averaging of the base bound
//! over the strata at random joint distributions (including empty strata and a 3-level
//! covariate), JSON round trip, the normative checks, `eval` on counts, and text output.

use std::collections::BTreeMap;
use std::path::PathBuf;

use co_bounds::ast::{AnyBoundResult, BoundExpr, ValueDetail};
use co_bounds::eval::{evaluate_any, probabilities_from_counts};
use co_bounds::num::{self, Q};
use co_bounds::{solve, text, BoundResult, CddBackend, SolveOptions};
use co_cov::analysis::average_numeric;
use co_cov::{average_bounds, condition_bounds, Joint, Rng};
use co_model::Model;
use num_traits::Zero;

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn base() -> BoundResult {
    let m = Model::from_json_str(&std::fs::read_to_string(data("jonzon_base.cobound")).unwrap())
        .unwrap();
    solve(&m, &SolveOptions::default(), &CddBackend)
        .unwrap()
        .result
}

/// A random joint over (S, Z, X, Y) with `levels` levels of S; with `hole`, the stratum
/// S = 0 is empty.
fn random_joint(rng: &mut Rng, levels: u32, hole: bool) -> Joint {
    let mut cells = BTreeMap::new();
    for s in 0..levels {
        for z in 0..2 {
            for x in 0..2 {
                for y in 0..2 {
                    let w = if hole && s == 0 {
                        0
                    } else {
                        1 + rng.below(20) as i64
                    };
                    cells.insert(vec![s, z, x, y], num::int(w));
                }
            }
        }
    }
    let j = Joint {
        variables: ["S", "Z", "X", "Y"].map(String::from).to_vec(),
        cells,
    };
    let t = j.total();
    Joint {
        cells: j.cells.into_iter().map(|(k, v)| (k, v / &t)).collect(),
        ..j
    }
}

#[test]
fn conditional_bound_rewrites_every_observable() {
    let b = base();
    let c = condition_bounds(&b, "S", 1).unwrap();
    assert_eq!(c.lower.terms.len(), b.lower.terms.len());
    assert_eq!(c.upper.terms.len(), b.upper.terms.len());
    assert_eq!(c.observables.0.len(), b.observables.0.len());
    for (_, o) in &c.observables.0 {
        assert_eq!(o.given.get("S"), Some(&1), "{o:?}");
    }
    for s in c.lower.symbols().chain(c.upper.symbols()) {
        assert!(c.observables.get(s).is_some(), "{s}");
    }
    assert_eq!(
        c.observable_constraints.len(),
        b.observable_constraints.len()
    );
    assert!(c.validate().is_empty(), "{:?}", c.validate());
    // at a joint whose S = 1 stratum equals some base distribution, L_1 equals the base bound
    let mut rng = Rng::new(3);
    let j = random_joint(&mut rng, 2, false);
    let part = j.restrict("S", 1).unwrap();
    let pc = j.observables(&c.observables, false).unwrap();
    let pb = part.observables(&b.observables, false).unwrap();
    let rc = co_bounds::eval::evaluate(&c, &pc).unwrap();
    let rb = co_bounds::eval::evaluate(&b, &pb).unwrap();
    assert_eq!((rc.lower, rc.upper), (rb.lower, rb.upper));
    // the covariate must be new
    assert!(condition_bounds(&b, "Z", 0).is_err());
    assert!(condition_bounds(&b, "s-1", 0).is_err());
}

#[test]
fn parameterized_and_average_paths_fail_closed() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../co-bounds/tests/data/iv_sensitivity.cobound");
    let model = Model::from_path(path).unwrap();
    let param = solve(&model, &SolveOptions::default(), &CddBackend)
        .unwrap()
        .result;
    assert!(condition_bounds(&param, "S", 0)
        .unwrap_err()
        .to_string()
        .contains("parameterized"));
    assert!(average_bounds(&param, "S", 2)
        .unwrap_err()
        .to_string()
        .contains("parameterized"));
    let any = AnyBoundResult::from_json_any(&param.to_json_pretty()).unwrap();
    assert_eq!(any.clone().into_affine().unwrap(), param);
    assert!(evaluate_any(&any, &BTreeMap::new())
        .unwrap_err()
        .contains("parameterized"));
    let mut mixed = average_bounds(&base(), "S", 2).unwrap();
    mixed.schema_version = "1.2.0".into();
    mixed.parameters = param.parameters.clone();
    mixed.joint_domain = param.joint_domain.clone();
    assert!(mixed
        .validate()
        .iter()
        .any(|e| e.contains("not supported together")));
    assert!(AnyBoundResult::from_json_any(&mixed.to_json_pretty()).is_err());
    assert!(evaluate_any(&mixed, &BTreeMap::new()).is_err());
    assert!(co_bounds::export::export_any(
        &mixed,
        co_bounds::export::Format::Python,
        &Default::default()
    )
    .is_err());
}

#[test]
fn symbolic_average_equals_numeric_averaging() {
    let b = base();
    for levels in [2u32, 3] {
        let ca = average_bounds(&b, "S", levels).unwrap();
        assert!(ca.validate().is_empty(), "{:?}", ca.validate());
        assert_eq!(ca.schema_version, "1.1.0");
        assert_eq!(ca.lower.n_terms(), levels as usize * b.lower.terms.len());
        let mut rng = Rng::new(17 + u64::from(levels));
        for i in 0..40 {
            let j = random_joint(&mut rng, levels, i % 5 == 0);
            let p = j.observables(&ca.observables, true).unwrap();
            let r = evaluate_any(&ca, &p).unwrap();
            let num_avg = average_numeric(&b, "S", levels, &j).unwrap();
            assert_eq!(r.lower.value, num_avg.lower, "levels {levels} draw {i}");
            assert_eq!(r.upper.value, num_avg.upper, "levels {levels} draw {i}");
            // an empty stratum is skipped, not evaluated
            if i % 5 == 0 {
                let ValueDetail::Average(st) = &r.lower.detail else {
                    panic!("not an average")
                };
                assert!(st[0].weight.is_zero() && st[0].value.is_none());
            }
            // f64 evaluation agrees
            let pf: BTreeMap<String, f64> =
                p.iter().map(|(k, v)| (k.clone(), num::to_f64(v))).collect();
            let lf = ca.lower.eval_f64(&|s| pf.get(s).copied()).unwrap();
            assert!((lf - num::to_f64(&num_avg.lower)).abs() < 1e-12);
        }
    }
}

#[test]
fn average_round_trips_through_json_and_text() {
    let b = base();
    let ca = average_bounds(&b, "S", 2).unwrap();
    let json = ca.to_json_pretty();
    let back = AnyBoundResult::from_json_any(&json).unwrap();
    assert_eq!(back, ca);
    assert!(back.has_average());
    // the affine reader points to the right one
    let err = BoundResult::from_json_str(&json).unwrap_err();
    assert!(err.problems[0].contains("from_json_any"), "{err:?}");
    // an affine document reads as AnyBoundResult and converts back
    let affine = AnyBoundResult::from_json_any(&b.to_json_pretty()).unwrap();
    assert_eq!(affine.into_affine().unwrap(), b);
    let t = text::render_any(&ca);
    assert!(t.contains("AVERAGE over S"), "{t}");
    assert!(t.contains("p[S=1] * MAX {"), "{t}");
    assert!(t.contains("Terms: 16 lower, 16 upper"), "{t}");
}

#[test]
fn average_weights_are_normalized_even_for_a_legacy_base() {
    let mut b = base();
    // Old bounds lack base completeness proofs, but the newly constructed
    // covariate weights are complete by construction.
    b.extensions = None;
    let ca = average_bounds(&b, "S", 2).unwrap();
    assert_eq!(
        co_bounds::eval::normalized_groups(&ca).unwrap(),
        vec![vec!["p_S_0".to_string(), "p_S_1".to_string()]]
    );
    let mut p = BTreeMap::new();
    for (name, o) in &ca.observables.0 {
        if !o.event.contains_key("S") {
            p.insert(name.clone(), num::parse_canonical("1/4").unwrap());
        }
    }
    for (w0, w1, valid) in [
        ("1/2", "1/2", true),
        ("1/2", "0", false),
        ("1/4", "1/4", false),
        ("1", "0", true),
    ] {
        p.insert("p_S_0".into(), num::parse_canonical(w0).unwrap());
        p.insert("p_S_1".into(), num::parse_canonical(w1).unwrap());
        let row = evaluate_any(&ca, &p).unwrap();
        assert_eq!(row.valid, valid, "{w0}, {w1}: {row:?}");
        assert_eq!(row.probability_violations.is_empty(), valid);
        assert!(row.violations.is_empty());
    }
}

fn tampered(f: impl Fn(&mut serde_json::Value)) -> Vec<String> {
    let ca = average_bounds(&base(), "S", 2).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&ca.to_json_pretty()).unwrap();
    f(&mut v);
    match AnyBoundResult::from_json_any(&v.to_string()) {
        Ok(_) => Vec::new(),
        Err(e) => e.problems,
    }
}

#[test]
fn normative_checks_reject_malformed_averages() {
    assert!(tampered(|_| {}).is_empty());
    // schema 1.0 cannot carry an average
    let p = tampered(|v| v["schema_version"] = "1.0.0".into());
    assert!(p.iter().any(|m| m.contains("1.1")), "{p:?}");
    // a newer minor version is rejected
    let p = tampered(|v| v["schema_version"] = "1.5.0".into());
    assert!(p.iter().any(|m| m.contains("newer")), "{p:?}");
    // the weight must be p(S = level)
    let p = tampered(|v| {
        let w = v["lower"]["strata"][1]["weight"].clone();
        v["lower"]["strata"][0]["weight"] = w;
    });
    assert!(p.iter().any(|m| m.contains("weight")), "{p:?}");
    // a stratum's observables must be conditioned on its level
    let p = tampered(|v| {
        let b = v["lower"]["strata"][1]["bound"].clone();
        v["lower"]["strata"][0]["bound"] = b;
    });
    assert!(p.iter().any(|m| m.contains("not conditioned")), "{p:?}");
    // duplicate levels
    let p = tampered(|v| v["upper"]["strata"][1]["level"] = 0.into());
    assert!(p.iter().any(|m| m.contains("twice")), "{p:?}");
    // the leaves of the lower bound are max
    let p = tampered(|v| v["lower"]["strata"][0]["bound"]["kind"] = "min".into());
    assert!(p.iter().any(|m| m.contains("\"max\"")), "{p:?}");
    // unknown kinds are rejected with a clear message
    let p = tampered(|v| v["lower"]["kind"] = "support_function".into());
    assert!(p.iter().any(|m| m.contains("unknown bound kind")), "{p:?}");
}

#[test]
fn averaged_result_evaluates_on_counts_with_an_empty_stratum() {
    let b = base();
    let ca = average_bounds(&b, "S", 2).unwrap();
    let vars: Vec<String> = ["S", "Z", "X", "Y"].map(String::from).to_vec();
    let mut rows: Vec<(Vec<u32>, Q)> = Vec::new();
    for z in 0..2u32 {
        for x in 0..2u32 {
            for y in 0..2u32 {
                rows.push((vec![1, z, x, y], num::int(i64::from(1 + z + 2 * x + y))));
            }
        }
    }
    let p = probabilities_from_counts(&ca, &vars, &rows).unwrap();
    let r = evaluate_any(&ca, &p).unwrap();
    // all mass in S = 1: the average is the base bound on that stratum
    let j = Joint::from_table(&(vars.clone(), rows.clone())).unwrap();
    let base_at = j.restrict("S", 1).unwrap();
    let pb = base_at.observables(&b.observables, false).unwrap();
    let rb = co_bounds::eval::evaluate(&b, &pb).unwrap();
    assert_eq!(
        (r.lower.value.clone(), r.upper.value.clone()),
        (rb.lower, rb.upper)
    );
    let row = r.to_json(true);
    assert_eq!(
        row["lower_detail"]["strata"][0]["bound"],
        serde_json::Value::Null
    );
    match &ca.lower {
        BoundExpr::Average(a) => assert_eq!(a.covariate, "S"),
        BoundExpr::Affine(_) => panic!("expected an average"),
    }
}

/// `spec/examples/balke-pearl-covariate-average.bound.json`: the Balke-Pearl bound averaged
/// over a binary covariate S, the reference document of bound kind `average` for exporters
/// (B1) and the engine (B2). Regenerate with `CO_COV_UPDATE_REPORT=1`.
#[test]
fn spec_example_is_up_to_date() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let m = Model::from_json_str(
        &std::fs::read_to_string(root.join("spec/examples/balke-pearl.cobound")).unwrap(),
    )
    .unwrap();
    let b = solve(&m, &SolveOptions::default(), &CddBackend)
        .unwrap()
        .result;
    let doc = average_bounds(&b, "S", 2).unwrap().to_json_pretty();
    let path = root.join("spec/examples/balke-pearl-covariate-average.bound.json");
    if std::env::var_os("CO_COV_UPDATE_REPORT").is_some() {
        std::fs::write(&path, &doc).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(&path).unwrap_or_default(),
        doc,
        "{} is out of date; run CO_COV_UPDATE_REPORT=1 cargo test -p co-cov --test average",
        path.display()
    );
    AnyBoundResult::from_json_any(&doc).unwrap();
}

#[test]
fn averaged_result_preserves_an_embedded_base_model() {
    let mut b = base();
    let model: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data("jonzon_base.cobound")).unwrap())
            .unwrap();
    b.embed_model(model).unwrap();
    assert_eq!(b.schema_version, "1.4.0");
    // Conditioning clones the base result, so it keeps the embedded model.
    let c = condition_bounds(&b, "S", 1).unwrap();
    assert_eq!(c.model, b.model);
    assert_eq!(c.schema_version, "1.4.0");
    assert!(c.validate().is_empty(), "{:?}", c.validate());
    // Averaging preserves the embedded model and reports schema 1.4.
    let ca = average_bounds(&b, "S", 2).unwrap();
    assert_eq!(ca.model, b.model);
    assert_eq!(ca.schema_version, "1.4.0");
    assert!(ca.validate().is_empty(), "{:?}", ca.validate());
    let back = AnyBoundResult::from_json_any(&ca.to_json_pretty()).unwrap();
    assert_eq!(back, ca);
    // Without an embedded model the average stays a plain 1.1 document.
    let plain = average_bounds(&base(), "S", 2).unwrap();
    assert!(plain.model.is_none());
    assert_eq!(plain.schema_version, "1.1.0");
}
