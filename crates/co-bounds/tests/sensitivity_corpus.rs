//! X2 fixtures are hand-derived 2.0 cases, not part of the 1.x parity corpus.
use co_bounds::num::{self, Q};
use co_bounds::sensitivity::{sensitivity, SensitivityError};
use co_bounds::{evaluate_with_parameters, solve, CddBackend, SolveOptions};
use co_lp::CompileOptions;
use co_model::Model;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

fn map(v: &Value) -> BTreeMap<String, Q> {
    v.as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                num::parse_canonical(v.as_str().unwrap()).unwrap(),
            )
        })
        .collect()
}

#[test]
fn sensitivity_corpus_exact_points() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/sensitivity");
    let mut cases: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|x| x.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".points.json"))
        .collect();
    cases.sort();
    assert!(!cases.is_empty());
    for path in cases {
        let data: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let id = data["case"].as_str().unwrap();
        assert_eq!(
            path.file_name().unwrap().to_str().unwrap(),
            format!("{id}.points.json")
        );
        let model = Model::from_path(dir.join(format!("{id}.cobound"))).unwrap();
        let s = sensitivity(&model, &CompileOptions::default(), &CddBackend).unwrap();
        let solved = solve(&model, &SolveOptions::default(), &CddBackend).unwrap();
        let result =
            co_bounds::BoundResult::from_json_str(&solved.result.to_json_pretty()).unwrap();
        let p = map(&data["probabilities"]);
        for point in data["points"].as_array().unwrap() {
            let theta = map(&point["parameters"]);
            let actual = s.evaluate(&p, &theta);
            let serialized = evaluate_with_parameters(&result, &p, &theta);
            match point["status"].as_str().unwrap() {
                "infeasible" => {
                    assert_eq!(actual, Err(SensitivityError::Infeasible), "{id}: {point}");
                    assert!(serialized.is_err(), "{id}: {point}");
                }
                "ok" => {
                    let expected = (
                        num::parse_canonical(point["lower"].as_str().unwrap()).unwrap(),
                        num::parse_canonical(point["upper"].as_str().unwrap()).unwrap(),
                    );
                    assert_eq!(actual.unwrap(), expected, "{id}: {point}");
                    let value = serialized.unwrap();
                    assert_eq!((value.lower, value.upper), expected, "{id}: {point}");
                }
                status => panic!("unknown status {status}"),
            }
        }
    }
}
