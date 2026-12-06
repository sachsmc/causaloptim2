use co_bounds::num::{self, Q};
use co_bounds::sensitivity::{sensitivity, SensitivityError};
use co_bounds::{solve, CddBackend, HMatrix, LpOutcome, PolyBackend, SolveOptions};
use co_lp::CompileOptions;
use co_model::Model;
use std::collections::{BTreeMap, BTreeSet};

fn model(constraint: &str, parameters: &str) -> Model {
    Model::from_json_str(&format!(r#"{{"schema_version":"1.0.0","variables":[{{"name":"Z","levels":2}},{{"name":"X","levels":2}},{{"name":"Y","levels":2}}],"edges":[{{"from":"Z","to":"X"}},{{"from":"X","to":"Y"}}],"latent_sets":[{{"members":["X","Y"]}}],"query":"ATE(X -> Y)","constraints":[{constraint}],"parameters":[{parameters}]}}"#)).unwrap()
}
fn frac(a: i64, b: i64) -> Q {
    Q::new(a.into(), b.into())
}

#[test]
fn exact_grid_matches_primal_and_iv_extremes() {
    let m = Model::from_json_str(include_str!("data/iv_sensitivity.cobound")).unwrap();
    let s = sensitivity(&m, &CompileOptions::default(), &CddBackend).unwrap();
    let integrated = solve(&m, &SolveOptions::default(), &CddBackend).unwrap();
    let matrix_json = co_bounds::matrices::to_json(&integrated);
    assert_eq!(
        matrix_json["constraint_rows"][0]["d_parameters"]["delta"],
        "1"
    );
    let csv = co_bounds::matrices::to_csv(&integrated);
    assert!(csv
        .iter()
        .any(|(name, body)| name == "constraint_rhs_parameters.csv" && body.contains("delta,1")));
    assert!(csv.iter().any(|(name, _)| name == "joint_bounds.json"));
    assert_eq!(integrated.result.schema_version, "1.2.0");
    let json = integrated.result.to_json_pretty();
    let roundtrip = co_bounds::BoundResult::from_json_str(&json).unwrap();
    assert_eq!(roundtrip, integrated.result);
    assert!(co_bounds::export::export(
        &roundtrip,
        co_bounds::export::Format::Python,
        &Default::default()
    )
    .is_ok());
    let mut invalid = roundtrip.clone();
    invalid.joint_domain = None;
    assert!(!invalid.validate().is_empty());
    invalid = roundtrip.clone();
    invalid.schema_version = "1.1.0".into();
    assert!(!invalid.validate().is_empty());
    let lp = s.compiled.problem();
    let zero_cols: Vec<_> = (0..lp.n_cols())
        .filter(|&j| lp.constraint_rows[0].b[j].0 == num::zero())
        .collect();
    let defier = (0..lp.n_cols())
        .find(|&j| lp.constraint_rows[0].b[j].0 == num::one())
        .unwrap();
    let first = zero_cols[0];
    let second = *zero_cols
        .iter()
        .find(|&&j| lp.p.columns[j] != lp.p.columns[first])
        .expect("need two monotone types with different observables");
    let mono = solve(
        &model(r#""X(Z = 1) >= X(Z = 0)""#, ""),
        &SolveOptions::default(),
        &CddBackend,
    )
    .unwrap();
    let ordinary = solve(&model("", ""), &SolveOptions::default(), &CddBackend);
    // Empty constraint array rather than an empty JSON token.
    let ordinary = ordinary.unwrap();
    for d in 0..=10 {
        let delta = frac(d, 10);
        let mut distinct_p = BTreeSet::new();
        for seed in 0..20 {
            // Use half the allowed defier mass, leaving a nonzero monotone
            // mixture even at delta=1. Its mixing weight varies for every seed.
            let defier_mass = delta.clone() / frac(2, 1);
            let monotone_mass = num::one() - defier_mass.clone();
            let weight = frac(seed + 1, 21);
            let mut q = vec![num::zero(); lp.n_cols()];
            q[first] = monotone_mass.clone() * weight.clone();
            q[second] = monotone_mass * (num::one() - weight);
            q[defier] = defier_mass;
            let p: Vec<Q> = (0..lp.p.n_rows())
                .map(|i| {
                    lp.p.columns
                        .iter()
                        .zip(&q)
                        .filter(|(col, _)| col.contains(&(i as u32)))
                        .map(|(_, x)| x.clone())
                        .sum()
                })
                .collect();
            distinct_p.insert(p.clone());
            let pm: BTreeMap<_, _> = s
                .observables
                .iter()
                .cloned()
                .zip(p.iter().cloned())
                .collect();
            let theta = BTreeMap::from([("delta".to_string(), delta.clone())]);
            let symbolic = s.evaluate(&pm, &theta).unwrap();
            let actual = co_bounds::evaluate_with_parameters(&roundtrip, &pm, &theta).unwrap();
            assert_eq!((actual.lower, actual.upper), symbolic);
            let n = lp.n_cols();
            let mut rows = Vec::new();
            let mut linearity = BTreeSet::new();
            for j in 0..n {
                let mut r = vec![num::zero(); n + 1];
                r[j + 1] = num::one();
                rows.push(r);
            }
            let mut r = vec![num::one(); n + 1];
            r[0] = -num::one();
            linearity.insert(rows.len());
            rows.push(r);
            for (i, pi) in p.iter().enumerate() {
                let mut r = vec![num::zero(); n + 1];
                r[0] = -pi.clone();
                for (j, col) in lp.p.columns.iter().enumerate() {
                    if col.contains(&(i as u32)) {
                        r[j + 1] = num::one();
                    }
                }
                linearity.insert(rows.len());
                rows.push(r);
            }
            let mut r = vec![num::zero(); n + 1];
            r[0] = delta.clone();
            for j in 0..n {
                r[j + 1] = -lp.constraint_rows[0].b[j].0.clone();
            }
            rows.push(r);
            let h = HMatrix {
                dim: n,
                rows,
                linearity,
            };
            let objective: Vec<Q> = std::iter::once(num::zero())
                .chain(
                    lp.objective
                        .as_ref()
                        .unwrap()
                        .alpha
                        .iter()
                        .map(|a| a.0.clone()),
                )
                .collect();
            let opt = |max| match CddBackend.lp(&h, &objective, max).unwrap() {
                LpOutcome::Optimal { value, .. } => value,
                x => panic!("{x:?}"),
            };
            assert_eq!(symbolic, (opt(false), opt(true)), "delta={d} seed={seed}");
            let baseline = if d == 0 {
                Some(&mono)
            } else if d == 10 {
                Some(&ordinary)
            } else {
                None
            };
            if let Some(b) = baseline {
                assert_eq!(
                    symbolic,
                    (
                        b.result.lower.eval(&|k| pm.get(k).cloned()).unwrap().value,
                        b.result.upper.eval(&|k| pm.get(k).cloned()).unwrap().value
                    )
                );
            }
        }
        assert_eq!(distinct_p.len(), 20, "delta={d}/10");
    }
    // A deterministic defier produces valid IV observables, but cannot satisfy delta=0.
    let mut defier_p = vec![num::zero(); lp.p.n_rows()];
    for &i in &lp.p.columns[defier] {
        defier_p[i as usize] = num::one();
    }
    let defier_p: BTreeMap<_, _> = s.observables.iter().cloned().zip(defier_p).collect();
    let grid = [frac(0, 1), frac(1, 1), frac(11, 10)]
        .into_iter()
        .map(|d| BTreeMap::from([("delta".into(), d)]))
        .collect::<Vec<_>>();
    let values = s.grid(&defier_p, &grid);
    let integrated_values = co_bounds::evaluate_parameter_grid(&roundtrip, &defier_p, &grid);
    assert!(integrated_values[0].is_err());
    assert!(integrated_values[1].is_ok());
    assert!(integrated_values[2].is_err());
    assert!(co_bounds::evaluate(&roundtrip, &defier_p).is_err());
    let invalid_p = defier_p.keys().cloned().map(|k| (k, num::zero())).collect();
    assert!(co_bounds::evaluate_with_parameters(&roundtrip, &invalid_p, &grid[1]).is_err());
    assert_eq!(values[0], Err(SensitivityError::Infeasible));
    assert!(values[1].is_ok());
    assert_eq!(values[2], Err(SensitivityError::Infeasible));
    let invalid = BTreeMap::from([("delta".into(), frac(-1, 10))]);
    let p = s
        .observables
        .iter()
        .cloned()
        .map(|n| (n, num::zero()))
        .collect();
    assert_eq!(s.grid(&p, &[invalid])[0], Err(SensitivityError::Infeasible));
    assert!(matches!(
        s.evaluate(&p, &BTreeMap::new()),
        Err(SensitivityError::Input(_))
    ));
}
