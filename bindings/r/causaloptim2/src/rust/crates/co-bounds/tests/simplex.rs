use std::collections::BTreeMap;
use std::path::PathBuf;

use co_bounds::{eval, num, solve, BoundResult, CddBackend, SolveOptions};
use co_model::Model;

fn case(name: &str) -> co_bounds::Solved {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/cases")
        .join(format!("{name}.cobound"));
    let model = Model::from_path(path).unwrap();
    solve(&model, &SolveOptions::default(), &CddBackend).unwrap()
}

#[test]
fn exact_simplex_is_checked_even_when_not_listed_as_implication() {
    let solved = case("confounded_xy");
    let b = BoundResult::from_json_str(&solved.result.to_json_pretty()).unwrap();
    assert!(b.observable_constraints.is_empty());
    assert_eq!(eval::normalized_groups(&b).unwrap().len(), 1);
    for (mass, expected) in [
        ("2", false),
        ("1/2", false),
        ("1", true),
        ("9999999999999999/10000000000000000", false),
    ] {
        let mut p: BTreeMap<_, _> = b
            .observables
            .symbols()
            .map(|s| (s.to_string(), num::zero()))
            .collect();
        p.insert("p_X_0_Y_0".into(), num::parse_lenient(mass).unwrap());
        let row = eval::evaluate(&b, &p).unwrap();
        assert_eq!(row.valid, expected, "mass {mass}");
        assert!(row.violations.is_empty());
        assert_eq!(row.probability_violations.is_empty(), expected);
    }
    // A missing coordinate is not implicitly zero and is not evidence of a complete table.
    let mut p: BTreeMap<_, _> = b
        .observables
        .symbols()
        .map(|s| (s.to_string(), num::zero()))
        .collect();
    p.remove("p_X_1_Y_1");
    p.insert("p_X_0_Y_0".into(), num::parse_lenient("1/2").unwrap());
    assert!(eval::probability_violations(&b, &p).unwrap().is_empty());
    // Legacy files have no completeness metadata, and must not invent it.
    let mut old = b.clone();
    old.extensions = None;
    assert!(eval::probability_violations(&old, &p).unwrap().is_empty());
}

#[test]
fn conditional_strata_are_not_pooled() {
    let b = case("iv_ate").result;
    let p: BTreeMap<_, _> = b
        .observables
        .symbols()
        .map(|s| (s.to_string(), num::parse_lenient("1/4").unwrap()))
        .collect();
    assert_eq!(eval::normalized_groups(&b).unwrap().len(), 2);
    assert!(eval::evaluate(&b, &p).unwrap().valid);
    let mut invalid = p.clone();
    invalid.insert("p_X_0_Y_0__Z_0".into(), num::parse_lenient("1/8").unwrap());
    assert!(!eval::evaluate(&b, &invalid).unwrap().valid);
}

#[test]
fn snap_clamps_and_rescales_only_within_tolerance() {
    let solved = case("confounded_xy");
    let b = &solved.result;
    let tol = num::parse_lenient("1e-9").unwrap();
    let point = |values: &[&str]| -> BTreeMap<String, num::Q> {
        b.observables
            .symbols()
            .zip(values.iter())
            .map(|(s, v)| (s.to_owned(), num::parse_lenient(v).unwrap()))
            .collect()
    };
    let mut exact = point(&["1/4", "1/4", "1/4", "1/4"]);
    let old = exact.clone();
    assert_eq!(
        eval::snap_probabilities(b, &mut exact, &tol).unwrap(),
        num::zero()
    );
    assert_eq!(exact, old);
    let mut p = point(&[
        "0.3333333333333333",
        "0.3333333333333333",
        "0.3333333333333333",
        "0",
    ]);
    let mut compiled = p.clone();
    let diff = eval::snap_probabilities(b, &mut p, &tol).unwrap();
    assert!(diff > num::zero());
    assert_eq!(p.values().cloned().sum::<num::Q>(), num::one());
    assert_eq!(
        eval::snap_compiled_probabilities(solved.compiled.problem(), &mut compiled, &tol).unwrap(),
        diff
    );
    assert_eq!(p, compiled);
    let mut p = point(&["-1e-10", "1/2", "1/2", "0"]);
    assert!(eval::snap_probabilities(b, &mut p, &tol).unwrap() > num::zero());
    assert!(eval::probability_violations(b, &p).unwrap().is_empty());
    let mut bad = point(&["0.251", "1/4", "1/4", "1/4"]);
    assert_eq!(
        eval::snap_probabilities(b, &mut bad, &tol).unwrap(),
        num::zero()
    );
    assert!(!eval::probability_violations(b, &bad).unwrap().is_empty());
    let mut strict = point(&[
        "0.3333333333333333",
        "0.3333333333333333",
        "0.3333333333333333",
        "0",
    ]);
    assert_eq!(
        eval::snap_probabilities(b, &mut strict, &num::zero()).unwrap(),
        num::zero()
    );
    assert!(!eval::probability_violations(b, &strict).unwrap().is_empty());
    let mut legacy = b.clone();
    legacy.extensions = None;
    let mut partial = point(&["0.5000000001", "1/2", "0", "0"]);
    assert!(eval::snap_probabilities(&legacy, &mut partial, &tol).unwrap() > num::zero());
    assert_eq!(partial.values().cloned().sum::<num::Q>(), num::one());
    let mut below = point(&["1/4", "1/4", "0", "0"]);
    assert_eq!(
        eval::snap_probabilities(&legacy, &mut below, &tol).unwrap(),
        num::zero()
    );
}

#[test]
fn missing_cells_and_experimental_arms_use_only_proved_identities() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/cases/confounded_xy.cobound");
    let mut doc: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    doc["schema_version"] = serde_json::json!("1.1.0");
    for observation in [
        serde_json::json!({"regime":"missing_cells", "cells":[{"X":1,"Y":1}]}),
        serde_json::json!({"regime":"joint", "arms":[
            {"do":{"X":0},"observe":["Y"]}, {"do":{"X":1},"observe":["Y"]}
        ]}),
    ] {
        doc["observation"] = observation.clone();
        let model = Model::from_json_value(doc.clone()).unwrap();
        let solved = solve(&model, &SolveOptions::default(), &CddBackend).unwrap();
        let lp = solved.compiled.problem();
        let n = num::int(lp.n_cols() as i64);
        let mut p: BTreeMap<_, _> =
            lp.p.rows
                .iter()
                .map(|o| (o.symbol.clone(), num::zero()))
                .collect();
        for column in &lp.p.columns {
            for &i in column {
                *p.get_mut(&lp.p.rows[i as usize].symbol).unwrap() += num::one() / &n;
            }
        }
        let total: num::Q = p.values().cloned().sum();
        let row = eval::evaluate(&solved.result, &p).unwrap();
        assert!(row.valid, "{observation}: {:?}", row.probability_violations);
        if observation["regime"] == "missing_cells" {
            assert!(total < num::one());
            assert!(eval::normalized_groups(&solved.result).unwrap().is_empty());
        } else {
            assert!(total > num::one());
            assert_eq!(eval::normalized_groups(&solved.result).unwrap().len(), 3);
        }
    }
}
