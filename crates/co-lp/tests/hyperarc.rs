use co_lp::{compile, CompileOptions, Compiled};
use co_model::Model;

fn iv(extra: &str) -> Compiled {
    let source = format!(
        r#"{{"schema_version":"1.1.0",
        "variables":[{{"name":"Z","levels":2}},{{"name":"X","levels":2}},{{"name":"Y","levels":2}}],
        "edges":[{{"from":"Z","to":"X"}},{{"from":"X","to":"Y"}}],
        "latent_sets":[{{"members":["X","Y"]}}],
        "sides":{{"left":["Z"],"right":["X","Y"]}}, {extra}}}"#
    );
    compile(
        &Model::from_json_str(&source).unwrap(),
        &CompileOptions::default(),
    )
    .unwrap()
}

fn check_fibers(c: &Compiled) {
    let h = c.hyperarc_encoding(100_000).unwrap();
    let obj = c.full.objective.as_ref().unwrap();
    for (i, group) in h.groups.iter().enumerate() {
        let lo = h.lower_representatives[i];
        let hi = h.upper_representatives[i];
        assert!(group.contains(&lo) && group.contains(&hi));
        for &j in group {
            assert_eq!(h.fiber_of[j], i);
            assert_eq!(c.full.p.columns[j], c.full.p.columns[lo]);
            for row in &c.full.constraint_rows {
                assert_eq!(row.b[j], row.b[lo]);
            }
            assert!(obj.alpha[lo] <= obj.alpha[j]);
            assert!(obj.alpha[j] <= obj.alpha[hi]);
        }
        assert_eq!(h.lower.objective.as_ref().unwrap().alpha[i], obj.alpha[lo]);
        assert_eq!(h.upper.objective.as_ref().unwrap().alpha[i], obj.alpha[hi]);
        assert_eq!(h.lower.p.columns[i], c.full.p.columns[lo]);
        assert_eq!(h.upper.p.columns[i], c.full.p.columns[hi]);
    }
    for (a, b) in c.full.constraint_rows.iter().zip(&h.lower.constraint_rows) {
        assert_eq!(a.d, b.d);
        assert_eq!(a.rel, b.rel);
    }
}

#[test]
fn vignette_hyperarcs_and_side_specific_objectives() {
    let c = iv(r#""query":"p{Y(X = 1) = 1}""#);
    let h = c.hyperarc_encoding(32).unwrap();
    assert_eq!(c.full.n_cols(), 16);
    assert_eq!(h.n_hyperarcs, 12);
    assert_eq!(h.groups.len(), 12);
    assert!(h
        .lower
        .objective
        .as_ref()
        .unwrap()
        .alpha
        .iter()
        .zip(&h.upper.objective.as_ref().unwrap().alpha)
        .any(|(a, b)| a != b));
    assert!(c.hyperarc_encoding(31).is_err());
    // Vignette formulas: lower = exists z with X=1,Y=1; upper = no z
    // with X=1,Y=0. Inspect P rather than the response-function objective.
    let lower = &h.lower.objective.as_ref().unwrap().alpha;
    let upper = &h.upper.objective.as_ref().unwrap().alpha;
    for (i, &t) in h.lower_representatives.iter().enumerate() {
        let hits = &c.full.p.columns[t];
        let exists = |y| {
            hits.iter().any(|&r| {
                let event = &c.full.p.rows[r as usize].event;
                event.get("X") == Some(&1) && event.get("Y") == Some(&y)
            })
        };
        assert_eq!(lower[i].is_one(), exists(1));
        assert_eq!(upper[i].is_one(), !exists(0));
    }
    check_fibers(&c);
}

#[test]
fn constraints_split_fibers_and_joint_objective_is_extremized() {
    let base = iv(r#""query":"p{Y(X = 1) = 1} - p{Y(X = 0) = 1}""#);
    check_fibers(&base);
    let c = iv(r#""parameters":[{"name":"delta","lower":"0","upper":"1"}],
        "constraints":["p{Y(X = 1) = 1} <= delta"],
        "query":"p{Y(X = 1) = 1} - p{Y(X = 0) = 1}""#);
    let h = c.hyperarc_encoding(32).unwrap();
    assert_eq!(h.n_hyperarcs, 12);
    assert!(h.groups.len() > h.n_hyperarcs);
    check_fibers(&c);
}

#[test]
fn experimental_observations_split_fibers() {
    let c = iv(
        r#""observation":{"regime":"joint","arms":[{"do":{"X":1},"observe":["Y"]}]},
        "query":"p{Y(X = 1) = 1}""#,
    );
    let h = c.hyperarc_encoding(32).unwrap();
    assert_eq!(h.n_hyperarcs, 12);
    assert!(h.groups.len() > 12);
    check_fibers(&c);
}

#[test]
fn joint_response_restrictions_remain_filtered() {
    let c = iv(r#""constraints":["Y(Z = 1) >= Y(Z = 0)"], "query":"ATE(X -> Y)""#);
    assert_eq!(c.full.n_cols(), 14);
    let h = c.hyperarc_encoding(28).unwrap();
    assert_eq!(h.groups.iter().map(Vec::len).sum::<usize>(), 14);
    check_fibers(&c);
}
