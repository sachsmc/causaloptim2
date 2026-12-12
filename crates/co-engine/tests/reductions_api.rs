use co_bounds::{BoundResult, CddBackend};
use co_engine::{api, types};
use serde_json::{json, Value};

fn call(f: fn(&str) -> String, request: Value) -> Value {
    serde_json::from_str(&f(&request.to_string())).unwrap()
}
fn model() -> Value {
    json!({"schema_version":"1.0.0", "variables":[{"name":"Z","levels":2},{"name":"X","levels":2},{"name":"Y","levels":2}],
        "edges":[{"from":"Z","to":"X"},{"from":"X","to":"Y"}], "latent_sets":[{"members":["X","Y"]}],
        "query":"ATE(X -> Y)", "constraints":["p{X(Z = 1) = 1} >= p{X(Z = 0) = 1} + 1/5", "p{Y(X = 1) = 1; Y(X = 0) = 0} == 2*p{Y(X = 1) = 0; Y(X = 0) = 1}"]})
}
fn solve(model: &Value, options: Value) -> Value {
    let result = call(
        api::solve,
        json!({"api_version":"1", "model":model, "options":options}),
    );
    assert_eq!(result["ok"], true, "{result}");
    result["result"].clone()
}
#[test]
fn pruning_budget_fallback_is_atomic_and_warns() {
    let m = model();
    let expected = solve(&m, json!({"prune": false}));
    let response = call(
        api::solve,
        json!({"api_version":"1", "model":m, "options":{"prune":true, "prune_budget":0}}),
    );
    assert_eq!(response["ok"], true, "{response}");
    let b = &response["result"];
    assert_eq!(b["lower"], expected["lower"]);
    assert_eq!(b["upper"], expected["upper"]);
    assert_eq!(b["provenance"]["options"]["prune"], false);
    assert_eq!(
        b["provenance"]["options"]["prune_skipped_reason"],
        "budget_exceeded"
    );
    assert_eq!(b["provenance"]["options"]["prune_budget"], 0);
    assert!(
        response["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "W302" && d["severity"] == "warning"),
        "{response}"
    );
    for invalid in [json!(-1), json!(1.5), json!("100"), Value::Null] {
        let response = call(
            api::solve,
            json!({"api_version":"1", "model":m, "options":{"prune_budget":invalid}}),
        );
        assert_eq!(response["ok"], false, "{response}");
    }
}

#[test]
fn pruning_hyperarc_and_certificates_compose() {
    let m = model();
    let default = solve(&m, json!({}));
    let unpruned = solve(&m, json!({"prune":false}));
    assert_eq!(default["provenance"]["options"]["prune"], true);
    assert_eq!(unpruned["provenance"]["options"]["prune"], false);
    let n = |b: &Value| {
        b["lower"]["terms"].as_array().unwrap().len()
            + b["upper"]["terms"].as_array().unwrap().len()
    };
    assert!(
        n(&default) < n(&unpruned),
        "{} vs {}",
        n(&default),
        n(&unpruned)
    );
    let parsed_model = co_model::Model::from_json_str(&m.to_string()).unwrap();
    for prune in [false, true] {
        for hyperarc in [false, true] {
            let b = solve(
                &m,
                json!({"prune":prune,"hyperarc":hyperarc,"certificates":true}),
            );
            assert_eq!(b["provenance"]["options"]["prune"], prune);
            assert_eq!(b["provenance"]["options"]["hyperarc"], hyperarc);
            let b = BoundResult::from_json_str(&b.to_string()).unwrap();
            let lp = co_cert::lp_of_result(&parsed_model, &b).unwrap();
            co_cert::verify_bound_result(&b, &lp).unwrap();
        }
    }
    let data = call(
        api::explain_data,
        json!({"api_version":"1","model":m,"steps":["term_map"]}),
    );
    assert_eq!(data["ok"], true, "{data}");
    let map = data["result"]["term_map"].as_array().unwrap();
    assert!(map.iter().any(|e| e["term"].is_null()), "{map:?}");
    let _: types::ExplainData = serde_json::from_value(data["result"].clone()).unwrap();
}
#[test]
fn parameterized_models_reject_hyperarc_and_record_pruning_skip() {
    let m: Value = serde_json::from_str(include_str!(
        "../../co-bounds/tests/data/iv_sensitivity.cobound"
    ))
    .unwrap();
    let bound = solve(&m, json!({"prune":true}));
    assert_eq!(bound["provenance"]["options"]["prune"], false);
    for f in [api::compile as fn(&str) -> String, api::solve] {
        let response = call(
            f,
            json!({"api_version":"1","model":m,"options":{"hyperarc":true}}),
        );
        assert_eq!(response["ok"], false, "{response}");
        assert_eq!(response["diagnostics"][0]["code"], "B307");
    }
}
#[test]
fn covariate_call_matches_core_and_checks_envelope() {
    let m: Value =
        serde_json::from_str(include_str!("../../co-cov/tests/data/jonzon_base.cobound")).unwrap();
    let req = json!({"api_version":"1","model":m,"covariate":"W","levels":2});
    let raw = req.to_string();
    let expected: Value =
        serde_json::from_str(&co_cov::api::covariates(&raw, &CddBackend)).unwrap();
    let actual = call(api::covariates, req);
    assert_eq!(actual, expected);
    assert_eq!(actual["result"]["role"], "ancillary");
    for format in ["json", "text", "latex", "js"] {
        let output = call(
            api::export,
            json!({"api_version":"1", "bounds":actual["result"]["ca"], "format":format}),
        );
        assert_eq!(output["ok"], true, "{output}");
        assert!(output["result"]["text"].as_str().is_some());
    }
    let bad = call(api::covariates, json!({"model":m}));
    assert_eq!(bad["ok"], false);
}
