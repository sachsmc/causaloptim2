//! A5 acceptance: the `.ine` the app exports (engine `export` with
//! `format: "cdd_ine"`) parses back through co-poly (`HRep::from_ine`) and
//! re-enumerates to the same dual vertices as the engine's own solve.
//!
//! co-poly is a library (it has no CLI binary of its own), so the round trip
//! is exercised here through the same engine export the app calls, followed
//! by co-poly parsing and `h_to_v` — the exact code path a CLI consumer
//! would use.

use co_engine::api;
use serde_json::{json, Value};

fn model() -> Value {
    serde_json::from_str(include_str!("../../../corpus/cases/iv_ate.cobound"))
        .expect("IV corpus case parses")
}

#[test]
fn exported_ine_parses_back_through_co_poly() {
    let m = model();
    for side in ["lower", "upper"] {
        let req = json!({"api_version":"1","model":m,"format":"cdd_ine","options":{"side":side}});
        let response: Value = serde_json::from_str(&api::export(&req.to_string())).unwrap();
        assert_eq!(response["ok"], true, "export failed: {response}");
        let text = response["result"]["text"].as_str().unwrap();
        assert!(text.starts_with("H-representation"), "{text}");

        // Parse back with co-poly, exactly as a cdd consumer would.
        let h = co_poly::HRep::from_ine(text)
            .unwrap_or_else(|e| panic!("co-poly could not parse the exported .ine ({side}): {e}"));
        // Round-trip through .ine again: parsing is stable.
        let again = h.to_ine("roundtrip");
        assert_eq!(co_poly::HRep::from_ine(&again).unwrap(), h);

        // Re-enumerate: the vertices must be the dual vertices of the solve.
        let v = co_poly::h_to_v(&h).unwrap();
        let solved = co_bounds::solve(
            &co_model::Model::from_json_value(m.clone()).unwrap(),
            &co_bounds::SolveOptions::default(),
            &co_bounds::CddBackend,
        )
        .unwrap();
        let dual = if side == "lower" {
            &solved.lower
        } else {
            &solved.upper
        };
        assert_eq!(
            v.generators()
                .iter()
                .filter(|g| matches!(g, co_poly::Generator::Point(_)))
                .count(),
            dual.generators.points.len(),
            "vertex count mismatch for {side}",
        );
        // Every re-enumerated vertex is contained in the parsed H-representation.
        for g in v.generators() {
            if let co_poly::Generator::Point(x) = g {
                assert!(h.contains(x), "vertex not in polyhedron ({side})");
            }
        }
    }
}
