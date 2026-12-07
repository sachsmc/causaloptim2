//! Embedded-model support (bound-result schema 1.4): old results without a `model` still
//! read, an embedded `.cobound` round-trips, a semantic change to the embedded model is
//! rejected (its canonical hash no longer matches `provenance.model_hash`), and
//! presentation changes (metadata, layout, labels) preserve the hash. `map_bounds`
//! preserves the embedded model; core `solve` does not embed automatically.

use co_bounds::ast::{AnyBoundResult, BoundExpr, SCHEMA_VERSION_1_4};
use co_bounds::{model_hash, model_hash_value, solve, BoundResult, CddBackend, SolveOptions};
use co_model::Model;
use serde_json::{json, Value};

fn model_text() -> String {
    r#"{
  "schema_version": "1.0.0",
  "metadata": {"title": "Balke-Pearl"},
  "variables": [{"name": "Z", "levels": 2}, {"name": "X", "levels": 2}, {"name": "Y", "levels": 2}],
  "edges": [{"from": "Z", "to": "X"}, {"from": "X", "to": "Y"}],
  "latent_sets": [{"members": ["X", "Y"]}],
  "query": "ATE(X -> Y)",
  "layout": {"nodes": {"Z": {"x": 0, "y": 0}}}
}"#
    .to_string()
}

fn solved() -> BoundResult {
    let m = Model::from_json_str(&model_text()).unwrap();
    solve(&m, &SolveOptions::default(), &CddBackend)
        .unwrap()
        .result
}

fn embedded() -> BoundResult {
    let mut r = solved();
    r.embed_model(serde_json::from_str(&model_text()).unwrap())
        .unwrap();
    r
}

#[test]
fn solve_does_not_embed_and_old_results_still_read() {
    let r = solved();
    assert!(r.model.is_none(), "solve must not embed automatically");
    assert_ne!(r.schema_version, SCHEMA_VERSION_1_4);
    assert!(r.validate().is_empty(), "{:?}", r.validate());
    // An old document (no `model`) reads back unchanged.
    let text = r.to_json_pretty();
    assert!(!text.contains("\"model\""));
    let back = BoundResult::from_json_str(&text).unwrap();
    assert_eq!(back, r);
    assert!(back.model.is_none());
    let back_any = AnyBoundResult::from_json_any(&text).unwrap();
    assert!(back_any.model.is_none());
}

#[test]
fn embedding_different_model_cannot_rewrite_provenance() {
    let mut result = solved();
    let before = result.clone();
    let mut other: Value = serde_json::from_str(&model_text()).unwrap();
    other["variables"][2]["levels"] = json!(3);
    assert!(result.embed_model(other).is_err());
    assert_eq!(result, before);
}

#[test]
fn embedded_model_round_trips_and_validates() {
    let r = embedded();
    assert_eq!(r.schema_version, "1.4.0");
    assert_eq!(r.schema_version, SCHEMA_VERSION_1_4);
    assert_eq!(
        r.provenance.model_hash,
        model_hash_value(r.model.as_ref().unwrap()).unwrap()
    );
    let m = Model::from_json_str(&model_text()).unwrap();
    assert_eq!(r.provenance.model_hash, model_hash(m.document()).unwrap());
    assert!(r.validate().is_empty(), "{:?}", r.validate());
    // Round trip through JSON, via both readers.
    let text = r.to_json_pretty();
    assert!(text.contains("\"model\""));
    let back = BoundResult::from_json_str(&text).unwrap();
    assert_eq!(back, r);
    let back_any = AnyBoundResult::from_json_any(&text).unwrap();
    assert_eq!(back_any.model, r.model);
    assert!(back_any.validate().is_empty(), "{:?}", back_any.validate());
    // The embedded document keeps metadata/layout verbatim.
    assert_eq!(
        back.model.as_ref().unwrap()["metadata"]["title"],
        "Balke-Pearl"
    );
    assert!(back.model.as_ref().unwrap()["layout"].is_object());
}

#[test]
fn semantic_tamper_of_the_embedded_model_is_rejected() {
    let r = embedded();
    let mut v: Value = serde_json::from_str(&r.to_json_pretty()).unwrap();
    // A semantic change: one more level for Y.
    v["model"]["variables"][2]["levels"] = json!(3);
    let text = v.to_string();
    let err = BoundResult::from_json_str(&text).unwrap_err();
    assert!(
        err.problems
            .iter()
            .any(|p| p.contains("embedded model hash")),
        "{err:?}"
    );
    // ... and via the any-reader / validate directly.
    let any_err = AnyBoundResult::from_json_any(&text).unwrap_err();
    assert!(
        any_err
            .problems
            .iter()
            .any(|p| p.contains("embedded model hash")),
        "{any_err:?}"
    );
    let mut bad = r.clone();
    bad.model = Some(v["model"].clone());
    assert!(bad
        .validate()
        .iter()
        .any(|p| p.contains("embedded model hash")));

    // A semantic graph change is rejected too.
    let mut v2: Value = serde_json::from_str(&r.to_json_pretty()).unwrap();
    v2["model"]["edges"].as_array_mut().unwrap().pop();
    let mut bad2 = r.clone();
    bad2.model = Some(v2["model"].clone());
    assert!(bad2
        .validate()
        .iter()
        .any(|p| p.contains("embedded model hash")));
}

#[test]
fn presentation_changes_preserve_the_hash() {
    let r = embedded();
    // metadata, layout and variable labels/descriptions are presentation only.
    let mut v: Value = serde_json::from_str(&r.to_json_pretty()).unwrap();
    v["model"]["metadata"]["title"] = json!("renamed");
    v["model"]["metadata"]["extra"] = json!({"x": 1});
    v["model"]["layout"]["nodes"]["Z"]["x"] = json!(999);
    v["model"]["variables"][0]["description"] = json!("instrument");
    v["model"]["variables"][1]["labels"] = json!(["no", "yes"]);
    let text = v.to_string();
    assert!(BoundResult::from_json_str(&text).is_ok());
    assert!(AnyBoundResult::from_json_any(&text).is_ok());
    let mut r2 = r.clone();
    r2.model = Some(v["model"].clone());
    assert!(r2.validate().is_empty(), "{:?}", r2.validate());
    assert_eq!(
        r2.provenance.model_hash,
        model_hash_value(r2.model.as_ref().unwrap()).unwrap()
    );
}

#[test]
fn embedded_model_requires_schema_1_4() {
    let mut r = embedded();
    r.schema_version = "1.3.0".to_string();
    assert!(r
        .validate()
        .iter()
        .any(|p| p.contains("embedded model requires schema 1.4")));
}

#[test]
fn embed_model_rejects_a_non_cobound_value_and_leaves_the_result_unchanged() {
    let mut r = solved();
    let before = r.clone();
    assert!(r.embed_model(json!({"not": "a model"})).is_err());
    assert!(r.embed_model(Value::Null).is_err());
    assert_eq!(r, before);
}

#[test]
fn embed_cobound_agrees_with_embed_model() {
    let text = model_text();
    let m = Model::from_json_str(&text).unwrap();
    let mut a = solved();
    a.embed_cobound(m.document()).unwrap();
    let mut b = solved();
    b.embed_model(serde_json::from_str(&text).unwrap()).unwrap();
    assert_eq!(a, b);
    assert!(a.validate().is_empty());
}

#[test]
fn map_bounds_and_any_conversions_preserve_the_model() {
    let r = embedded();
    let any = r.clone().into_any();
    assert_eq!(any.model, r.model);
    assert_eq!(any.schema_version, r.schema_version);
    assert!(any.validate().is_empty(), "{:?}", any.validate());
    let back = any.into_affine().unwrap();
    assert_eq!(back, r);
    // `to_any` as well.
    assert_eq!(r.to_any().model, r.model);
}

#[test]
fn embedded_model_on_an_averaged_result_validates() {
    // `embed_model` is generic over the bound representation (`AnyBoundResult` too).
    let mut any = solved().into_any();
    any.embed_model(serde_json::from_str(&model_text()).unwrap())
        .unwrap();
    assert_eq!(any.schema_version, "1.4.0");
    assert!(any.validate().is_empty(), "{:?}", any.validate());
    let back = AnyBoundResult::from_json_any(&any.to_json_pretty()).unwrap();
    assert_eq!(back, any);
    // Mapping the bounds of a result keeps the embedded model.
    let mapped = back.map_bounds(|b: BoundExpr| b);
    assert_eq!(mapped.model, any.model);
}
