//! The JSON engine call `covariates` (`co_cov::api`): success envelope, role detection,
//! data, and error diagnostics.

use co_bounds::CddBackend;
use co_cov::api::covariates;
use serde_json::{json, Value};

fn model(name: &str) -> Value {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn call(req: Value) -> Value {
    serde_json::from_str(&covariates(&req.to_string(), &CddBackend)).unwrap()
}

#[test]
fn placed_covariate_with_data() {
    // a joint with S independent of Z (as in setting e): (1 + s)(2 + z) h(x, y | s, z)
    let h = |s: u32, z: u32, x: u32, y: u32| 1 + x + 2 * y + s * z + s * x;
    let rows: Vec<Value> = (0..16u32)
        .map(|c| {
            let (s, z, x, y) = ((c >> 3) & 1, (c >> 2) & 1, (c >> 1) & 1, c & 1);
            let tot: u32 = (0..4).map(|k| h(s, z, k >> 1, k & 1)).sum();
            json!([
                s,
                z,
                x,
                y,
                format!("{}/{}", (1 + s) * (2 + z) * h(s, z, x, y), tot)
            ])
        })
        .collect();
    let r = call(json!({
        "api_version": "1",
        "model": model("jonzon_e.cobound"),
        "base": model("jonzon_base.cobound"),
        "covariate": "S",
        "data": {"counts": {"variables": ["S", "Z", "X", "Y"], "rows": rows}},
        "samples": 24,
        "seed": 7,
    }));
    assert_eq!(r["ok"], true, "{r}");
    let res = &r["result"];
    assert_eq!(res["role"], "placed");
    assert_eq!(res["co"]["status"], "available");
    assert_eq!(res["ca"]["schema_version"], "1.1.0");
    assert_eq!(res["hint"]["holds"], true);
    assert!(res["hint"]["label"]
        .as_str()
        .unwrap()
        .contains("not a guarantee"));
    // Proposition 4: ca = co at the data (setting e)
    assert_eq!(res["at_data"]["ca"], res["at_data"]["co"]);
    assert_eq!(
        res["audit"]["average_matches_numeric"],
        res["audit"]["used"]
    );
    assert!(res["verdicts"]["sharpness"]
        .as_str()
        .unwrap()
        .contains("ca"));
}

#[test]
fn ancillary_and_errors() {
    let r = call(json!({"model": model("jonzon_base.cobound"), "covariate": "W", "levels": 2}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["result"]["role"], "ancillary");
    assert_eq!(r["result"]["co"]["status"], "not_applicable");
    let r = call(json!({"model": model("jonzon_base.cobound"), "covariate": "W"}));
    assert_eq!(r["ok"], false);
    assert_eq!(r["diagnostics"][0]["code"], "V501");
    let r = call(json!({"model": model("jonzon_base.cobound")}));
    assert_eq!(r["diagnostics"][0]["code"], "V501");
    let r =
        call(json!({"api_version": "2", "model": model("jonzon_base.cobound"), "covariate": "W"}));
    assert_eq!(r["ok"], false);
    // a placed covariate whose model query differs from the base query
    let mut aug = model("jonzon_a.cobound");
    aug["query"] = json!("p{Y(X = 1) = 1}");
    let r = call(
        json!({"model": aug, "base": model("jonzon_base.cobound"), "covariate": "S", "samples": 0}),
    );
    assert_eq!(r["ok"], false);
    assert!(r["diagnostics"][0]["message"]
        .as_str()
        .unwrap()
        .contains("same query"));
    // invalid JSON
    let r: Value = serde_json::from_str(&covariates("{", &CddBackend)).unwrap();
    assert_eq!(r["ok"], false);
}
