use std::collections::BTreeMap;

use co_bounds::ast::Observable;
use co_cov::{average::condition_observable, ScmSampler};
use co_model::Model;
use serde_json::{json, Value};

fn document() -> Value {
    serde_json::from_str(include_str!("data/jonzon_base.cobound")).unwrap()
}

fn sampler_error(doc: Value) -> String {
    let model = Model::from_json_str(&doc.to_string()).unwrap();
    ScmSampler::new(&model).unwrap_err().to_string()
}

#[test]
fn sampler_rejects_non_joint_regimes_and_joint_with_arms() {
    let mut doc = document();
    doc["schema_version"] = json!("1.1.0");
    doc["observation"] = json!({"regime": "marginal", "tables": [{"variables": ["X", "Y"]}]});
    assert!(sampler_error(doc.clone()).contains("joint observation regime only"));
    doc["observation"] = json!({"regime": "joint", "arms": [{"do": {"X": 1}, "observe": ["Y"]}]});
    assert!(sampler_error(doc).contains("joint observation regime only"));
}

#[test]
fn sampler_still_rejects_legacy_hidden_extension() {
    let mut doc = document();
    doc["extensions"] = json!({"x-hidden": ["X"]});
    assert!(sampler_error(doc).contains("does not support hidden variables"));
}

#[test]
fn conditioning_preserves_intervention_and_rejects_covariate_overlap() {
    let o = Observable {
        event: [("Y".into(), 1)].into_iter().collect(),
        given: BTreeMap::new(),
        intervention: [("X".into(), 1)].into_iter().collect(),
        display: None,
    };
    let c = condition_observable(&o, "S", 0).unwrap();
    assert_eq!(c.intervention, o.intervention);
    assert_eq!(c.given.get("S"), Some(&0));
    assert_eq!(c.symbol(), "p_Y_1__S_0__do_X_1");
    assert!(condition_observable(&o, "X", 0).is_err());
}
