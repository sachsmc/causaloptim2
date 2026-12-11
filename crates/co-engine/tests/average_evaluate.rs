use co_bounds::{eval, AnyBoundResult};
use co_engine::{api, types};
use serde_json::{json, Value};

fn call(f: fn(&str) -> String, request: &Value) -> Value {
    serde_json::from_str(&f(&request.to_string())).unwrap()
}
fn bounds() -> Value {
    let model: Value =
        serde_json::from_str(include_str!("../../co-cov/tests/data/jonzon_base.cobound")).unwrap();
    let response = call(
        api::covariates,
        &json!({"api_version":"1","model":model,"covariate":"W","levels":2}),
    );
    assert_eq!(response["ok"], true, "{response}");
    let _: types::CovariateResult = serde_json::from_value(response["result"].clone()).unwrap();
    response["result"]["ca"].clone()
}
fn counts(hole: bool) -> Value {
    let mut rows = Vec::new();
    for w in 0..2 {
        for z in 0..2 {
            for x in 0..2 {
                for y in 0..2 {
                    rows.push(json!([
                        w,
                        z,
                        x,
                        y,
                        if w == 0 && hole {
                            0
                        } else if w == 0 {
                            1
                        } else {
                            3
                        }
                    ]));
                }
            }
        }
    }
    json!({"variables":["W","Z","X","Y"],"rows":rows})
}
fn evaluate(b: &Value, field: &str, value: Value, exact: bool) -> Value {
    call(
        api::evaluate,
        &json!({"api_version":"1","bounds":b,field:value,"exact":exact}),
    )
}
#[test]
fn actual_covariate_bounds_evaluate_exact_counts_scenarios_rows_and_export() {
    let b = bounds();
    let parsed = AnyBoundResult::from_json_any(&b.to_string()).unwrap();
    let _: types::AnyBoundResult = serde_json::from_value(b.clone()).unwrap();
    let table = counts(false);
    let input = json!({"counts":table});
    let p = eval::distributions_from_json(&parsed, &input)
        .unwrap()
        .remove(0);
    let expected = eval::evaluate_any(&parsed, &p).unwrap().to_json(true);
    let counted = evaluate(&b, "counts", table.clone(), true);
    assert_eq!(counted["ok"], true, "{counted}");
    assert_eq!(counted["result"]["rows"][0], expected);
    let mut fractional = table.clone();
    for row in fractional["rows"].as_array_mut().unwrap() {
        row[4] = if row[0] == 0 {
            json!("1/3")
        } else {
            json!("1")
        };
    }
    assert_eq!(
        evaluate(&b, "counts", fractional, true)["result"]["rows"][0],
        expected
    );
    assert_eq!(expected["lower"], "-1/2");
    assert_eq!(expected["upper"], "1/2");
    assert_eq!(expected["lower_detail"]["strata"][0]["weight"], "1/4");
    assert_eq!(expected["lower_detail"]["strata"][1]["weight"], "3/4");
    let _: types::AnyEvaluateResult = serde_json::from_value(counted["result"].clone()).unwrap();
    let probabilities: Value = serde_json::to_value(
        p.iter()
            .map(|(k, v)| (k.clone(), co_bounds::num::to_string(v)))
            .collect::<std::collections::BTreeMap<_, _>>(),
    )
    .unwrap();
    let scenarios = evaluate(
        &b,
        "probabilities",
        json!([probabilities, probabilities]),
        true,
    );
    assert_eq!(
        scenarios["result"]["rows"],
        json!([expected, expected]),
        "{scenarios}"
    );
    let mut excess = probabilities.clone();
    excess["p_W_0"] = json!("4/5");
    excess["p_W_1"] = json!("4/5");
    let invalid = evaluate(&b, "probabilities", excess, true);
    assert_eq!(invalid["ok"], true, "{invalid}");
    assert_eq!(invalid["result"]["rows"][0]["valid"], false);
    let mut constrained = b.clone();
    let symbol = "p_X_1_Y_1__W_1_Z_0";
    assert!(constrained["observables"].get(symbol).is_some());
    constrained["observable_constraints"]
        .as_array_mut()
        .unwrap()
        .push(json!({"constant":"0","relation":">=","coefficients":{symbol:"1"}}));
    let mut missing = probabilities.clone();
    missing.as_object_mut().unwrap().remove(symbol);
    let rejected = evaluate(&constrained, "probabilities", missing, true);
    assert_eq!(rejected["ok"], false, "{rejected}");
    let mut rows = Vec::new();
    for row in table["rows"].as_array().unwrap() {
        for _ in 0..row[4].as_u64().unwrap() {
            rows.push(json!([row[0], row[1], row[2], row[3]]));
        }
    }
    let individual = evaluate(
        &b,
        "rows",
        json!({"variables":["W","Z","X","Y"],"rows":rows}),
        true,
    );
    assert_eq!(individual["result"]["rows"][0], expected, "{individual}");
    let float = evaluate(&b, "counts", table, false);
    assert_eq!(float["result"]["rows"][0]["lower"], -0.5);
    assert_eq!(
        float["result"]["rows"][0]["lower_detail"]["strata"][0]["weight"],
        0.25
    );
    for format in ["json", "text", "latex", "js"] {
        let exported = call(
            api::export,
            &json!({"api_version":"1","bounds":b,"format":format}),
        );
        assert_eq!(exported["ok"], true, "{exported}");
        assert!(exported["result"]["text"]
            .as_str()
            .is_some_and(|s| !s.is_empty()));
    }
}
#[test]
fn empty_stratum_invalid_and_duplicate_inputs() {
    let b = bounds();
    let empty = evaluate(&b, "counts", counts(true), true);
    assert_eq!(empty["ok"], true, "{empty}");
    let row = &empty["result"]["rows"][0];
    assert_eq!(row["lower"], "-1/2");
    assert_eq!(row["lower_detail"]["strata"][0]["weight"], "0");
    assert!(row["lower_detail"]["strata"][0]["bound"].is_null());
    let parsed = AnyBoundResult::from_json_any(&b.to_string()).unwrap();
    let p = eval::distributions_from_json(&parsed, &json!({"counts":counts(true)}))
        .unwrap()
        .remove(0);
    let mut p: Value = serde_json::to_value(
        p.iter()
            .map(|(k, v)| (k.clone(), co_bounds::num::to_string(v)))
            .collect::<std::collections::BTreeMap<_, _>>(),
    )
    .unwrap();
    assert_eq!(
        evaluate(&b, "probabilities", p.clone(), true)["result"]["rows"][0],
        *row
    );
    for bad in ["-1/7", "2"] {
        p["p_W_1"] = json!(bad);
        let r = evaluate(&b, "probabilities", p.clone(), true);
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["result"]["rows"][0]["valid"], false, "{r}");
    }
    p["p_W_1"] = json!("1");
    p["p[W=1]"] = json!("1");
    assert_eq!(evaluate(&b, "probabilities", p, true)["ok"], false);
    let duplicate = format!(
        "{{\"api_version\":\"1\",\"bounds\":{},\"probabilities\":{{\"p_W_0\":0,\"p_W_0\":1}}}}",
        b
    );
    let response: Value = serde_json::from_str(&api::evaluate(&duplicate)).unwrap();
    assert_eq!(response["ok"], false, "{response}");
    assert!(response["diagnostics"][0]["message"]
        .as_str()
        .unwrap()
        .contains("duplicate"));
    let duplicate_cols = json!({"variables":["W","Z","X","X"],"rows":[[1,0,0,0,1]]});
    assert_eq!(evaluate(&b, "counts", duplicate_cols, true)["ok"], false);
    assert_eq!(
        evaluate(
            &b,
            "counts",
            json!({"variables":["W","Z","X","Y"],"rows":[]}),
            true
        )["ok"],
        false
    );
    // A missing conditioning cell in a populated covariate stratum is not silently skipped.
    let partial = json!({"variables":["W","Z","X","Y"],"rows":[[1,0,0,0,1]]});
    assert_eq!(evaluate(&b, "counts", partial, true)["ok"], false);
}
#[test]
fn raw_decimal_inputs_stay_exact() {
    let b = bounds();
    let mut p = serde_json::Map::new();
    for (name, info) in b["observables"].as_object().unwrap() {
        p.insert(
            name.clone(),
            if info["given"].as_object().unwrap().is_empty() {
                json!("1/2")
            } else {
                json!("1/4")
            },
        );
    }
    let sym = b["observables"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, v)| !v["given"].as_object().unwrap().is_empty())
        .unwrap()
        .0;
    p.insert(sym.clone(), json!("0.25000000000000000001"));
    let rational = evaluate(&b, "probabilities", Value::Object(p.clone()), true);
    let text = json!({"api_version":"1","bounds":b,"probabilities":p,"exact":true})
        .to_string()
        .replace("\"0.25000000000000000001\"", "0.25000000000000000001");
    let decimal: Value = serde_json::from_str(&api::evaluate(&text)).unwrap();
    assert_eq!(decimal, rational);
    assert_eq!(decimal["ok"], true, "{decimal}");
}

#[test]
fn nested_average_uses_recursive_schema_and_skips_only_zero_contexts() {
    let mut b = bounds();
    let mut obs = serde_json::Map::new();
    for w in 0..2 {
        obs.insert(format!("p_W_{w}"), json!({"event":{"W":w},"given":{}}));
        for z in 0..2 {
            obs.insert(
                format!("p_Z_{z}__W_{w}"),
                json!({"event":{"Z":z},"given":{"W":w}}),
            );
            for x in 0..2 {
                obs.insert(
                    format!("p_X_{x}__W_{w}_Z_{z}"),
                    json!({"event":{"X":x},"given":{"W":w,"Z":z}}),
                );
            }
        }
    }
    let make_bound = |kind: &str| {
        json!({"kind":"average","covariate":"W","strata":(0..2).map(|w| json!({
            "level":w,"weight":format!("p_W_{w}"),"bound":{"kind":"average","covariate":"Z","strata":(0..2).map(|z| json!({
                "level":z,"weight":format!("p_Z_{z}__W_{w}"),"bound":{"kind":kind,"terms":[{"constant":"0","coefficients":{format!("p_X_1__W_{w}_Z_{z}"):"1"}}]}
            })).collect::<Vec<_>>()}
        })).collect::<Vec<_>>()})
    };
    b["lower"] = make_bound("max");
    b["upper"] = make_bound("min");
    b["observables"] = Value::Object(obs);
    // The synthetic nested example replaces the original observables, so it must
    // replace their normalization metadata too.
    let mut groups = vec![vec!["p_W_0".to_string(), "p_W_1".to_string()]];
    for w in 0..2 {
        groups.push(vec![format!("p_Z_0__W_{w}"), format!("p_Z_1__W_{w}")]);
        for z in 0..2 {
            groups.push(vec![
                format!("p_X_0__W_{w}_Z_{z}"),
                format!("p_X_1__W_{w}_Z_{z}"),
            ]);
        }
    }
    b["extensions"] = json!({"x-normalized-observable-groups": groups});
    b["observable_constraints"] = json!([
        {"relation":">=","constant":"0","coefficients":{"p_X_0__W_0_Z_0":"1"}},
        {"relation":">=","constant":"0","coefficients":{"p_X_0__W_0_Z_1":"1"}},
        {"relation":">=","constant":"0","coefficients":{"p_X_0__W_1_Z_0":"1"}}
    ]);
    AnyBoundResult::from_json_any(&b.to_string()).unwrap();
    let _: types::AnyBoundResult = serde_json::from_value(b.clone()).unwrap();
    let p = json!({"p_W_0":"1","p_W_1":"0","p_Z_0__W_0":"1","p_Z_1__W_0":"0","p_X_1__W_0_Z_0":"1/3","p_X_0__W_0_Z_0":"2/3"});
    let r = evaluate(&b, "probabilities", p.clone(), true);
    assert_eq!(r["ok"], true, "{r}");
    let row = &r["result"]["rows"][0];
    assert_eq!(row["valid"], true);
    assert_eq!(row["lower"], "1/3");
    assert!(row["lower_detail"]["strata"][1]["bound"].is_null());
    assert!(row["lower_detail"]["strata"][0]["bound"]["strata"][1]["bound"].is_null());
    let _: types::AnyEvaluateResult = serde_json::from_value(r["result"].clone()).unwrap();
    // Inner Z weights are normalized separately for each W, not summed globally.
    let mut both = json!({"p_W_0":"1/2","p_W_1":"1/2"});
    for w in 0..2 {
        for z in 0..2 {
            both[format!("p_Z_{z}__W_{w}")] = json!("1/2");
            for x in 0..2 {
                both[format!("p_X_{x}__W_{w}_Z_{z}")] = json!("1/2");
            }
        }
    }
    assert_eq!(
        evaluate(&b, "probabilities", both.clone(), true)["result"]["rows"][0]["valid"],
        true
    );
    both["p_Z_1__W_1"] = json!("0");
    let invalid = evaluate(&b, "probabilities", both, true);
    let invalid_row = &invalid["result"]["rows"][0];
    assert_eq!(invalid_row["valid"], false, "{invalid}");
    assert!(!invalid_row["probability_violations"]
        .as_array()
        .unwrap()
        .is_empty());
    let mut missing = p;
    missing.as_object_mut().unwrap().remove("p_X_0__W_0_Z_0");
    assert_eq!(evaluate(&b, "probabilities", missing, true)["ok"], false);
}
