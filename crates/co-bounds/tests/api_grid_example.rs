//! Worked example from `spec/api.md` §12 (`evaluate_parameter_grid`): a mixed
//! feasible/infeasible grid over named rational parameter maps. Pins the
//! contract the engine JSON function and the Python binding (B2/B5) must
//! reproduce: input order is stable, each point reports its own result or
//! error, and an infeasible point is never a (faux) bound.
//!
//! Model: `Z -> X -> Y`, latent set `{X,Y}`, query `ATE(X -> Y)`, constraint
//! `p{X(Z = 0) = 1} == delta`, parameters `delta ∈ [0,1]`, `unused ∈ [1/4,1/2]`
//! (`unused` appears in no term or domain constraint). Probabilities: every
//! observable `1/4`.

use co_bounds::num::Q;
use std::collections::BTreeMap;

fn q(n: i64, d: i64) -> Q {
    Q::new(n.into(), d.into())
}

#[test]
fn mixed_grid_preserves_order_and_reports_per_point_errors() {
    let model = co_model::Model::from_json_str(
        r#"{"schema_version":"1.0.0","variables":[{"name":"Z","levels":2},{"name":"X","levels":2},{"name":"Y","levels":2}],"edges":[{"from":"Z","to":"X"},{"from":"X","to":"Y"}],"latent_sets":[{"members":["X","Y"]}],"query":"ATE(X -> Y)","constraints":["p{X(Z = 0) = 1} == delta"],"parameters":[{"name":"delta","lower":"0","upper":"1"},{"name":"unused","lower":"1/4","upper":"1/2"}]}"#,
    )
    .unwrap();
    let solved = co_bounds::solve(
        &model,
        &co_bounds::SolveOptions::default(),
        &co_bounds::CddBackend,
    )
    .unwrap();
    let b = solved.result;
    assert_eq!(b.schema_version, "1.2.0");
    let p: BTreeMap<String, Q> = b
        .observables
        .symbols()
        .map(|s| (s.to_string(), q(1, 4)))
        .collect();
    let feasible = BTreeMap::from([("delta".into(), q(1, 2)), ("unused".into(), q(1, 4))]);
    let infeasible = BTreeMap::from([("delta".into(), q(0, 1)), ("unused".into(), q(1, 4))]);
    let also_feasible = BTreeMap::from([("delta".into(), q(1, 2)), ("unused".into(), q(1, 2))]);
    let grid =
        co_bounds::evaluate_parameter_grid(&b, &p, &[feasible.clone(), infeasible, also_feasible]);

    // Point 0 feasible: exact values from spec §12 worked example.
    let row = grid[0].as_ref().expect("point 0 must be feasible");
    assert_eq!((row.lower.clone(), row.upper.clone()), (q(-1, 2), q(1, 2)));
    assert_eq!((row.lower_term, row.upper_term), (1, 4));
    assert_eq!(row.lower_active, vec![1, 5, 6, 7]);
    assert_eq!(row.upper_active, vec![4, 5, 6, 7]);
    assert!(row.valid);
    assert!(row.violations.is_empty());

    // Point 1 infeasible: an error, never a bound.
    assert_eq!(grid[1].as_ref().unwrap_err(), "infeasible joint point");

    // Point 2 feasible again: position in the output matches input position.
    let row2 = grid[2].as_ref().expect("point 2 must be feasible");
    assert_eq!(
        (row2.lower.clone(), row2.upper.clone()),
        (q(-1, 2), q(1, 2))
    );

    // Single-point evaluation agrees with grid point 0.
    let single = co_bounds::evaluate_with_parameters(&b, &p, &feasible).unwrap();
    assert_eq!(single, *row);
    assert!(co_bounds::evaluate(&b, &p).is_err());
}
