use std::collections::BTreeMap;

use co_bounds::{evaluate, num, BoundResult};
use serde_json::json;

fn bounds() -> BoundResult {
    serde_json::from_value(json!({
        "schema_version": "1.0.0",
        "query": "test",
        "lower": {"kind": "max", "terms": [
            {"constant": "0", "coefficients": {}},
            {"constant": "1/6", "coefficients": {"p": "1"}},
            {"constant": "1/2", "coefficients": {}},
            {"constant": "1/2", "coefficients": {}}
        ]},
        "upper": {"kind": "min", "terms": [
            {"constant": "1", "coefficients": {}},
            {"constant": "1/2", "coefficients": {}},
            {"constant": "1/6", "coefficients": {"p": "1"}}
        ]},
        "observables": {},
        "sharpness": {"label": "sharp", "reasons": []},
        "provenance": {"engine": "test", "engine_version": "1", "model_hash": "test"}
    }))
    .unwrap()
}

fn point(p: &str) -> BTreeMap<String, num::Q> {
    BTreeMap::from([("p".to_string(), num::parse_lenient(p).unwrap())])
}

#[test]
fn exact_ties_report_all_original_indices_and_first_index() {
    let row = evaluate(&bounds(), &point("1/3")).unwrap();
    assert_eq!(row.lower, num::parse_lenient("1/2").unwrap());
    assert_eq!(row.upper, row.lower);
    assert_eq!(row.lower_active, vec![1, 2, 3]);
    assert_eq!(row.upper_active, vec![1, 2]);
    assert_eq!((row.lower_term, row.upper_term), (1, 1));
    assert!(row.valid);
    for exact in [true, false] {
        let output = row.to_json(exact);
        assert_eq!(output["lower_term"], 1);
        assert_eq!(output["upper_term"], 1);
        assert_eq!(output["lower_active"], json!([1, 2, 3]));
        assert_eq!(output["upper_active"], json!([1, 2]));
    }
}

#[test]
fn distinct_rationals_are_not_tied_even_when_float_precision_would_hide_difference() {
    let row = evaluate(
        &bounds(),
        &point("33333333333333333334/100000000000000000000"),
    )
    .unwrap();
    assert_eq!(row.lower_active, vec![1]);
    assert_eq!(row.upper_active, vec![1]);
    assert_eq!((row.lower_term, row.upper_term), (1, 1));
    let row = evaluate(&bounds(), &point("1/4")).unwrap();
    assert_eq!(row.lower_active, vec![2, 3]);
    assert_eq!(row.upper_active, vec![2]);
    assert_eq!((row.lower_term, row.upper_term), (2, 2));
}

#[test]
fn missing_values_and_empty_bounds_return_errors() {
    let mut b = bounds();
    assert!(evaluate(&b, &BTreeMap::new())
        .unwrap_err()
        .contains("no value for observable p"));
    b.lower.terms.clear();
    assert_eq!(
        evaluate(&b, &point("1/3")).unwrap_err(),
        "the bound has no terms"
    );
    b = bounds();
    b.upper.terms.clear();
    assert_eq!(
        evaluate(&b, &point("1/3")).unwrap_err(),
        "the bound has no terms"
    );
}
