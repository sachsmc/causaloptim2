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

#[test]
fn decimal_strings_for_observables_and_parameters_are_exact() {
    let (bounds, mut decimals) = example();
    for value in decimals.as_object_mut().unwrap().values_mut() {
        *value = json!("0.25");
    }
    decimals["p_X_0_Y_0__Z_0"] = json!("0.24999999999999999999");
    decimals["p_X_1_Y_0__Z_0"] = json!("0.25000000000000000001");
    let mut fractions = decimals.clone();
    for value in fractions.as_object_mut().unwrap().values_mut() {
        *value = json!("1/4");
    }
    fractions["p_X_0_Y_0__Z_0"] = json!("24999999999999999999/100000000000000000000");
    fractions["p_X_1_Y_0__Z_0"] = json!("25000000000000000001/100000000000000000000");
    let exact_point = json!({"delta":"50000000000000000001/100000000000000000000","unused":"1/4"});
    let decimal_point = json!({"delta":"0.50000000000000000001","unused":"2.5e-1"});
    let request = |probabilities: &Value, parameters: &Value| json!({"api_version":"1","bounds":bounds,"probabilities":probabilities,"parameters":parameters,"exact":true});
    let reference = call(
        api::evaluate_with_parameters,
        &request(&fractions, &exact_point),
    );
    assert_eq!(reference["ok"], true, "{reference}");
    assert_eq!(
        reference["result"]["upper"],
        "49999999999999999999/100000000000000000000"
    );
    // Exercise each input map independently as well as together through the JSON facade.
    for (p, t) in [
        (&fractions, &decimal_point),
        (&decimals, &exact_point),
        (&decimals, &decimal_point),
    ] {
        let out = call(api::evaluate_with_parameters, &request(p, t));
        assert_eq!(out, reference);
    }
    // This would be feasible if the observable decimals had been rounded to f64.
    let wrong = call(
        api::evaluate_with_parameters,
        &request(&decimals, &json!({"delta":"0.5","unused":"0.25"})),
    );
    assert_eq!(wrong["diagnostics"][0]["code"], "infeasible");
    let grid = call(
        api::evaluate_parameter_grid,
        &json!({"api_version":"1","bounds":bounds,"probabilities":decimals,"points":[decimal_point,{"delta":"0.5","unused":"0.25"},exact_point],"exact":true}),
    );
    assert_eq!(grid["ok"], true, "{grid}");
    assert_eq!(grid["result"]["points"][0]["result"], reference["result"]);
    assert_eq!(grid["result"]["points"][1]["error"]["code"], "infeasible");
    assert_eq!(grid["result"]["points"][2]["result"], reference["result"]);
    let decimal_float = call(
        api::evaluate_with_parameters,
        &json!({"api_version":"1","bounds":bounds,"probabilities":decimals,"parameters":decimal_point,"exact":false}),
    );
    let fraction_float = call(
        api::evaluate_with_parameters,
        &json!({"api_version":"1","bounds":bounds,"probabilities":fractions,"parameters":exact_point,"exact":false}),
    );
    assert_eq!(decimal_float, fraction_float);
}

#[test]
fn lenient_rational_strings_match_canonical_values() {
    let (bounds, mut probabilities) = example();
    for (name, value) in probabilities.as_object_mut().unwrap() {
        *value = if name.contains("_Y_0__") {
            json!("1/2")
        } else {
            json!("0")
        };
    }
    let point = json!({"delta":"1/2","unused":"1/4"});
    let reference = call(
        api::evaluate_with_parameters,
        &json!({"api_version":"1","bounds":bounds,"probabilities":probabilities,"parameters":point,"exact":true}),
    );
    assert_eq!(reference["ok"], true, "{reference}");

    for equivalent in ["2/4", " 1/2 ", "+1/2", "05/10", "0.5/1"] {
        let mut alternate = probabilities.clone();
        for (name, value) in alternate.as_object_mut().unwrap() {
            if name.contains("_Y_0__") {
                *value = json!(equivalent);
            }
        }
        let alternate_point = json!({"delta":equivalent,"unused":"1/4"});
        // Vary each map independently and together, for single and grid calls.
        for (p, t) in [
            (&probabilities, &alternate_point),
            (&alternate, &point),
            (&alternate, &alternate_point),
        ] {
            let single = call(
                api::evaluate_with_parameters,
                &json!({"api_version":"1","bounds":bounds,"probabilities":p,"parameters":t,"exact":true}),
            );
            assert_eq!(single, reference, "{equivalent}: {single}");
            let grid = call(
                api::evaluate_parameter_grid,
                &json!({"api_version":"1","bounds":bounds,"probabilities":p,"points":[t],"exact":true}),
            );
            assert_eq!(grid["ok"], true, "{equivalent}: {grid}");
            assert_eq!(grid["result"]["points"][0]["error"], Value::Null);
            assert_eq!(grid["result"]["points"][0]["result"], reference["result"]);
        }
    }

    // Noncanonical integers are parsed too, even when the resulting point is infeasible.
    let symbol = "p_X_0_Y_1__Z_0";
    for (equivalent, canonical, status) in [("-0", "0", true), ("01", "1", false)] {
        let mut p = probabilities.clone();
        p[symbol] = json!(canonical);
        let req = |p: &Value| json!({"api_version":"1","bounds":bounds,"probabilities":p,"parameters":point,"exact":true});
        let expected = call(api::evaluate_with_parameters, &req(&p));
        assert_eq!(expected["ok"], status, "{expected}");
        if !status {
            assert_eq!(expected["diagnostics"][0]["code"], "infeasible");
        }
        p[symbol] = json!(equivalent);
        assert_eq!(call(api::evaluate_with_parameters, &req(&p)), expected);
    }
}

#[test]
fn malformed_rational_strings_are_rejected() {
    let (bounds, mut probabilities) = example();
    let symbol = probabilities
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap()
        .clone();
    for bad in ["wat", "1/0", "1e4097", "NaN"] {
        probabilities[&symbol] = json!(bad);
        for (api, is_single) in [
            (api::evaluate_with_parameters as fn(&str) -> String, true),
            (api::evaluate_parameter_grid, false),
        ] {
            let mut request = json!({"api_version":"1","bounds":bounds,"probabilities":probabilities,"exact":true});
            if is_single {
                request["parameters"] = json!({"delta":"1/2","unused":"1/4"});
            } else {
                request["points"] = json!([]);
            }
            let out = call(api, &request);
            assert_eq!(out["ok"], false, "{bad}: {out}");
            assert_eq!(
                out["diagnostics"][0]["code"], "invalid_request",
                "{bad}: {out}"
            );
        }
    }
    probabilities[&symbol] = json!("0.25");
    let points = json!([{"delta":" .5 ","unused":"+2.5E-1"},{"delta":"2/4","unused":"1/4"},{"delta":"wat","unused":"1/4"},{"delta":"1/0","unused":"1/4"},{"delta":"1e4097","unused":"1/4"},{"delta":"NaN","unused":"1/4"},{"delta":"1/2","unused":"0.25"}]);
    let out = call(
        api::evaluate_parameter_grid,
        &json!({"api_version":"1","bounds":bounds,"probabilities":probabilities,"points":points,"exact":true}),
    );
    assert_eq!(out["ok"], true, "{out}");
    assert_eq!(out["result"]["points"][0]["error"], Value::Null);
    assert_eq!(out["result"]["points"][1]["error"], Value::Null);
    for i in 2..6 {
        assert_eq!(out["result"]["points"][i]["index"], i);
        assert_eq!(out["result"]["points"][i]["error"]["code"], "invalid");
        let single = call(
            api::evaluate_with_parameters,
            &json!({"api_version":"1","bounds":bounds,"probabilities":probabilities,"parameters":points[i]}),
        );
        assert_eq!(single["diagnostics"][0]["code"], "invalid");
    }
    assert_eq!(out["result"]["points"][6]["error"], Value::Null);
}

#[test]
fn decimal_strings_are_strict_not_snapped() {
    let (bounds, mut probabilities) = example();
    // An excess much smaller than the float-input tolerance remains infeasible.
    probabilities["p_X_0_Y_0__Z_0"] = json!("0.25000000000000000001");
    let point = json!({"delta":"0.5","unused":"0.25"});
    let single = call(
        api::evaluate_with_parameters,
        &json!({"api_version":"1","bounds":bounds,"probabilities":probabilities,"parameters":point,"exact":true}),
    );
    assert_eq!(single["diagnostics"][0]["code"], "infeasible", "{single}");
    let grid = call(
        api::evaluate_parameter_grid,
        &json!({"api_version":"1","bounds":bounds,"probabilities":probabilities,"points":[point],"exact":true}),
    );
    assert_eq!(grid["ok"], true, "{grid}");
    assert_eq!(grid["result"]["points"][0]["error"]["code"], "infeasible");
}
