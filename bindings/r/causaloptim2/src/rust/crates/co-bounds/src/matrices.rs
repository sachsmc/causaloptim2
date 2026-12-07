//! The intermediates of a solve as JSON or CSV (`causaloptim2 matrices`, D11): response
//! types, `P` (merged and unmerged), `Λ`, α, the constraint rows, both dual
//! H-representations with their vertices and the vertex → term map, and the H-representation
//! of the observable polytope.
//!
//! Per-term indicators are taken from the unmerged problem only: inside a merged column the
//! members share `P`, α and `B`, but not necessarily the indicator of each query term.

use serde_json::{json, Value};

use crate::num::{self, Q};
use crate::solve::{DualSide, Solved};

fn qs(v: &[Q]) -> Vec<String> {
    v.iter().map(num::to_string).collect()
}

fn dual_json(d: &DualSide) -> Value {
    json!({
        "coordinates": d.problem.coordinate_names,
        "meaning": "H-representation {y : rows} in rcdd layout [linearity, b, r...]: b + r.y >= 0 (linearity 1: = 0). y = [y0 (normalisation), y_P (one per observable), y_B (one per constraint row)].",
        "hrep": d.problem.h.to_rcdd_rows(),
        "vertices": d.generators.points.iter().map(|p| qs(p)).collect::<Vec<_>>(),
        "rays": d.generators.rays.iter().map(|p| qs(p)).collect::<Vec<_>>(),
        "lines": d.generators.lines.iter().map(|p| qs(p)).collect::<Vec<_>>(),
        "term_of_vertex": (0..d.generators.points.len()).map(|i| d.result_term_of_vertex(i)).collect::<Vec<_>>(),
        "unpruned_term_of_vertex": d.term_of_vertex,
        "unpruned_bound": d.unpruned_bound,
        "old_to_new": d.old_to_new,
    })
}

/// Everything as one JSON value.
pub fn to_json(s: &Solved) -> Value {
    let c = &s.compiled;
    let prob = c.problem();
    let full = &c.full;
    let rows: Vec<&str> = prob.p.rows.iter().map(|o| o.symbol.as_str()).collect();
    let p_entries = |cols: &[Vec<u32>]| -> Vec<[usize; 2]> {
        let mut e: Vec<[usize; 2]> = cols
            .iter()
            .enumerate()
            .flat_map(|(j, col)| col.iter().map(move |&i| [i as usize, j]))
            .collect();
        e.sort_unstable();
        e
    };
    let names_1x: Vec<String> = (0..c.types.n_types).map(|t| c.name_1x(t)).collect();
    let columns: Vec<Value> = match &c.merge {
        Some(m) => m
            .groups
            .iter()
            .enumerate()
            .map(|(j, g)| {
                json!({
                    "name": prob.column_names[j],
                    "members": g,
                    "members_1x": g.iter().map(|&t| names_1x[t].clone()).collect::<Vec<_>>(),
                })
            })
            .collect(),
        None => (0..full.n_cols())
            .map(|t| json!({"name": full.column_names[t], "members": [t], "members_1x": [names_1x[t]]}))
            .collect(),
    };
    let objective = prob.objective.as_ref().map(|o| {
        let full_terms: Vec<Value> = full
            .objective
            .as_ref()
            .map(|fo| {
                fo.terms
                    .iter()
                    .map(|t| {
                        json!({
                            "coefficient": t.coefficient.to_string(),
                            "probability": t.text,
                            "indicator": t.indicator.iter().map(|&b| u8::from(b)).collect::<Vec<_>>(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        json!({
            "constant": o.constant.to_string(),
            "alpha": o.alpha.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "alpha_full": full.objective.as_ref().map(|fo| fo.alpha.iter().map(ToString::to_string).collect::<Vec<_>>()),
            "terms_full": full_terms,
        })
    });
    let constraint_rows: Vec<Value> = prob
        .constraint_rows
        .iter()
        .map(|r| {
            let mut item = json!({
                "constraint": r.constraint,
                "text": r.text,
                "relation": r.rel,
                "b": r.b.iter().map(ToString::to_string).collect::<Vec<_>>(),
                "d": r.d.constant.to_string(),
            });
            if !r.d.parameters.is_empty() {
                item["d_parameters"] = json!(r
                    .d
                    .parameters
                    .iter()
                    .map(|(name, c)| (name.clone(), c.to_string()))
                    .collect::<std::collections::BTreeMap<_, _>>());
            }
            item
        })
        .collect();
    let observable = s.observable.as_ref().map(|o| {
        json!({
            "meaning": "V->H of the columns of P: rows [linearity, b, r...] with b + r.p >= 0 (linearity 1: = 0), over the observables in P's row order.",
            "hrep": o.hrep.to_rcdd_rows(),
            "facets": o.facets.iter().map(|f| json!({"row": qs(&f.row), "standard": f.standard})).collect::<Vec<_>>(),
            "equations": o.equations.iter().map(|f| qs(&f.row)).collect::<Vec<_>>(),
        })
    });
    json!({
        "model_hash": s.result.provenance.model_hash,
        "query_expanded": c.query_expanded,
        "constraints_expanded": c.constraints_expanded,
        "sides": {"left": c.model_used.sides.left, "right": c.model_used.sides.right},
        "only_r": c.only_r,
        "observables": rows,
        "structural_zeros": c.structural_zeros.iter().map(|o| o.symbol.clone()).collect::<Vec<_>>(),
        "response_types": c.response_type_table(),
        "columns": columns,
        "P": {
            "rows": rows,
            "n_columns": prob.n_cols(),
            "entries": p_entries(&prob.p.columns),
            "note": "0/1 matrix over the merged columns; entries lists the [row, column] positions of the ones",
        },
        "P_full": {
            "rows": rows,
            "columns_1x": names_1x,
            "entries": p_entries(&full.p.columns),
        },
        "Lambda": {
            "left_marginals": prob.p.left_marginals.iter().map(|o| o.symbol.clone()).collect::<Vec<_>>(),
            "row_block": prob.p.row_block,
        },
        "objective": objective,
        "constraint_rows": constraint_rows,
        "hyperarc": s.hyperarc.as_ref().map(|h| {
            let side = |p: &co_lp::LinearProblem, reps: &[usize]| json!({
                "representatives_full": reps,
                "column_names": p.column_names,
                "P_entries": p_entries(&p.p.columns),
                "alpha": p.objective.as_ref().map(|o| o.alpha.iter().map(ToString::to_string).collect::<Vec<_>>()),
                "constraint_rows": p.constraint_rows.iter().map(|r| json!({
                    "constraint": r.constraint, "relation": r.rel,
                    "b": r.b.iter().map(ToString::to_string).collect::<Vec<_>>(),
                    "d": r.d.constant.to_string()
                })).collect::<Vec<_>>()
            });
            json!({"groups_full": h.groups, "fiber_of_full": h.fiber_of,
                "n_hyperarcs": h.n_hyperarcs,
                "lower": side(&h.lower, &h.lower_representatives),
                "upper": side(&h.upper, &h.upper_representatives)})
        }),
        "identities": s.domain.identities().iter().map(|v| qs(v)).collect::<Vec<_>>(),
        "dual": {"lower": dual_json(&s.lower), "upper": dual_json(&s.upper)},
        "observable_constraints": observable,
        "bounds": s.result,
    })
}

fn csv_row<I: IntoIterator<Item = String>>(it: I) -> String {
    let mut s = it
        .into_iter()
        .map(|x| {
            if x.contains([',', '"', '\n', ' ', '|']) {
                format!("\"{}\"", x.replace('"', "\"\""))
            } else {
                x
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    s.push('\n');
    s
}

fn dense_p(rows: usize, cols: &[Vec<u32>]) -> Vec<Vec<String>> {
    let mut m = vec![vec!["0".to_string(); cols.len()]; rows];
    for (j, c) in cols.iter().enumerate() {
        for &i in c {
            m[i as usize][j] = "1".into();
        }
    }
    m
}

/// The intermediates as CSV files `(file name, contents)`.
pub fn to_csv(s: &Solved) -> Vec<(String, String)> {
    let c = &s.compiled;
    let prob = c.problem();
    let full = &c.full;
    let rows: Vec<String> = prob.p.rows.iter().map(|o| o.symbol.clone()).collect();
    let mut files = Vec::new();

    if let Some(h) = &s.hyperarc {
        for (side, p, reps) in [
            ("lower", &h.lower, &h.lower_representatives),
            ("upper", &h.upper, &h.upper_representatives),
        ] {
            let mut out = csv_row(
                std::iter::once("observable".to_string()).chain(p.column_names.iter().cloned()),
            );
            for (r, line) in rows.iter().zip(dense_p(rows.len(), &p.p.columns)) {
                out.push_str(&csv_row(std::iter::once(r.clone()).chain(line)));
            }
            files.push((format!("hyperarc_{side}_P.csv"), out));
            let mut out =
                csv_row(["fiber", "name", "representative_full", "alpha"].map(String::from));
            for (j, &rep) in reps.iter().enumerate() {
                out.push_str(&csv_row([
                    j.to_string(),
                    p.column_names[j].clone(),
                    rep.to_string(),
                    p.objective
                        .as_ref()
                        .map_or(String::new(), |o| o.alpha[j].to_string()),
                ]));
            }
            files.push((format!("hyperarc_{side}_columns.csv"), out));
            let mut out = csv_row(
                ["constraint", "relation", "d"]
                    .map(String::from)
                    .into_iter()
                    .chain(p.column_names.iter().cloned()),
            );
            for r in &p.constraint_rows {
                let rel = match r.rel {
                    co_lp::RowRel::Le => "<=",
                    co_lp::RowRel::Eq => "==",
                };
                out.push_str(&csv_row(
                    [
                        r.constraint.to_string(),
                        rel.to_string(),
                        r.d.constant.to_string(),
                    ]
                    .into_iter()
                    .chain(r.b.iter().map(ToString::to_string)),
                ));
            }
            files.push((format!("hyperarc_{side}_constraint_rows.csv"), out));
        }
    }

    let mut p =
        csv_row(std::iter::once("observable".to_string()).chain(prob.column_names.iter().cloned()));
    for (r, line) in rows.iter().zip(dense_p(rows.len(), &prob.p.columns)) {
        p.push_str(&csv_row(std::iter::once(r.clone()).chain(line)));
    }
    files.push(("P.csv".to_string(), p));

    let names_1x: Vec<String> = (0..c.types.n_types).map(|t| c.name_1x(t)).collect();
    let mut pf = csv_row(std::iter::once("observable".to_string()).chain(names_1x.iter().cloned()));
    for (r, line) in rows.iter().zip(dense_p(rows.len(), &full.p.columns)) {
        pf.push_str(&csv_row(std::iter::once(r.clone()).chain(line)));
    }
    files.push(("P_full.csv".to_string(), pf));

    let mut rt = csv_row(["type", "name_1x", "name", "merged_column"].map(String::from));
    for (t, row) in c.response_type_table().types.iter().enumerate() {
        rt.push_str(&csv_row([
            t.to_string(),
            row.name_1x.clone(),
            row.name.clone(),
            row.merged_column.map_or(String::new(), |m| m.to_string()),
        ]));
    }
    files.push(("response_types.csv".to_string(), rt));

    if let Some(o) = &prob.objective {
        let mut a = csv_row(["column", "name", "alpha"].map(String::from));
        for (j, x) in o.alpha.iter().enumerate() {
            a.push_str(&csv_row([
                j.to_string(),
                prob.column_names[j].clone(),
                x.to_string(),
            ]));
        }
        files.push(("alpha.csv".to_string(), a));
    }
    if !prob.constraint_rows.is_empty() {
        let mut b = csv_row(
            [
                "constraint",
                "relation",
                if s.result.joint_domain.is_some() {
                    "d_constant_see_constraint_rhs_parameters"
                } else {
                    "d"
                },
            ]
            .map(String::from)
            .into_iter()
            .chain(prob.column_names.iter().cloned()),
        );
        for r in &prob.constraint_rows {
            let rel = match r.rel {
                co_lp::RowRel::Le => "<=",
                co_lp::RowRel::Eq => "==",
            };
            b.push_str(&csv_row(
                [
                    r.constraint.to_string(),
                    rel.to_string(),
                    r.d.constant.to_string(),
                ]
                .into_iter()
                .chain(r.b.iter().map(ToString::to_string)),
            ));
        }
        files.push(("constraint_rows.csv".to_string(), b));
        if s.result.joint_domain.is_some() {
            let mut p = csv_row(["row", "parameter", "coefficient"].map(String::from));
            for (i, r) in prob.constraint_rows.iter().enumerate() {
                for (name, coefficient) in &r.d.parameters {
                    p.push_str(&csv_row([
                        i.to_string(),
                        name.clone(),
                        coefficient.to_string(),
                    ]));
                }
            }
            files.push(("constraint_rhs_parameters.csv".into(), p));
        }
    }
    for d in [&s.lower, &s.upper] {
        let side = d.problem.side.as_str();
        let header = || {
            csv_row(
                ["linearity", "b"]
                    .map(String::from)
                    .into_iter()
                    .chain(d.problem.coordinate_names.iter().cloned()),
            )
        };
        let mut h = header();
        for r in d.problem.h.to_rcdd_rows() {
            h.push_str(&csv_row(r));
        }
        files.push((format!("dual_{side}_hrep.csv"), h));
        let mut v = csv_row(
            std::iter::once("term".to_string()).chain(d.problem.coordinate_names.iter().cloned()),
        );
        for (k, y) in d.generators.points.iter().enumerate() {
            v.push_str(&csv_row(
                std::iter::once(
                    d.result_term_of_vertex(k)
                        .map_or(String::new(), |v| v.to_string()),
                )
                .chain(qs(y)),
            ));
        }
        files.push((format!("dual_{side}_vertices.csv"), v));
    }
    if let Some(o) = &s.observable {
        let mut h = csv_row(
            ["linearity", "b"]
                .map(String::from)
                .into_iter()
                .chain(rows.iter().cloned()),
        );
        for r in o.hrep.to_rcdd_rows() {
            h.push_str(&csv_row(r));
        }
        files.push(("observable_hrep.csv".to_string(), h));
    }
    if s.result.joint_domain.is_some() {
        files.push(("joint_bounds.json".into(), s.result.to_json_pretty()));
    }
    files
}
