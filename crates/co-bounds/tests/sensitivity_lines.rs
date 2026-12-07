use co_bounds::sensitivity::{sensitivity, SensitivityError};
use co_bounds::{num, CddBackend};
use co_lp::CompileOptions;
use co_model::Model;
use std::collections::BTreeMap;

#[test]
fn joint_equalities_and_unused_parameters_are_enforced() {
    let model = Model::from_json_str(r#"{
      "schema_version":"1.0.0",
      "variables":[{"name":"Z","levels":2},{"name":"X","levels":2},{"name":"Y","levels":2}],
      "edges":[{"from":"Z","to":"X"},{"from":"X","to":"Y"}],
      "latent_sets":[{"members":["X","Y"]}],"query":"ATE(X -> Y)",
      "constraints":["p{X(Z = 0) = 1} == delta"],
      "parameters":[{"name":"delta","lower":"0","upper":"1"},{"name":"unused","lower":"1/4","upper":"1/2"}]
    }"#).unwrap();
    let s = sensitivity(&model, &CompileOptions::default(), &CddBackend).unwrap();
    let result = co_bounds::solve(&model, &Default::default(), &CddBackend)
        .unwrap()
        .result;
    let lp = s.compiled.problem();
    let j = 0;
    let p: BTreeMap<_, _> = s
        .observables
        .iter()
        .enumerate()
        .map(|(i, n)| {
            (
                n.clone(),
                if lp.p.columns[j].contains(&(i as u32)) {
                    num::one()
                } else {
                    num::zero()
                },
            )
        })
        .collect();
    let delta = lp.constraint_rows[0].b[j].0.clone();
    let mut theta = BTreeMap::from([
        ("delta".into(), delta.clone()),
        ("unused".into(), num::parse_canonical("1/4").unwrap()),
    ]);
    assert!(s
        .domain
        .iter()
        .any(|c| c.equality && c.expression.parameters.iter().any(|x| *x != num::zero())));
    assert!(s.evaluate(&p, &theta).is_ok());
    assert!(co_bounds::evaluate_with_parameters(&result, &p, &theta).is_ok());
    theta.insert("delta".into(), num::one() - delta);
    assert_eq!(s.evaluate(&p, &theta), Err(SensitivityError::Infeasible));
    assert!(co_bounds::evaluate_with_parameters(&result, &p, &theta).is_err());
    theta.insert("unused".into(), num::one());
    assert_eq!(s.evaluate(&p, &theta), Err(SensitivityError::Infeasible));
}
