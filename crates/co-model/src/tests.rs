//! Unit tests: loading and validation, side assignment, each condition and diagnostic,
//! confounding diff, size estimate.

use serde_json::{json, Value};

use super::*;
use crate::diag::codes;

fn load(v: Value) -> Model {
    Model::from_json_value(v).unwrap_or_else(|e| panic!("{e}"))
}

fn load_err(v: Value) -> LoadError {
    Model::from_json_value(v).expect_err("expected a load error")
}

fn vars(names: &[&str]) -> Value {
    Value::Array(
        names
            .iter()
            .map(|n| json!({"name": n, "levels": 2}))
            .collect(),
    )
}

fn edges(pairs: &[(&str, &str)]) -> Value {
    Value::Array(
        pairs
            .iter()
            .map(|(a, b)| json!({"from": a, "to": b}))
            .collect(),
    )
}

fn sets(groups: &[&[&str]]) -> Value {
    Value::Array(groups.iter().map(|g| json!({"members": g})).collect())
}

fn model(names: &[&str], es: &[(&str, &str)], ls: &[&[&str]]) -> Model {
    load(
        json!({"schema_version": "1.0.0", "variables": vars(names), "edges": edges(es), "latent_sets": sets(ls)}),
    )
}

fn s(m: &Model, names: &[&str]) -> VarSet {
    m.var_set(names).unwrap()
}

fn iv() -> Model {
    model(&["Z", "X", "Y"], &[("Z", "X"), ("X", "Y")], &[&["X", "Y"]])
}

fn codes_of(d: &[Diagnostic]) -> Vec<&'static str> {
    d.iter().map(|x| x.code).collect()
}

#[test]
fn crate_name_matches_package() {
    assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
}

// ---------------------------------------------------------------- loading and validation

#[test]
fn loads_balke_pearl_and_preserves_presentation_fields() {
    let text = include_str!("../../../spec/examples/balke-pearl.cobound");
    let m = Model::from_json_str(text).unwrap();
    assert_eq!(m.n_vars(), 3);
    assert_eq!(m.latent_sets().len(), 1);
    assert_eq!(m.query(), Some("p{Y(X = 1) = 1} - p{Y(X = 0) = 1}"));
    let again = Model::from_json_str(&m.to_json_string()).unwrap();
    assert_eq!(again.document(), m.document());
    assert!(m.document().layout.is_some() && m.document().metadata.is_some());
}

#[test]
fn rejects_unknown_top_level_field_and_bad_json() {
    let e = load_err(
        json!({"schema_version": "1.0.0", "variables": vars(&["X"]), "edges": [], "bogus": 1}),
    );
    assert_eq!(e.codes(), [codes::INVALID_DOCUMENT]);
    assert!(e.diagnostics[0].message.contains("bogus"));
    let e = Model::from_json_str("{not json").unwrap_err();
    assert_eq!(e.codes(), [codes::INVALID_DOCUMENT]);
    // extensions / metadata may hold anything
    load(
        json!({"schema_version": "1.0.0", "variables": vars(&["X"]), "edges": [],
                "metadata": {"anything": [1, 2]}, "extensions": {"x-foo": {"a": 1}}}),
    );
}

#[test]
fn schema_versions() {
    let base = |v: &str| json!({"schema_version": v, "variables": vars(&["X"]), "edges": []});
    load(base("1.0.0"));
    load(base("1.0.7"));
    load(base("1.1.0"));
    load(base("1.2.0"));
    load(base("1.2.7"));
    let e = load_err(base("1.3.0"));
    assert_eq!(e.codes(), [codes::SCHEMA_VERSION]);
    assert!(e.diagnostics[0].message.contains("Upgrade causaloptim2"));
    assert_eq!(load_err(base("2.0.0")).codes(), [codes::SCHEMA_VERSION]);
    assert_eq!(load_err(base("1.0")).codes(), [codes::SCHEMA_VERSION]);
}

#[test]
fn unknown_names_in_edges_latents_monotone_and_sides() {
    let e = load_err(json!({
        "schema_version": "1.0.0", "variables": vars(&["X", "Y"]),
        "edges": edges(&[("X", "Y"), ("Q", "Y")]),
        "latent_sets": sets(&[&["X", "W"]]),
        "monotone_edges": edges(&[("Y", "X")]),
        "sides": {"left": ["X"], "right": ["Y", "R"]}
    }));
    let c = e.codes();
    for code in [
        codes::UNKNOWN_EDGE_ENDPOINT,
        codes::UNKNOWN_LATENT_MEMBER,
        codes::BAD_MONOTONE_EDGE,
        codes::UNKNOWN_SIDE_VARIABLE,
    ] {
        assert!(c.contains(&code), "{code} missing in {c:?}");
    }
    let d = e
        .diagnostics
        .iter()
        .find(|d| d.code == codes::UNKNOWN_EDGE_ENDPOINT)
        .unwrap();
    assert_eq!(d.path.as_deref(), Some("/edges/1"));
    assert!(d.message.contains('Q'));
}

#[test]
fn levels_below_two_labels_names_duplicates() {
    let e = load_err(json!({
        "schema_version": "1.0.0",
        "variables": [
            {"name": "X", "levels": 1},
            {"name": "Y", "levels": 0},
            {"name": "Z", "levels": 2, "labels": ["a"]},
            {"name": "Z", "levels": 2},
            {"name": "p", "levels": 2},
            {"name": "A_1", "levels": 2}
        ],
        "edges": []
    }));
    let c = e.codes();
    assert_eq!(c.iter().filter(|&&x| x == codes::TOO_FEW_LEVELS).count(), 2);
    assert!(c.contains(&codes::LABEL_COUNT));
    assert!(c.contains(&codes::DUPLICATE_VARIABLE));
    assert_eq!(c.iter().filter(|&&x| x == codes::INVALID_NAME).count(), 2);
    let d = e
        .diagnostics
        .iter()
        .find(|d| d.code == codes::TOO_FEW_LEVELS)
        .unwrap();
    assert_eq!(d.path.as_deref(), Some("/variables/0/levels"));
    assert_eq!(d.nodes, ["X"]);
}

#[test]
fn cycle_is_reported_with_its_edges_and_fixes() {
    let e = load_err(
        json!({"schema_version": "1.0.0", "variables": vars(&["A", "B", "C", "D"]),
                            "edges": edges(&[("D", "A"), ("A", "B"), ("B", "C"), ("C", "A")])}),
    );
    assert_eq!(e.codes(), [codes::CYCLE]);
    let d = &e.diagnostics[0];
    assert_eq!(d.nodes, ["A", "B", "C"]);
    assert_eq!(d.edges.len(), 3);
    assert_eq!(d.fixes.len(), 3);
    assert!(d.message.contains("A → B → C → A"), "{}", d.message);
    assert!(matches!(d.fixes[0].action, FixAction::DeleteEdge { .. }));
}

#[test]
fn self_loop_and_duplicate_edge() {
    let e = load_err(
        json!({"schema_version": "1.0.0", "variables": vars(&["A", "B"]),
                            "edges": edges(&[("A", "A"), ("A", "B"), ("A", "B")])}),
    );
    assert_eq!(e.codes(), [codes::SELF_LOOP, codes::DUPLICATE_EDGE]);
    assert_eq!(e.diagnostics[0].fix.as_deref(), Some("Delete edge A → A."));
}

#[test]
fn latent_sets_need_two_distinct_members() {
    let e = load_err(
        json!({"schema_version": "1.0.0", "variables": vars(&["A", "B"]), "edges": [],
                            "latent_sets": [{"members": ["A", "A"]}, {"members": ["B"]}]}),
    );
    assert_eq!(e.codes(), [codes::BAD_LATENT_SET, codes::BAD_LATENT_SET]);
}

#[test]
fn monotone_edges_must_be_edges() {
    let ok = load(
        json!({"schema_version": "1.0.0", "variables": vars(&["Z", "X"]), "edges": edges(&[("Z", "X")]),
                         "monotone_edges": [{"from": "Z", "to": "X", "direction": "increasing"}]}),
    );
    assert_eq!(ok.monotone_edges(), &[(0, 1)]);
    let e = load_err(
        json!({"schema_version": "1.0.0", "variables": vars(&["Z", "X"]), "edges": edges(&[("Z", "X")]),
                            "monotone_edges": edges(&[("X", "Z")])}),
    );
    assert_eq!(e.codes(), [codes::BAD_MONOTONE_EDGE]);
}

#[test]
fn sides_must_partition() {
    let base = |left: Value, right: Value| {
        json!({"schema_version": "1.0.0", "variables": vars(&["Z", "X", "Y"]), "edges": edges(&[("Z", "X"), ("X", "Y")]),
               "sides": {"left": left, "right": right}})
    };
    let e = load_err(base(json!(["Z"]), json!(["X"])));
    assert_eq!(e.codes(), [codes::SIDES_NOT_PARTITION]);
    assert!(e.diagnostics[0].message.contains("Y on neither side"));
    let e = load_err(base(json!(["Z", "X"]), json!(["X", "Y"])));
    assert!(e.diagnostics[0].message.contains("X on both sides"));
    let m = load(base(json!(["Z"]), json!(["X", "Y"])));
    assert_eq!(m.sides_override().unwrap().right, s(&m, &["X", "Y"]));
}

#[test]
fn observation_regimes() {
    let base_v = |ver: &str, obs: Value| json!({"schema_version": ver, "variables": vars(&["X", "S"]), "edges": edges(&[("X", "S")]), "observation": obs});
    let base = |obs: Value| base_v("1.1.0", obs);
    assert_eq!(
        load(base(json!({"regime": "joint"}))).observation(),
        &Observation::joint(2)
    );
    assert!(load(base(json!({"regime": "joint"})))
        .observation()
        .is_joint());
    let m = load(base_v(
        "1.0.0",
        json!({"regime": "selection", "condition": {"S": 1}, "description": "ods"}),
    ));
    assert_eq!(m.observation().regime, Regime::Selection);
    assert_eq!(
        m.observation().selection_condition().unwrap().get(&1),
        Some(&1)
    );
    assert_eq!(m.observation().tables[0].variables.len(), 2);
    assert_eq!(
        load_err(base(json!({"regime": "selection", "condition": {"S": 2}}))).codes(),
        [codes::BAD_SELECTION_CONDITION]
    );
    assert_eq!(
        load_err(base(json!({"regime": "selection", "condition": {"Q": 0}}))).codes(),
        [codes::BAD_SELECTION_CONDITION]
    );
    assert_eq!(
        load_err(base(json!({"regime": "selection"}))).codes(),
        [codes::BAD_OBSERVATION]
    );
    assert_eq!(
        load_err(base(json!({"regime": "joint", "condition": {"S": 1}}))).codes(),
        [codes::BAD_OBSERVATION]
    );
    // marginal tables: condition variables join the table; duplicates are removed
    let m = load(base(json!({"regime": "marginal", "tables": [
        {"variables": ["X"], "condition": {"S": 0}},
        {"variables": ["S"]},
        {"variables": ["S"]}
    ]})));
    let o = m.observation();
    assert_eq!(o.regime, Regime::Marginal);
    assert_eq!(o.tables.len(), 2);
    assert!(o
        .tables
        .iter()
        .any(|t| t.variables.len() == 2 && t.condition.get(&1) == Some(&0)));
    assert_eq!(
        load_err(base(json!({"regime": "marginal", "tables": []}))).codes(),
        [codes::BAD_OBSERVATION]
    );
    assert_eq!(
        load_err(base(
            json!({"regime": "marginal", "tables": [{"variables": ["X", "X"]}]})
        ))
        .codes(),
        [codes::BAD_OBSERVATION]
    );
    assert_eq!(
        load_err(base(json!({"regime": "marginal", "tables": [{"variables": ["X"], "missing_cells": [{"S": 0}]}]}))).codes(),
        [codes::BAD_OBSERVATION_REFERENCE]
    );
    // missing cells
    let m = load(base(
        json!({"regime": "missing_cells", "cells": [{"X": 1, "S": 0}, {"X": 1, "S": 0}]}),
    ));
    assert_eq!(m.observation().tables[0].missing.len(), 1);
    assert_eq!(m.observation_cell_count(), Some(3));
    assert_eq!(
        load_err(base(
            json!({"regime": "missing_cells", "cells": [{"X": 2}]})
        ))
        .codes(),
        [codes::BAD_OBSERVATION_REFERENCE]
    );
    // experimental arms, alone or with any observational regime
    let m = load(base(
        json!({"regime": "experimental", "arms": [{"do": {"X": 1}, "observe": ["S"]}]}),
    ));
    assert!(m.observation().tables.is_empty());
    assert_eq!(m.observation().arms.len(), 1);
    assert_eq!(m.observation_cell_count(), Some(2));
    let m = load(base(
        json!({"regime": "joint", "arms": [{"do": {"X": 0}, "observe": ["S"]}, {"do": {"X": 1}, "observe": ["S"]}]}),
    ));
    assert!(!m.observation().is_joint());
    assert_eq!(m.observation_cell_count(), Some(8));
    assert_eq!(
        load_err(base(json!({"regime": "experimental"}))).codes(),
        [codes::BAD_OBSERVATION]
    );
    assert_eq!(
        load_err(base(
            json!({"regime": "joint", "arms": [{"do": {"X": 1}, "observe": ["X"]}]})
        ))
        .codes(),
        [codes::BAD_OBSERVATION]
    );
    assert_eq!(
        load_err(base(
            json!({"regime": "joint", "arms": [{"do": {"X": 1}, "observe": ["S"], "extra": 1}]})
        ))
        .codes(),
        [codes::BAD_OBSERVATION]
    );
    // the 1.1 regimes and `arms` need format 1.1
    assert_eq!(
        load_err(base_v(
            "1.0.0",
            json!({"regime": "marginal", "tables": [{"variables": ["X"]}]})
        ))
        .codes(),
        [codes::OBSERVATION_NEEDS_1_1]
    );
    assert_eq!(
        load_err(base_v(
            "1.0.0",
            json!({"regime": "joint", "arms": [{"do": {"X": 1}, "observe": ["S"]}]})
        ))
        .codes(),
        [codes::OBSERVATION_NEEDS_1_1]
    );
    assert_eq!(
        load_err(base(json!({"regime": "fusion"}))).codes(),
        [codes::UNSUPPORTED_REGIME]
    );
    assert_eq!(
        load_err(base_v("1.3.0", json!({"regime": "joint"}))).codes(),
        [codes::SCHEMA_VERSION]
    );
    assert_eq!(
        load_err(base(json!({"regime": "marginal"}))).codes(),
        [codes::BAD_OBSERVATION]
    );
}

#[test]
fn parameters() {
    let base = |ps: Value| json!({"schema_version": "1.0.0", "variables": vars(&["X"]), "edges": [], "parameters": ps});
    let m = load(base(
        json!([{"name": "delta", "lower": "0", "upper": "1/10", "default": "1/20"}]),
    ));
    assert_eq!(m.parameters()[0].default, (1, 20));
    assert_eq!(
        load_err(base(json!([{"name": "d", "lower": "0", "upper": "2/4"}]))).codes(),
        [codes::BAD_RATIONAL]
    );
    assert_eq!(
        load_err(base(json!([{"name": "d", "lower": "1", "upper": "0"}]))).codes(),
        [codes::PARAMETER_ORDER]
    );
    assert_eq!(
        load_err(base(
            json!([{"name": "d", "lower": "0", "upper": "1/2", "default": "1"}])
        ))
        .codes(),
        [codes::PARAMETER_ORDER]
    );
    assert_eq!(
        load_err(base(json!([{"name": "X", "lower": "0", "upper": "1"}]))).codes(),
        [codes::BAD_PARAMETER_NAME]
    );
    assert_eq!(
        load_err(base(json!([{"name": "d", "lower": "0", "upper": "1"}, {"name": "d", "lower": "0", "upper": "1"}]))).codes(),
        [codes::BAD_PARAMETER_NAME]
    );
}

#[test]
fn all_problems_are_collected() {
    let e = load_err(json!({"schema_version": "1.0.0",
        "variables": [{"name": "X", "levels": 1}, {"name": "Y", "levels": 2}],
        "edges": edges(&[("X", "Y"), ("Y", "X"), ("X", "Q")])}));
    let c = e.codes();
    assert!(
        c.contains(&codes::TOO_FEW_LEVELS)
            && c.contains(&codes::CYCLE)
            && c.contains(&codes::UNKNOWN_EDGE_ENDPOINT)
    );
    assert!(e.to_string().contains("3 problem(s)"));
}

// ---------------------------------------------------------------- graph queries

#[test]
fn graph_queries() {
    let m = model(
        &["A", "B", "C", "D", "E"],
        &[("A", "B"), ("B", "C"), ("D", "C")],
        &[&["A", "E"], &["E", "D"]],
    );
    assert_eq!(m.descendants(&s(&m, &["B"])), s(&m, &["B", "C"]));
    assert_eq!(m.ancestors(&s(&m, &["C"])), s(&m, &["A", "B", "C", "D"]));
    assert_eq!(
        m.districts(),
        vec![s(&m, &["A", "D", "E"]), s(&m, &["B"]), s(&m, &["C"])]
    );
    assert_eq!(m.district_of(3), s(&m, &["A", "D", "E"]));
    let order = m.topological_order();
    let pos = |n: &str| order.iter().position(|&v| v == m.id(n).unwrap()).unwrap();
    assert!(pos("A") < pos("B") && pos("B") < pos("C") && pos("D") < pos("C"));
}

// ---------------------------------------------------------------- side assignment

#[test]
fn auto_sides_iv() {
    let m = iv();
    let sa = m.auto_sides(&s(&m, &["Y"]));
    assert_eq!(sa.right, s(&m, &["X", "Y"]));
    assert_eq!(sa.left, s(&m, &["Z"]));
    assert_eq!(sa.origin, SideOrigin::Automatic);
    assert!(m.check_sides(&sa).iter().all(|d| !d.is_error()));
    let x = m.id("X").unwrap();
    assert_eq!(
        sa.reasons[&x],
        RightReason::SharesLatent {
            with: m.id("Y").unwrap(),
            latent_set: 0
        }
    );
    let ex = sa.explain(&m, x);
    assert!(
        ex.contains("X shares latent set") && ex.contains("Y is a query outcome"),
        "{ex}"
    );
    assert!(sa.explain(&m, 0).contains("conditioning side"));
}

#[test]
fn auto_sides_descendants_and_chained_districts() {
    // outcome Y; its child W joins (Condition 1); W shares a latent with V (Condition 2);
    // V's child T joins; A (ancestor, unconfounded with the right side) stays left.
    let m = model(
        &["A", "Y", "W", "V", "T"],
        &[("A", "Y"), ("Y", "W"), ("V", "T"), ("A", "V")],
        &[&["W", "V"]],
    );
    let sa = m.auto_sides(&s(&m, &["Y"]));
    assert_eq!(sa.right, s(&m, &["Y", "W", "V", "T"]));
    assert_eq!(sa.left, s(&m, &["A"]));
    let t = m.id("T").unwrap();
    assert_eq!(
        sa.reasons[&t],
        RightReason::ChildOf {
            parent: m.id("V").unwrap()
        }
    );
    let ex = sa.explain(&m, t);
    assert!(
        ex.contains("T is a child of V") && ex.contains("W is a child of Y"),
        "{ex}"
    );
}

#[test]
fn override_is_used_and_larger_override_is_noted() {
    let m = load(
        json!({"schema_version": "1.0.0", "variables": vars(&["Z", "X", "Y"]),
                        "edges": edges(&[("Z", "X"), ("X", "Y")]), "latent_sets": sets(&[&["X", "Y"]]),
                        "sides": {"left": [], "right": ["Z", "X", "Y"]}}),
    );
    let sa = m.sides(&s(&m, &["Y"]));
    assert_eq!(sa.origin, SideOrigin::Override);
    assert_eq!(sa.right, m.all_vars());
    let d = m.check_sides(&sa);
    assert!(!d.iter().any(Diagnostic::is_error));
    let info = d
        .iter()
        .find(|x| x.code == codes::OVERRIDE_LARGER_THAN_AUTO)
        .unwrap();
    assert_eq!(info.nodes, ["Z"]);
    assert_eq!(info.fixes[0].action, FixAction::UseAutomaticSides);
}

#[test]
fn enlarge_right() {
    let m = iv();
    let sa = m.auto_sides(&s(&m, &["Y"]));
    let same = sa.enlarge_right(&m, &s(&m, &["X"]));
    assert_eq!(same, sa);
    let big = sa.enlarge_right(&m, &s(&m, &["Z"]));
    assert_eq!(big.right, m.all_vars());
    assert!(big.left.is_empty());
    assert_eq!(big.origin, SideOrigin::Enlarged);
    assert_eq!(big.reasons[&0], RightReason::Requested);
    let d = m.check_sides(&big);
    assert!(d
        .iter()
        .any(|x| x.code == codes::RIGHT_SIDE_ENLARGED && x.nodes == ["Z"]));
    // enlarging forces the closure: adding M forces its child Y and its district mate
    let m2 = model(
        &["A", "M", "Y", "B"],
        &[("A", "M"), ("M", "Y")],
        &[&["M", "B"]],
    );
    let sa2 = m2.auto_sides(&s(&m2, &["Y"]));
    assert_eq!(sa2.right, s(&m2, &["Y"]));
    let e2 = sa2.enlarge_right(&m2, &s(&m2, &["M"]));
    assert_eq!(e2.right, s(&m2, &["M", "Y", "B"]));
    assert!(m2.check_sides(&e2).iter().all(|d| !d.is_error()));
}

#[test]
fn no_outcomes_warning() {
    let m = iv();
    let sa = m.auto_sides(&VarSet::new());
    assert!(sa.right.is_empty());
    assert!(m
        .check_sides(&sa)
        .iter()
        .any(|d| d.code == codes::NO_OUTCOMES && d.severity == Severity::Warning));
}

// ---------------------------------------------------------------- Conditions 1, 2, 5

#[test]
fn condition_1_explanation_and_fixes() {
    // The proposal's example: edge M -> Z from the outcome side to the conditioning side.
    let m = model(&["M", "Z", "Y"], &[("M", "Z"), ("M", "Y")], &[]);
    let d = m.check_partition(&s(&m, &["Z"]), &s(&m, &["M", "Y"]), &s(&m, &["Y"]));
    assert_eq!(codes_of(&d), [codes::CONDITION_1]);
    let d = &d[0];
    assert!(d.message.starts_with(
        "Edge M → Z goes from the outcome side to the conditioning side (Condition 1"
    ));
    assert_eq!(d.path.as_deref(), Some("/edges/0"));
    assert_eq!(
        d.edges,
        [EdgeRef {
            from: "M".into(),
            to: "Z".into()
        }]
    );
    assert_eq!(d.nodes, ["M", "Z"]);
    assert_eq!(d.theorem, Some(diag::theorems::CONDITION_1));
    let descs: Vec<&str> = d.fixes.iter().map(|f| f.description.as_str()).collect();
    assert_eq!(
        descs,
        [
            "Move Z to the outcome side.",
            "Delete edge M → Z.",
            "Move M to the conditioning side."
        ]
    );
    assert_eq!(d.fix.as_deref(), Some("Move Z to the outcome side."));
    assert_eq!(
        d.fixes[0].action,
        FixAction::MoveToRight {
            variables: vec!["Z".into()]
        }
    );
    assert_eq!(
        d.fixes[2].action,
        FixAction::MoveToLeft {
            variables: vec!["M".into()]
        }
    );
}

#[test]
fn condition_1_fix_lists_the_forced_closure_and_skips_impossible_left_moves() {
    // Y -> Z with Z confounded with W: moving Z right forces W. Y is the outcome, so moving Y
    // left is not offered.
    let m = model(&["Y", "Z", "W"], &[("Y", "Z")], &[&["Z", "W"]]);
    let d = m.check_partition(&s(&m, &["Z", "W"]), &s(&m, &["Y"]), &s(&m, &["Y"]));
    assert_eq!(codes_of(&d), [codes::CONDITION_1]);
    assert_eq!(d[0].fixes.len(), 2);
    assert_eq!(
        d[0].fixes[0].description,
        "Move Z to the outcome side (Conditions 1–2 then also move W)."
    );
    assert_eq!(
        d[0].fixes[0].action,
        FixAction::MoveToRight {
            variables: vec!["W".into(), "Z".into()]
        }
    );
}

#[test]
fn condition_2_explanation_and_fixes() {
    let m = iv();
    // X on the left, Y on the right: latent {X, Y} spans the sides; Z -> X fine; X -> Y fine.
    let d = m.check_partition(&s(&m, &["Z", "X"]), &s(&m, &["Y"]), &s(&m, &["Y"]));
    assert_eq!(codes_of(&d), [codes::CONDITION_2]);
    let d = &d[0];
    assert!(
        d.message.contains(
            "confounds X on the conditioning side with Y on the outcome side (Condition 2"
        ),
        "{}",
        d.message
    );
    assert_eq!(d.latent_sets, [0]);
    assert_eq!(d.path.as_deref(), Some("/latent_sets/0"));
    assert_eq!(d.theorem, Some(diag::theorems::CONDITION_2));
    assert_eq!(
        d.fixes[0].action,
        FixAction::MoveToRight {
            variables: vec!["X".into()]
        }
    );
    assert_eq!(
        d.fixes[1].action,
        FixAction::RemoveFromLatentSet {
            latent_set: 0,
            variables: vec!["X".into()]
        }
    );
    // moving Y left is impossible (outcome): no third fix
    assert_eq!(d.fixes.len(), 2);
}

#[test]
fn condition_5_outcome_on_left_and_combined_violations() {
    let m = iv();
    // right = {Z}: Z -> X is R -> L (Cond 1), outcome Y on the left (Cond 5).
    let d = m.check_partition(&s(&m, &["X", "Y"]), &s(&m, &["Z"]), &s(&m, &["Y"]));
    assert_eq!(codes_of(&d), [codes::OUTCOME_ON_LEFT, codes::CONDITION_1]);
    assert!(d[0]
        .message
        .contains("Query outcome Y is on the conditioning side"));
    assert_eq!(d[0].theorem, Some(diag::theorems::PROPOSITION_3));
    // X on the right, Y left: Cond 1 (X -> Y), Cond 2 (X, Y), Cond 5.
    let d = m.check_partition(&s(&m, &["Z", "Y"]), &s(&m, &["X"]), &s(&m, &["Y"]));
    assert_eq!(
        codes_of(&d),
        [
            codes::OUTCOME_ON_LEFT,
            codes::CONDITION_1,
            codes::CONDITION_2
        ]
    );
    // not a partition
    let d = m.check_partition(&s(&m, &["Z"]), &s(&m, &["Y"]), &s(&m, &["Y"]));
    assert_eq!(codes_of(&d), [codes::SIDES_NOT_PARTITION]);
}

#[test]
fn override_violations_surface_in_check_sides() {
    let m = load(
        json!({"schema_version": "1.0.0", "variables": vars(&["Z", "X", "Y"]),
                        "edges": edges(&[("Z", "X"), ("X", "Y")]), "latent_sets": sets(&[&["X", "Y"]]),
                        "sides": {"left": ["X"], "right": ["Z", "Y"]}}),
    );
    let sa = m.sides(&s(&m, &["Y"]));
    let d = m.check_sides(&sa);
    assert_eq!(codes_of(&d), [codes::CONDITION_1, codes::CONDITION_2]);
    // no confounding notes when the partition is inadmissible
    assert!(!d.iter().any(|x| x.code == codes::R_CONFOUNDING_ADDED));
    // the report sorts errors first and serializes in the API shape
    let rep = m.sides_report(&s(&m, &["Y"]));
    let j = serde_json::to_value(&rep.diagnostics[0]).unwrap();
    assert_eq!(j["code"], "M101");
    assert_eq!(j["severity"], "error");
    assert_eq!(j["span"], Value::Null);
    assert_eq!(j["path"], "/edges/0");
    assert_eq!(j["fix"], "Move X to the outcome side.");
    assert_eq!(j["fixes"][0]["action"], "move_to_right");
    assert_eq!(j["fixes"][0]["variables"], json!(["X"]));
    assert_eq!(j["edges"][0], json!({"from": "Z", "to": "X"}));
    assert_eq!(j["theorem"], diag::theorems::CONDITION_1);
}

// ---------------------------------------------------------------- Conditions 3-4 diff

#[test]
fn diff_none_added_when_each_side_is_covered() {
    let m = model(
        &["Z1", "Z2", "X", "Y"],
        &[("Z1", "X"), ("Z2", "X"), ("Z2", "Z1"), ("X", "Y")],
        &[&["Z1", "Z2"], &["X", "Y"]],
    );
    let sa = m.auto_sides(&s(&m, &["Y"]));
    assert_eq!(sa.right, s(&m, &["X", "Y"]));
    let diff = m.confounding_diff(&sa.left, &sa.right);
    assert!(!diff.left_added && !diff.right_added && diff.added.is_empty());
    assert_eq!(diff.drawn_left, [0]);
    assert_eq!(diff.drawn_right, [1]);
    assert_eq!(diff.sharpness_reasons(), [SharpnessReason::ConditionsHold]);
    let mu = serde_json::to_value(m.model_used(&sa)).unwrap();
    assert_eq!(
        mu,
        json!({"sides": {"left": ["Z1", "Z2"], "right": ["X", "Y"]},
               "latent_sets_used": [["X", "Y"], ["Z1", "Z2"]],
               "latent_sets_added": [],
               "n_observables": 16})
    );
}

#[test]
fn diff_right_pairs_added() {
    // X -> M -> Y, only {X, Y} drawn: R = {X, M, Y}, pairs {M, X} and {M, Y} added.
    let m = model(&["X", "M", "Y"], &[("X", "M"), ("M", "Y")], &[&["X", "Y"]]);
    let sa = m.auto_sides(&s(&m, &["Y"]));
    assert_eq!(sa.right, m.all_vars());
    let diff = m.confounding_diff(&sa.left, &sa.right);
    assert!(diff.right_added && !diff.left_added);
    assert!(!diff.sharp_possible());
    assert_eq!(diff.added.len(), 2);
    assert_eq!(
        diff.sharpness_reasons(),
        [SharpnessReason::RConfoundingAdded]
    );
    let d = m.check_sides(&sa);
    let info = d
        .iter()
        .find(|x| x.code == codes::R_CONFOUNDING_ADDED)
        .unwrap();
    assert_eq!(info.severity, Severity::Info);
    assert_eq!(info.edges.len(), 2);
    assert!(info.message.contains("Corollary 2"));
    assert_eq!(info.theorem, Some(diag::theorems::COROLLARY_2));
    let mu = serde_json::to_value(m.model_used(&sa)).unwrap();
    assert_eq!(
        mu["latent_sets_added"],
        json!([{"side": "right", "members": ["M", "X"]}, {"side": "right", "members": ["M", "Y"]}])
    );
}

#[test]
fn diff_pairwise_arcs_are_higher_order_addition() {
    let m = model(
        &["X", "M", "Y"],
        &[("X", "M"), ("M", "Y"), ("X", "Y")],
        &[&["X", "M"], &["M", "Y"], &["X", "Y"]],
    );
    let sa = m.auto_sides(&s(&m, &["Y"]));
    let diff = m.confounding_diff(&sa.left, &sa.right);
    assert!(diff.right_added);
    assert_eq!(
        diff.added,
        vec![AddedConfounding {
            side: Side::Right,
            members: m.all_vars()
        }]
    );
    // a drawn superset set covers the side
    let m2 = model(
        &["X", "M", "Y"],
        &[("X", "M"), ("M", "Y")],
        &[&["X", "Y"], &["X", "M", "Y"]],
    );
    let sa2 = m2.auto_sides(&s(&m2, &["Y"]));
    assert!(!m2.confounding_diff(&sa2.left, &sa2.right).right_added);
}

#[test]
fn diff_left_added_does_not_affect_sharpness() {
    // unconfounded chain Z -> X -> Y with outcome Y: R = {Y}, L = {Z, X} gets merged.
    let m = model(&["Z", "X", "Y"], &[("Z", "X"), ("X", "Y")], &[]);
    let sa = m.auto_sides(&s(&m, &["Y"]));
    assert_eq!(sa.right, s(&m, &["Y"]));
    let diff = m.confounding_diff(&sa.left, &sa.right);
    assert!(diff.left_added && !diff.right_added && diff.sharp_possible());
    assert_eq!(
        diff.added,
        vec![AddedConfounding {
            side: Side::Left,
            members: s(&m, &["Z", "X"])
        }]
    );
    assert_eq!(
        diff.sharpness_reasons(),
        [SharpnessReason::LConfoundingAdded]
    );
    let d = m.check_sides(&sa);
    let info = d
        .iter()
        .find(|x| x.code == codes::L_CONFOUNDING_ADDED)
        .unwrap();
    assert!(info.message.contains("does not affect"));
    // single-variable right side: nothing used there
    assert_eq!(
        diff.latent_sets_used,
        vec![(Side::Left, s(&m, &["Z", "X"]))]
    );
}

// ---------------------------------------------------------------- size estimate

#[test]
fn size_estimates() {
    let m = iv();
    let sz = m.size_estimate(&s(&m, &["X", "Y"]));
    assert_eq!(sz.n_response_types, Some(16));
    assert_eq!(sz.n_observables, Some(8));
    assert_eq!(
        sz.per_variable
            .iter()
            .map(|v| v.name.as_str())
            .collect::<Vec<_>>(),
        ["X", "Y"]
    );
    assert!((sz.log10_response_types - 16f64.log10()).abs() < 1e-12);
    assert_eq!(sz.complexity, Complexity::Small);
    // ternary instrument: X has 2^3 response functions
    let m3 = load(json!({"schema_version": "1.0.0",
        "variables": [{"name": "Z", "levels": 3}, {"name": "X", "levels": 2}, {"name": "Y", "levels": 2}],
        "edges": edges(&[("Z", "X"), ("X", "Y")]), "latent_sets": sets(&[&["X", "Y"]])}));
    let sz3 = m3.size_estimate(&s(&m3, &["X", "Y"]));
    assert_eq!(sz3.n_response_types, Some(32));
    assert_eq!(sz3.n_observables, Some(12));
    // mediator NDE: M has 4, Y (parents X, M) has 2^4 = 16
    let med = model(
        &["X", "M", "Y"],
        &[("X", "M"), ("M", "Y"), ("X", "Y")],
        &[&["M", "Y"]],
    );
    assert_eq!(
        med.size_estimate(&s(&med, &["M", "Y"])).n_response_types,
        Some(64)
    );
    // selection regime: the conditioned variable is not counted
    let ods = load(
        json!({"schema_version": "1.0.0", "variables": vars(&["X", "Y", "S"]),
        "edges": edges(&[("X", "Y"), ("Y", "S")]), "latent_sets": sets(&[&["X", "Y", "S"]]),
        "observation": {"regime": "selection", "condition": {"S": 1}}}),
    );
    assert_eq!(ods.size_estimate(&ods.all_vars()).n_observables, Some(4));
    // huge: a 4-level variable with five 4-level parents overflows u128 but log10 is finite
    let mut v: Vec<Value> = (0..6)
        .map(|i| json!({"name": format!("V{i}"), "levels": 4}))
        .collect();
    v.push(json!({"name": "W", "levels": 2}));
    let es: Vec<Value> = (0..5)
        .map(|i| json!({"from": format!("V{i}"), "to": "V5"}))
        .collect();
    let big = load(json!({"schema_version": "1.0.0", "variables": v, "edges": es}));
    let szb = big.size_estimate(&s(&big, &["V5"]));
    assert_eq!(szb.n_response_types, None);
    assert!((szb.log10_response_types - 1024.0 * 4f64.log10()).abs() < 1e-6);
    assert_eq!(szb.complexity, Complexity::VeryLarge);
}

// ---------------------------------------------------------------- brute force and alternatives

#[test]
fn brute_force_and_alternatives_iv() {
    let m = iv();
    let o = s(&m, &["Y"]);
    let all = m.admissible_right_sides_brute_force(&o).unwrap();
    assert_eq!(all, vec![s(&m, &["X", "Y"]), m.all_vars()]);
    assert_eq!(minimal_sets(&all), vec![m.auto_sides(&o).right]);
    assert_eq!(m.alternative_right_sides(&o, 10), all);
    assert_eq!(m.alternative_right_sides(&o, 1), vec![s(&m, &["X", "Y"])]);
}

#[test]
fn brute_force_refuses_big_models() {
    let names: Vec<String> = (0..21).map(|i| format!("V{i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let m = model(&refs, &[], &[]);
    assert_eq!(
        m.admissible_right_sides_brute_force(&VarSet::new()),
        Err(TooManyVariables { n: 21, max: 20 })
    );
}

#[test]
fn sides_report_serializes() {
    let m = iv();
    let rep = m.sides_report(&s(&m, &["Y"]));
    let j = serde_json::to_value(&rep).unwrap();
    assert_eq!(j["origin"], "automatic");
    assert_eq!(j["model_used"]["sides"]["right"], json!(["X", "Y"]));
    assert_eq!(j["size"]["n_response_types"], 16);
    assert_eq!(j["sharpness_reasons"], json!(["conditions_hold"]));
    assert_eq!(rep.explanations.len(), 3);
}

// ---------------------------------------------------------------- relaxation report (X3)

fn dropped_kinds(r: &RelaxationReport) -> Vec<(Side, AssumptionKind, Vec<String>)> {
    r.dropped_assumptions
        .iter()
        .map(|d| (d.side, d.kind, d.variables.clone()))
        .collect()
}

#[test]
fn relaxation_none_when_conditions_hold() {
    let m = iv();
    let r = m.relaxation_report(&m.auto_sides(&s(&m, &["Y"])));
    assert!(!r.relaxed() && r.is_sharp());
    assert_eq!(r.summary, "sharp (Prop. 4)");
    assert!(r.added_confounding.is_empty() && r.dropped_assumptions.is_empty());
    assert_eq!(r.reasons[0].code, "r_confounding_as_drawn");
    assert_eq!(
        r.reasons[0].theorem.as_deref(),
        Some("CausalOptim.Bound.proposition4_tight")
    );
    assert!(r.notes.is_empty());
}

#[test]
fn relaxation_pair_chain_drops_independence_and_a_pair() {
    // Bellot's pair chain: X -> W -> Y with latent sets {X, W}, {W, Y}.
    let m = model(
        &["X", "W", "Y"],
        &[("X", "W"), ("W", "Y")],
        &[&["X", "W"], &["W", "Y"]],
    );
    let r = m.relaxation_report(&m.auto_sides(&s(&m, &["Y"])));
    assert!(r.relaxed() && !r.is_sharp());
    assert_eq!(r.summary, "valid; sharpness not guaranteed (Corollary 2)");
    assert_eq!(
        dropped_kinds(&r),
        vec![
            (
                Side::Right,
                AssumptionKind::NoCommonCause,
                vec!["X".to_string(), "Y".to_string()]
            ),
            (
                Side::Right,
                AssumptionKind::IndependentLatents,
                vec!["W".to_string(), "X".to_string(), "Y".to_string()]
            ),
        ]
    );
    assert_eq!(
        r.dropped_assumptions[1].latent_sets,
        vec![
            vec!["W".to_string(), "X".to_string()],
            vec!["W".to_string(), "Y".to_string()]
        ]
    );
    assert_eq!(r.reasons[0].code, "r_confounding_added");
    assert_eq!(
        r.reasons[0].theorem.as_deref(),
        Some("CausalOptim.Bound.proposition4_valid")
    );
    let j = serde_json::to_value(&r).unwrap();
    assert_eq!(j["label"], "valid_not_guaranteed_sharp");
    assert_eq!(j["side_origin"], "automatic");
    assert!(j.get("enlarged_by").is_none() && j.get("automatic_right").is_none());
}

#[test]
fn relaxation_pairwise_arcs_only_independence() {
    // every pair drawn, no single set: only the independence of the three latents is dropped
    let m = model(
        &["X", "M", "Y"],
        &[("X", "M"), ("M", "Y"), ("X", "Y")],
        &[&["X", "M"], &["M", "Y"], &["X", "Y"]],
    );
    let r = m.relaxation_report(&m.auto_sides(&s(&m, &["Y"])));
    assert!(!r.is_sharp());
    assert_eq!(r.added_confounding.len(), 1);
    assert_eq!(r.added_confounding[0].members, vec!["M", "X", "Y"]);
    assert_eq!(
        dropped_kinds(&r),
        vec![(
            Side::Right,
            AssumptionKind::IndependentLatents,
            vec!["M".to_string(), "X".to_string(), "Y".to_string()]
        )]
    );
    assert_eq!(r.dropped_assumptions[0].latent_sets.len(), 3);
}

#[test]
fn relaxation_left_only_is_sharp_with_a_note() {
    // two independent instruments
    let m = model(
        &["Z1", "Z2", "X", "Y"],
        &[("Z1", "X"), ("Z2", "X"), ("X", "Y")],
        &[&["X", "Y"]],
    );
    let r = m.relaxation_report(&m.auto_sides(&s(&m, &["Y"])));
    assert!(r.relaxed() && r.is_sharp());
    assert_eq!(r.summary, "sharp (Prop. 4)");
    assert_eq!(
        dropped_kinds(&r),
        vec![(
            Side::Left,
            AssumptionKind::NoCommonCause,
            vec!["Z1".to_string(), "Z2".to_string()]
        )]
    );
    assert_eq!(r.reasons[0].code, "r_confounding_as_drawn");
    assert_eq!(r.notes.len(), 1);
    assert_eq!(r.notes[0].code, "l_confounding_added");
    assert!(r.notes[0].message.contains("testable constraints"));
    assert_eq!(
        r.notes[0].theorem.as_deref(),
        Some("CausalOptim.Bound.compatible_of_feasible")
    );
}

#[test]
fn relaxation_enlarged_right_side_adds_confounding() {
    // Bellot's mediated chain X <-> W -> Y, enlarged by W (and X through the latent)
    let m = model(&["X", "W", "Y"], &[("X", "W"), ("W", "Y")], &[&["X", "W"]]);
    let auto = m.auto_sides(&s(&m, &["Y"]));
    assert_eq!(auto.right, s(&m, &["Y"]));
    assert!(m.relaxation_report(&auto).is_sharp());
    let big = auto.enlarge_right(&m, &s(&m, &["W"]));
    assert_eq!(big.origin, SideOrigin::Enlarged);
    let r = m.relaxation_report(&big);
    assert!(!r.is_sharp());
    assert_eq!(r.automatic_right, Some(vec!["Y".to_string()]));
    assert_eq!(r.enlarged_by, vec!["W", "X"]);
    assert_eq!(
        r.notes.iter().map(|n| n.code.as_str()).collect::<Vec<_>>(),
        ["right_side_enlarged"]
    );
    assert_eq!(r.added_confounding.len(), 2);
}

#[test]
fn relaxation_is_part_of_the_sides_report() {
    let m = model(&["Z", "X", "Y"], &[("Z", "X"), ("X", "Y")], &[]);
    let rep = m.sides_report(&s(&m, &["Y"]));
    assert!(rep.relaxation.relaxed() && rep.relaxation.is_sharp());
    let j = serde_json::to_value(&rep).unwrap();
    assert_eq!(j["relaxation"]["label"], "sharp");
    assert_eq!(j["relaxation"]["added_confounding"][0]["side"], "left");
}
