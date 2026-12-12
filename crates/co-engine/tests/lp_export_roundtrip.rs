//! A5 acceptance: the `.ine` committed in `app/e2e/fixtures/` — the native
//! engine `export` (`format: "cdd_ine"`) output that the e2e byte-compares
//! against the UI's own export — parses back through co-poly
//! (`HRep::from_ine`) and re-enumerates to exactly the engine's dual vertices.
//!
//! co-poly is a library (it has no CLI binary of its own), so the round trip
//! is exercised here through co-poly parsing and `h_to_v` — the exact code
//! path a CLI consumer would use.

use std::collections::BTreeSet;

use serde_json::Value;

fn model() -> Value {
    serde_json::from_str(include_str!("../../../corpus/cases/iv_ate.cobound"))
        .expect("IV corpus case parses")
}

fn parse_fixture(side: &str) -> String {
    match side {
        "lower" => include_str!("../../../app/e2e/fixtures/iv_ate_lower.ine").to_string(),
        _ => include_str!("../../../app/e2e/fixtures/iv_ate_upper.ine").to_string(),
    }
}

fn vertex_key(coords: &[String]) -> String {
    coords.join(",")
}

#[test]
fn exported_ine_fixtures_parse_back_through_co_poly() {
    let m = model();
    let solved = co_bounds::solve(
        &co_model::Model::from_json_value(m.clone()).unwrap(),
        &co_bounds::SolveOptions::default(),
        &co_bounds::CddBackend,
    )
    .unwrap();
    for side in ["lower", "upper"] {
        let text = parse_fixture(side);
        assert!(text.starts_with("H-representation"), "{text}");

        // Parse back with co-poly, exactly as a cdd consumer would.
        let h = co_poly::HRep::from_ine(&text)
            .unwrap_or_else(|e| panic!("co-poly could not parse the fixture .ine ({side}): {e}"));
        // Round-trip through .ine again: parsing is stable.
        let again = h.to_ine("roundtrip");
        assert_eq!(co_poly::HRep::from_ine(&again).unwrap(), h);

        // Re-enumerate and compare the exact vertex set with the solve.
        let v = co_poly::h_to_v(&h).unwrap();
        let poly_vertices: BTreeSet<String> = v
            .generators()
            .iter()
            .filter_map(|g| match g {
                co_poly::Generator::Point(x) => {
                    Some(x.iter().map(ToString::to_string).collect::<Vec<_>>())
                }
                _ => None,
            })
            .map(|x| vertex_key(&x))
            .collect();
        let dual = if side == "lower" {
            &solved.lower
        } else {
            &solved.upper
        };
        let engine_vertices: BTreeSet<String> = dual
            .generators
            .points
            .iter()
            .map(|p| vertex_key(&p.iter().map(ToString::to_string).collect::<Vec<_>>()))
            .collect();
        assert_eq!(
            poly_vertices, engine_vertices,
            "vertex set mismatch for {side}"
        );
        // Every re-enumerated vertex is contained in the parsed H-representation.
        for g in v.generators() {
            if let co_poly::Generator::Point(x) = g {
                assert!(h.contains(x), "vertex not in polyhedron ({side})");
            }
        }
    }
}
