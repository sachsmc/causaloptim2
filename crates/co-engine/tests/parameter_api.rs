use co_engine::{api, types};
use serde_json::{json, Value};

fn call(f: fn(&str) -> String, request: &Value) -> Value {
    serde_json::from_str(&f(&request.to_string())).unwrap()
}

fn example() -> (Value, Value) {
    let model = json!({"schema_version":"1.0.0","variables":[{"name":"Z","levels":2},{"name":"X","levels":2},{"name":"Y","levels":2}],"edges":[{"from":"Z","to":"X"},{"from":"X","to":"Y"}],"latent_sets":[{"members":["X","Y"]}],"query":"ATE(X -> Y)","constraints":["p{X(Z = 0) = 1} == delta"],"parameters":[{"name":"delta","lower":"0","upper":"1"},{"name":"unused","lower":"1/4","upper":"1/2"}]});
    let solved = call(api::solve, &json!({"api_version":"1", "model":model}));
    assert_eq!(solved["ok"], true, "{solved}");
    let bounds = solved["result"].clone();
    let p: serde_json::Map<String, Value> = bounds["observables"]
        .as_object()
        .unwrap()
        .keys()
        .map(|k| (k.clone(), json!(0.25)))
        .collect();
    (bounds, Value::Object(p))
}

#[test]
fn worked_example_and_wire_types() {
    let (bounds, probabilities) = example();
    let parsed: types::BoundResult = serde_json::from_value(bounds.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), bounds);
    let points = json!([{"delta":"1/2","unused":"1/4"},{"delta":"0","unused":"1/4"},{"delta":0.5,"unused":0.5}]);
    let req = json!({"api_version":"1","bounds":bounds,"probabilities":probabilities,"points":points,"exact":true});
    let response = call(api::evaluate_parameter_grid, &req);
    let row = json!({"lower":"-1/2","upper":"1/2","lower_term":1,"upper_term":4,"lower_active":[1,5,6,7],"upper_active":[4,5,6,7],"valid":true,"violations":[],"probability_violations":[]});
    assert_eq!(
        response,
        json!({"api_version":"1","ok":true,"diagnostics":[],"result":{"points":[
            {"index":0,"result":row,"error":null},
            {"index":1,"result":null,"error":{"code":"infeasible","message":"infeasible joint point"}},
            {"index":2,"result":row,"error":null}
        ]}})
    );
    let typed: types::ParameterGridResult =
        serde_json::from_value(response["result"].clone()).unwrap();
    assert_eq!(serde_json::to_value(typed).unwrap(), response["result"]);
    let one = call(
        api::evaluate_with_parameters,
        &json!({"api_version":"1","bounds":bounds,"probabilities":probabilities,"parameters":points[0],"exact":true}),
    );
    assert_eq!(one["result"], row);
    let float = call(
        api::evaluate_with_parameters,
        &json!({"api_version":"1","bounds":bounds,"probabilities":probabilities,"parameters":points[0]}),
    );
    assert_eq!(float["result"]["lower"], -0.5);
}

#[test]
fn request_and_per_point_errors_are_distinct() {
    let (bounds, probabilities) = example();
    let points = json!([{"delta":0,"unused":"1/4"},{"delta":"wat","unused":"1/4"},null,{"delta":"1/2"},{"delta":"1/2","unused":"1/4","unknown":0},{"delta":"1/2","unused":"3/4"},{"delta":"1/2","unused":"1/4"}]);
    let req =
        json!({"api_version":"1","bounds":bounds,"probabilities":probabilities,"points":points});
    let out = call(api::evaluate_parameter_grid, &req);
    let rows = out["result"]["points"].as_array().unwrap();
    assert_eq!(rows.len(), 7);
    for (i, expected) in [
        "infeasible",
        "invalid",
        "invalid",
        "invalid",
        "invalid",
        "infeasible",
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(rows[i]["index"], i);
        assert_eq!(rows[i]["result"], Value::Null);
        assert_eq!(rows[i]["error"]["code"], *expected);
    }
    assert_eq!(rows[6]["error"], Value::Null);
    for point in &points.as_array().unwrap()[..6] {
        let single = call(
            api::evaluate_with_parameters,
            &json!({"api_version":"1","bounds":bounds,"probabilities":probabilities,"parameters":point}),
        );
        assert_eq!(single["ok"], false);
        assert_eq!(
            single["diagnostics"][0]["code"],
            rows[points
                .as_array()
                .unwrap()
                .iter()
                .position(|x| x == point)
                .unwrap()]["error"]["code"]
        );
    }
    let empty = call(
        api::evaluate_parameter_grid,
        &json!({"api_version":"1","bounds":bounds,"probabilities":probabilities,"points":[]}),
    );
    assert_eq!(empty["result"]["points"], json!([]));
    let symbol = bounds["observables"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap();
    let display = bounds["observables"][symbol]["display"].as_str().unwrap();
    let mut alias_p = probabilities.clone();
    let value = alias_p.as_object_mut().unwrap().remove(symbol).unwrap();
    alias_p[display] = value.clone();
    let alias = call(
        api::evaluate_parameter_grid,
        &json!({"api_version":"1","bounds":bounds,"probabilities":alias_p,"points":[]}),
    );
    assert_eq!(alias["ok"], true, "{alias}");
    alias_p[symbol] = value;
    let duplicate = call(
        api::evaluate_parameter_grid,
        &json!({"api_version":"1","bounds":bounds,"probabilities":alias_p,"points":[]}),
    );
    assert_eq!(duplicate["diagnostics"][0]["code"], "invalid_request");
    for bad in [json!({}), json!({"unknown":0}), json!([]), json!(null)] {
        let out = call(
            api::evaluate_parameter_grid,
            &json!({"api_version":"1","bounds":bounds,"probabilities":bad,"points":[]}),
        );
        assert_eq!(out["ok"], false);
        assert_eq!(out["diagnostics"][0]["code"], "invalid_request");
    }
    let bad = call(
        api::evaluate_parameter_grid,
        &json!({"api_version":"1","bounds":{},"probabilities":probabilities,"points":[]}),
    );
    assert_eq!(bad["diagnostics"][0]["code"], "invalid_request");
}

#[test]
fn json_numbers_are_exact_decimals_without_f64_rounding() {
    let (bounds, probabilities) = example();
    let request = format!(
        r#"{{"api_version":"1","bounds":{},"probabilities":{},"points":[{{"delta":0.5,"unused":0.25}},{{"delta":0.50000000000000000001,"unused":0.25}}],"exact":true}}"#,
        bounds, probabilities
    );
    let out: Value = serde_json::from_str(&api::evaluate_parameter_grid(&request)).unwrap();
    assert_eq!(out["result"]["points"][0]["result"]["lower"], "-1/2");
    assert_eq!(out["result"]["points"][1]["error"]["code"], "infeasible");
}
