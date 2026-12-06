//! X2 uses P2's selected generators once for terms and joint-domain constraints.
#![cfg(feature = "lrs")]

use co_bounds::num::{self, Q};
use co_bounds::{
    evaluate_with_parameters, solve, BackendError, CddBackend, Generators, HMatrix, LrsBackend,
    PolyBackend, Redundancy, SolveOptions,
};
use co_model::Model;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::Path;

struct CountingBackend {
    enumerations: Cell<usize>,
    canonicalizations: Cell<usize>,
}
impl PolyBackend for CountingBackend {
    fn name(&self) -> &'static str {
        "counting"
    }
    fn h_to_v(&self, h: &HMatrix) -> Result<Generators, BackendError> {
        self.enumerations.set(self.enumerations.get() + 1);
        CddBackend.h_to_v(h)
    }
    fn h_to_v_with_library(&self, h: &HMatrix) -> Result<(Generators, &'static str), BackendError> {
        Ok((self.h_to_v(h)?, "cddlib"))
    }
    fn v_to_h(&self, dim: usize, points: &[Vec<Q>]) -> Result<HMatrix, BackendError> {
        CddBackend.v_to_h(dim, points)
    }
    fn canonicalize_h(&self, h: &HMatrix) -> Result<HMatrix, BackendError> {
        self.canonicalizations.set(self.canonicalizations.get() + 1);
        CddBackend.canonicalize_h(h)
    }
    fn is_feasible(&self, h: &HMatrix) -> Result<bool, BackendError> {
        CddBackend.is_feasible(h)
    }
}
fn map(value: &serde_json::Value) -> BTreeMap<String, Q> {
    value
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                num::parse_canonical(v.as_str().unwrap()).unwrap(),
            )
        })
        .collect()
}

#[test]
fn parameterized_solve_respects_backend_and_redundancy() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/sensitivity");
    let model = Model::from_path(dir.join("iv_defiers.cobound")).unwrap();
    let data: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("iv_defiers.points.json")).unwrap())
            .unwrap();
    let p = map(&data["probabilities"]);
    let expected: Vec<_> = data["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            if v["status"] == "ok" {
                Some((
                    num::parse_canonical(v["lower"].as_str().unwrap()).unwrap(),
                    num::parse_canonical(v["upper"].as_str().unwrap()).unwrap(),
                ))
            } else {
                None
            }
        })
        .collect();
    for (backend, library) in [
        (&CddBackend as &dyn PolyBackend, "cddlib"),
        (&LrsBackend as &dyn PolyBackend, "lrslib"),
    ] {
        for redundancy in [Redundancy::None, Redundancy::Duplicates, Redundancy::Full] {
            let options = SolveOptions {
                redundancy,
                ..Default::default()
            };
            let solved = solve(&model, &options, backend).unwrap();
            assert_eq!(solved.lower.enumerated_by, library);
            assert_eq!(solved.upper.enumerated_by, library);
            assert_eq!(solved.result.provenance.backend.as_deref(), Some(library));
            assert_eq!(
                solved.result.provenance.options.as_ref().unwrap()["redundancy"],
                redundancy.as_str()
            );
            if redundancy == Redundancy::None {
                assert_eq!(
                    solved.lower.rows_enumerated,
                    solved.lower.problem.h.rows.len()
                );
            }
            for (point, want) in data["points"].as_array().unwrap().iter().zip(&expected) {
                let actual =
                    evaluate_with_parameters(&solved.result, &p, &map(&point["parameters"]))
                        .ok()
                        .map(|v| (v.lower, v.upper));
                assert_eq!(&actual, want, "{library} {redundancy:?}: {point}");
            }
        }
    }
    let counter = CountingBackend {
        enumerations: Cell::new(0),
        canonicalizations: Cell::new(0),
    };
    let solved = solve(
        &model,
        &SolveOptions {
            redundancy: Redundancy::Full,
            ..Default::default()
        },
        &counter,
    )
    .unwrap();
    assert_eq!(counter.enumerations.get(), 2, "one enumeration per dual");
    assert_eq!(
        counter.canonicalizations.get(),
        2,
        "full reduction applied per dual"
    );
    assert_eq!(solved.result.provenance.backend.as_deref(), Some("cddlib"));
}

#[test]
fn equality_lineality_is_preserved_across_backends() {
    let model = Model::from_json_str(
        r#"{
      "schema_version":"1.2.0",
      "variables":[{"name":"Z","levels":2},{"name":"X","levels":2},{"name":"Y","levels":2}],
      "edges":[{"from":"Z","to":"X"},{"from":"X","to":"Y"}],
      "latent_sets":[{"members":["X","Y"]}],"query":"ATE(X -> Y)",
      "constraints":["p{X(Z = 0) = 1} == delta"],
      "parameters":[{"name":"delta","lower":"0","upper":"1"}]
    }"#,
    )
    .unwrap();
    for backend in [
        &CddBackend as &dyn PolyBackend,
        &LrsBackend as &dyn PolyBackend,
    ] {
        for redundancy in [Redundancy::None, Redundancy::Duplicates, Redundancy::Full] {
            let solved = solve(
                &model,
                &SolveOptions {
                    redundancy,
                    ..Default::default()
                },
                backend,
            )
            .unwrap();
            let p = solved
                .result
                .observables
                .symbols()
                .map(|s| (s.to_string(), num::parse_canonical("1/4").unwrap()))
                .collect();
            for (delta, valid) in [("0", false), ("1/2", true), ("1", false)] {
                let theta =
                    BTreeMap::from([("delta".into(), num::parse_canonical(delta).unwrap())]);
                let result = evaluate_with_parameters(&solved.result, &p, &theta);
                assert_eq!(
                    result.is_ok(),
                    valid,
                    "{} {redundancy:?} {delta}",
                    backend.name()
                );
                if let Ok(row) = result {
                    assert_eq!(
                        (num::to_string(&row.lower), num::to_string(&row.upper)),
                        ("-1/2".into(), "1/2".into())
                    );
                }
            }
        }
    }
}
