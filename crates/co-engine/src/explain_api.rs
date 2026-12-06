//! Explanation and exact certificate endpoints. Construction-only steps never enumerate duals.
use std::collections::BTreeSet;

use co_bounds::{num, BoundResult, CddBackend, Side, SolveOptions};
use co_cert::{BoundsLp, Certificates, CertifyOptions};
use co_lp::{Compiled, LinearProblem, RowRel};
use serde_json::{json, Map, Value};

use crate::{error, model, ApiResult};

fn model_spans(mut ds: Vec<co_lp::Diagnostic>, m: &co_model::Model) -> Vec<co_lp::Diagnostic> {
    for d in &mut ds {
        let source = match d.path.as_deref() {
            Some("/query") => m.query(),
            Some(path) => path
                .strip_prefix("/constraints/")
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(|i| m.constraints().get(i).map(String::as_str)),
            None => None,
        };
        if let (Some(span), Some(source)) = (d.span, source) {
            d.span = Some(span.to_utf16(source));
        }
    }
    ds
}

const STEPS: [&str; 6] = [
    "response_types",
    "p_matrix",
    "alpha",
    "lp",
    "dual_vertices",
    "term_map",
];

fn steps(req: &Value) -> Result<BTreeSet<String>, Vec<co_lp::Diagnostic>> {
    let Some(v) = req.get("steps") else {
        return Ok(STEPS.iter().map(|s| s.to_string()).collect());
    };
    let a = v
        .as_array()
        .ok_or_else(|| error("E001", "steps must be an array"))?;
    let mut out = BTreeSet::new();
    for v in a {
        let s = v
            .as_str()
            .ok_or_else(|| error("E001", "each step must be a string"))?;
        if !STEPS.contains(&s) {
            return Err(error("E001", format!("unsupported explanation step {s:?}")));
        }
        out.insert(s.to_string());
    }
    Ok(out)
}

#[derive(Default)]
struct Limits {
    rows: Option<usize>,
    cols: Option<usize>,
}
impl Limits {
    fn from_request(req: &Value) -> Result<Self, Vec<co_lp::Diagnostic>> {
        let Some(v) = req.get("limits") else {
            return Ok(Self::default());
        };
        let obj = v
            .as_object()
            .ok_or_else(|| error("E001", "limits must be an object"))?;
        for k in obj.keys() {
            if k != "max_rows" && k != "max_cols" {
                return Err(error("E001", format!("unsupported limit {k:?}")));
            }
        }
        let parse = |key: &str| -> Result<Option<usize>, Vec<co_lp::Diagnostic>> {
            obj.get(key)
                .map(|v| {
                    v.as_u64()
                        .and_then(|x| usize::try_from(x).ok())
                        .ok_or_else(|| {
                            error("E001", format!("{key} must be a non-negative integer"))
                        })
                })
                .transpose()
        };
        Ok(Self {
            rows: parse("max_rows")?,
            cols: parse("max_cols")?,
        })
    }
    // Reject rather than silently hand out incomplete matrices as if they were full LPs.
    fn check(&self, name: &str, rows: usize, cols: usize) -> Result<(), Vec<co_lp::Diagnostic>> {
        if self.rows.is_some_and(|n| rows > n) || self.cols.is_some_and(|n| cols > n) {
            return Err(error(
                "E001",
                format!(
                    "{name} has {rows} rows and {cols} columns, exceeding limits; increase limits"
                ),
            ));
        }
        Ok(())
    }
}

fn response_types(c: &Compiled) -> Value {
    let table = c.response_type_table();
    let mut columns = vec![
        "name".to_string(),
        "name_1x".to_string(),
        "merged_column".to_string(),
    ];
    columns.extend(table.variables.iter().map(|v| v.variable.clone()));
    let mut rows = Vec::new();
    let mut labels = Vec::new();
    let groups = c
        .merge
        .as_ref()
        .map(|m| m.groups.clone())
        .unwrap_or_else(|| (0..table.types.len()).map(|i| vec![i]).collect());
    let mut members = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let mut row = vec![
            json!(c.problem().column_names[index]),
            json!(group
                .iter()
                .map(|&i| table.types[i].name_1x.as_str())
                .collect::<Vec<_>>()
                .join(" | ")),
            json!(index),
        ];
        let mut names = Vec::new();
        for (v_index, v) in table.variables.iter().enumerate() {
            let descriptions: Vec<_> = group
                .iter()
                .map(|&i| &v.functions[table.types[i].functions[v_index] as usize])
                .collect();
            let mut texts: Vec<&str> = descriptions.iter().map(|d| d.text.as_str()).collect();
            texts.sort_unstable();
            texts.dedup();
            row.push(json!(texts.join(" | ")));
            if let Some(label) = &descriptions[0].label {
                if descriptions.iter().all(|d| d.label.as_ref() == Some(label)) {
                    names.push(format!("{}: {label}", v.variable));
                }
            }
        }
        rows.push(row);
        members.push(
            group
                .iter()
                .map(|&i| table.types[i].name.clone())
                .collect::<Vec<_>>(),
        );
        labels.push(if names.is_empty() {
            None
        } else {
            Some(names.join(", "))
        });
    }
    json!({"columns":columns, "rows":rows, "labels":labels, "members":members,
        "variables":table.variables, "unmerged_types":table.types,
        "row_semantics":"one row per merged LP column; members name the underlying response types"})
}

fn p_matrix(p: &LinearProblem) -> Value {
    let mut entries = Vec::new();
    for (j, col) in p.p.columns.iter().enumerate() {
        for &i in col {
            entries.push(json!([i, j, "1"]));
        }
    }
    json!({"row_names":p.p.rows.iter().map(|o| &o.symbol).collect::<Vec<_>>(),
        "col_names":p.column_names, "entries":entries})
}

fn alpha(c: &Compiled) -> Result<Value, Vec<co_lp::Diagnostic>> {
    let p = c.problem();
    let o = p
        .objective
        .as_ref()
        .ok_or_else(|| error("B303", "the model has no query"))?;
    let full = c
        .full
        .objective
        .as_ref()
        .expect("merged and full objectives agree");
    let terms = full.terms.iter().map(|t| json!({"coefficient":t.coefficient.to_string(),
        "probability":t.text, "indicator":t.indicator.iter().map(|b| if *b {"1"} else {"0"}).collect::<Vec<_>>() })).collect::<Vec<_>>();
    Ok(
        json!({"column_names":p.column_names, "constant":o.constant.to_string(),
        "alpha":o.alpha.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "full_column_names":c.full.column_names, "terms_full":terms,
        "note":"alpha already includes the constant, since sum(q)=1; per-term indicators are over unmerged columns"}),
    )
}

fn lp(c: &Compiled) -> Result<Value, Vec<co_lp::Diagnostic>> {
    let p = c.problem();
    let obj = alpha(c)?;
    let n = p.n_cols();
    let mut a_eq = vec![vec!["1".to_string(); n]];
    let mut b_eq = vec![json!("1")];
    let mut eq_names = vec!["normalization".to_string()];
    for (i, row) in p.p.rows.iter().enumerate() {
        a_eq.push((0..n).map(|j| p.p.get(i, j).to_string()).collect());
        b_eq.push(json!({"observable":row.symbol}));
        eq_names.push(row.symbol.clone());
    }
    let mut a_ineq: Vec<Vec<String>> = Vec::new();
    let mut b_ineq = Vec::new();
    let mut ineq_names = Vec::new();
    for (i, r) in p.constraint_rows.iter().enumerate() {
        let rhs = if r.d.parameters.is_empty() {
            json!(r.d.constant.to_string())
        } else {
            json!({"constant":r.d.constant.to_string(), "parameters":r.d.parameters.iter().map(|(s,q)| (s.clone(), q.to_string())).collect::<std::collections::BTreeMap<_,_>>()})
        };
        let coeffs = r.b.iter().map(ToString::to_string).collect();
        let name = format!("constraint {} row {i}", r.constraint);
        match r.rel {
            RowRel::Eq => {
                a_eq.push(coeffs);
                b_eq.push(rhs);
                eq_names.push(name);
            }
            RowRel::Le => {
                a_ineq.push(coeffs);
                b_ineq.push(rhs);
                ineq_names.push(name);
            }
        }
    }
    Ok(
        json!({"A_eq":a_eq, "b_eq":b_eq, "A_ineq":a_ineq, "b_ineq":b_ineq,
        "objective":obj, "sense":["min", "max"], "variable_names":p.column_names,
        "row_names":{"eq":eq_names,"ineq":ineq_names}, "variable_lower_bounds":vec!["0"; n],
        "note":"q >= 0; the objective alpha includes the constant"}),
    )
}

pub(crate) fn explain_data(req: &Value) -> ApiResult {
    let requested = steps(req)?;
    let limits = Limits::from_request(req)?;
    let m = model(req)?;
    let c = co_lp::compile(&m, &co_lp::CompileOptions::default())
        .map_err(|e| model_spans(e.diagnostics, &m))?;
    let mut result = Map::new();
    if requested.contains("response_types") {
        let v = response_types(&c);
        limits.check(
            "response_types",
            v["rows"].as_array().unwrap().len(),
            v["columns"].as_array().unwrap().len(),
        )?;
        limits.check(
            "response_types.unmerged_types",
            c.full.n_cols(),
            v["columns"].as_array().unwrap().len(),
        )?;
        result.insert("response_types".into(), v);
    }
    if requested.contains("p_matrix") {
        limits.check("p_matrix", c.problem().p.n_rows(), c.problem().n_cols())?;
        result.insert("p_matrix".into(), p_matrix(c.problem()));
    }
    if requested.contains("alpha") {
        limits.check(
            "alpha",
            c.full.objective.as_ref().map_or(1, |o| o.terms.len() + 1),
            c.full.n_cols(),
        )?;
        result.insert("alpha".into(), alpha(&c)?);
    }
    if requested.contains("lp") {
        let p = c.problem();
        limits.check("lp", 1 + p.p.n_rows() + p.constraint_rows.len(), p.n_cols())?;
        limits.check(
            "lp.objective",
            c.full.objective.as_ref().map_or(1, |o| o.terms.len() + 1),
            c.full.n_cols(),
        )?;
        result.insert("lp".into(), lp(&c)?);
    }
    let mut diagnostics = c.diagnostics.clone();
    if requested.contains("dual_vertices") || requested.contains("term_map") {
        let solved = co_bounds::solve(&m, &SolveOptions::default(), &CddBackend)
            .map_err(|e| model_spans(e.diagnostics, &m))?;
        diagnostics = solved.diagnostics.clone();
        let dump = co_bounds::matrices::to_json(&solved);
        if requested.contains("dual_vertices") {
            for d in [&solved.lower, &solved.upper] {
                for (name, rows) in [
                    ("dual_vertices", d.generators.points.len()),
                    ("dual_rays", d.generators.rays.len()),
                    ("dual_lines", d.generators.lines.len()),
                    ("dual_hrep", d.problem.h.rows.len()),
                ] {
                    limits.check(name, rows, d.problem.coordinate_names.len())?;
                }
            }
            result.insert("dual_vertices".into(), dump["dual"].clone());
        }
        if requested.contains("term_map") {
            let mut map = Vec::new();
            for (side, dual) in [("lower", &solved.lower), ("upper", &solved.upper)] {
                for vertex in 0..dual.term_of_vertex.len() {
                    let term = dual.result_term_of_vertex(vertex);
                    map.push(json!({"vertex":vertex, "bound":side, "term":term}));
                }
            }
            limits.check("term_map", map.len(), 3)?;
            result.insert("term_map".into(), json!(map));
        }
    }
    // These theorem names are documented by co-cert for exact dual validity.
    let mut citations = Vec::new();
    for step in ["dual_vertices", "term_map"] {
        if requested.contains(step) {
            citations.push(json!({"step":step, "proposition":"dual validity", "theorem":"CausalOptim.Bound.dual_certificate_le_lowerBound"}));
            citations.push(json!({"step":step, "proposition":"dual validity", "theorem":"CausalOptim.Bound.upperBound_le_dual_certificate"}));
        }
    }
    result.insert("citations".into(), json!(citations));
    Ok((Value::Object(result), model_spans(diagnostics, &m)))
}

fn sides(req: &Value) -> Result<Vec<Side>, Vec<co_lp::Diagnostic>> {
    let Some(v) = req.get("side") else {
        return Ok(vec![Side::Lower, Side::Upper]);
    };
    let vals = match v {
        Value::Array(a) => a.clone(),
        Value::String(_) => vec![v.clone()],
        _ => {
            return Err(error(
                "E001",
                "side must be lower, upper, or an array of these",
            ))
        }
    };
    let mut out = Vec::new();
    for v in vals {
        let side = match v.as_str() {
            Some("lower") => Side::Lower,
            Some("upper") => Side::Upper,
            _ => return Err(error("E001", "side must be lower or upper")),
        };
        if !out.contains(&side) {
            out.push(side);
        }
    }
    if out.is_empty() {
        return Err(error("E001", "side must not be empty"));
    }
    Ok(out)
}

fn probabilities(
    v: &Value,
    lp: &BoundsLp,
    result: &BoundResult,
) -> Result<Vec<num::Q>, Vec<co_lp::Diagnostic>> {
    let o = v
        .as_object()
        .ok_or_else(|| error("E001", "at must be a probability object"))?;
    let mut values = std::collections::BTreeMap::new();
    for (key, value) in o {
        let symbol = lp
            .symbols
            .iter()
            .find(|s| *s == key)
            .or_else(|| {
                lp.symbols.iter().find(|s| {
                    result
                        .observables
                        .get(s)
                        .is_some_and(|obs| obs.display_form() == *key)
                })
            })
            .ok_or_else(|| error("E001", format!("unknown observable {key:?}")))?;
        if values.insert(symbol.as_str(), value).is_some() {
            return Err(error(
                "E001",
                format!("observable {symbol:?} is specified more than once"),
            ));
        }
    }
    lp.symbols
        .iter()
        .map(|s| {
            let value = values
                .get(s.as_str())
                .ok_or_else(|| error("E001", format!("missing observable {s:?}")))?;
            let text = match value {
                Value::String(x) => x.clone(),
                Value::Number(n) => n.to_string(),
                _ => {
                    return Err(error(
                        "E001",
                        format!("{s} must be a rational string or number"),
                    ))
                }
            };
            let q = num::parse_lenient(&text).map_err(|e| error("E001", format!("{s}: {e}")))?;
            if q < num::zero() || q > num::one() {
                return Err(error("E001", format!("{s} is outside [0,1]")));
            }
            Ok(q)
        })
        .collect()
}

// Bound results do not contain the response-type matrix or objective. Stored certificates
// can be returned, but cannot be verified, reconstructed, or retargeted at new data here.
fn stored_certificates(b: &BoundResult, selected: &[Side]) -> ApiResult {
    let mut value = b.certificates.clone().ok_or_else(|| {
        error(
            "C401",
            "bounds contain no certificates; supply the model to construct them",
        )
    })?;
    let obj = value
        .as_object_mut()
        .ok_or_else(|| error("C401", "bounds certificates must be an object"))?;
    let mut coverage = BTreeSet::new();
    for field in ["validity", "sharpness", "unattained"] {
        let Some(v) = obj.get_mut(field) else {
            continue;
        };
        let entries = v
            .as_array_mut()
            .ok_or_else(|| error("C401", format!("certificates.{field} must be an array")))?;
        for entry in entries.iter() {
            let side = match entry.get("bound").and_then(Value::as_str) {
                Some("lower") => Side::Lower,
                Some("upper") => Side::Upper,
                _ => return Err(error("C401", format!("invalid {field} bound"))),
            };
            let term = entry
                .get("term")
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| error("C401", format!("invalid {field} term")))?;
            let bound = if side == Side::Lower {
                &b.lower
            } else {
                &b.upper
            };
            if term >= bound.terms.len() {
                return Err(error("C401", format!("{field} term is out of range")));
            }
            let fields: &[&str] = match field {
                "validity" => &["dual"],
                "sharpness" => &["at", "primal"],
                _ => &[],
            };
            for name in fields {
                let values = entry
                    .get(*name)
                    .and_then(Value::as_object)
                    .ok_or_else(|| error("C401", format!("{field}.{name} must be an object")))?;
                for x in values.values() {
                    let text = x.as_str().ok_or_else(|| {
                        error(
                            "C401",
                            format!("{field}.{name} values must be rational strings"),
                        )
                    })?;
                    num::parse_canonical(text).map_err(|e| error("C401", e))?;
                }
                if *name == "at"
                    && (values.len() != b.observables.0.len()
                        || b.observables.0.iter().any(|(s, _)| !values.contains_key(s)))
                {
                    return Err(error("C401", "sharpness.at must contain every observable"));
                }
            }
            if field == "validity" {
                coverage.insert((side.as_str().to_string(), term));
            }
        }
        entries.retain(|e| selected.iter().any(|s| e["bound"] == s.as_str()));
    }
    for side in selected {
        let bound = if *side == Side::Lower {
            &b.lower
        } else {
            &b.upper
        };
        for term in 0..bound.terms.len() {
            if !coverage.contains(&(side.as_str().to_string(), term)) {
                return Err(error(
                    "C401",
                    format!(
                        "stored certificates lack validity for {} term {term}; supply the model",
                        side.as_str()
                    ),
                ));
            }
        }
    }
    Ok((value, vec![co_lp::Diagnostic::new("W401", co_lp::diag::Severity::Warning,
        "Stored certificates were returned without verification; supply the model to reconstruct and verify the LP.")]))
}

pub(crate) fn certificates(req: &Value) -> ApiResult {
    let selected = sides(req)?;
    if req.get("timeout_ms").is_some() {
        return Err(error(
            "E001",
            "certificate timeouts are not supported by this backend",
        ));
    }
    if req.get("model").is_none() {
        let v = req
            .get("bounds")
            .ok_or_else(|| error("C401", "model or bounds is required"))?;
        let b =
            BoundResult::from_json_str(&v.to_string()).map_err(|e| error("C401", e.to_string()))?;
        if req.get("at").is_some() {
            return Err(error(
                "C401",
                "a model is required to construct and verify witnesses at supplied probabilities",
            ));
        }
        return stored_certificates(&b, &selected);
    }
    let m = model(req)?;
    let (result, lp, mut certs, diagnostics) = if let Some(v) = req.get("bounds") {
        let b =
            BoundResult::from_json_str(&v.to_string()).map_err(|e| error("C401", e.to_string()))?;
        let lp = co_cert::lp_of_result(&m, &b).map_err(|e| error("C401", e.to_string()))?;
        let mut certs = Certificates::default();
        for side in &selected {
            let bound = if *side == Side::Lower {
                &b.lower
            } else {
                &b.upper
            };
            for (term, t) in bound.terms.iter().enumerate() {
                let dense = lp.dense_term(t).map_err(|e| error("C401", e))?;
                let y = co_cert::validity_certificate(&lp, *side, &dense, None, &CddBackend)
                    .map_err(|e| error("C401", e.to_string()))?;
                co_cert::verify_validity(&lp, *side, &dense, &y).map_err(|e| error("C401", e))?;
                certs.validity.push(co_cert::TermValidity {
                    side: *side,
                    term,
                    y,
                });
                if req.get("at").is_none() {
                    match co_cert::term_witness(&lp, &dense, None, &CddBackend)
                        .map_err(|e| error("C401", e.to_string()))?
                    {
                        Some(q) => certs.sharpness.push(co_cert::TermWitness {
                            side: *side,
                            term,
                            at: lp.p_of(&q),
                            q,
                        }),
                        None => certs.unattained.push((*side, term)),
                    }
                }
            }
        }
        (b, lp, certs, vec![])
    } else {
        let solved = co_bounds::solve(&m, &SolveOptions::default(), &CddBackend)
            .map_err(|e| model_spans(e.diagnostics, &m))?;
        let lp = BoundsLp::from_problem(solved.compiled.problem())
            .map_err(|e| error("C401", e.to_string()))?;
        let certs = co_cert::certify(
            &solved,
            &CertifyOptions {
                witnesses: req.get("at").is_none(),
            },
            &CddBackend,
        )
        .map_err(|e| error("C401", e.to_string()))?;
        (solved.result, lp, certs, solved.diagnostics)
    };
    if let Some(at) = req.get("at") {
        let p = probabilities(at, &lp, &result)?;
        for side in &selected {
            let bound = if *side == Side::Lower {
                &result.lower
            } else {
                &result.upper
            };
            let value = bound
                .eval(&|s| lp.symbols.iter().position(|x| x == s).map(|i| p[i].clone()))
                .map_err(|e| error("C401", e))?;
            let term = value.active[0];
            let dense = lp
                .dense_term(&bound.terms[term])
                .map_err(|e| error("C401", e))?;
            let q = co_cert::term_witness(&lp, &dense, Some(&p), &CddBackend)
                .map_err(|e| error("C401", e.to_string()))?
                .ok_or_else(|| {
                    error(
                        "C401",
                        "no compatible response-type witness exists at the supplied probabilities",
                    )
                })?;
            co_cert::verify_witness(&lp, &dense, &p, &q).map_err(|e| error("C401", e))?;
            certs.sharpness.push(co_cert::TermWitness {
                side: *side,
                term,
                at: p.clone(),
                q,
            });
        }
    }
    certs.validity.retain(|c| selected.contains(&c.side));
    certs.sharpness.retain(|c| selected.contains(&c.side));
    certs.unattained.retain(|(s, _)| selected.contains(s));
    Ok((certs.to_json(&lp), model_spans(diagnostics, &m)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model_json() -> Value {
        json!({
            "schema_version":"1.0.0",
            "variables":[{"name":"X","levels":2},{"name":"Y","levels":2}],
            "edges":[{"from":"X","to":"Y"}],
            "latent_sets":[{"members":["X","Y"]}],
            "query":"ATE(X -> Y)"
        })
    }

    #[test]
    fn construction_matches_exact_lp_and_enumeration_map() {
        let m = model_json();
        let req = json!({"model":m,"steps":["response_types","p_matrix","alpha","lp"]});
        let (data, _) = explain_data(&req).unwrap();
        assert!(data.get("dual_vertices").is_none());
        let parsed = model(&req).unwrap();
        let c = co_lp::compile(&parsed, &co_lp::CompileOptions::default()).unwrap();
        let p = c.problem();
        assert_eq!(
            data["response_types"]["rows"].as_array().unwrap().len(),
            p.n_cols()
        );
        assert_eq!(
            data["response_types"]["unmerged_types"]
                .as_array()
                .unwrap()
                .len(),
            c.full.n_cols()
        );
        let matrix = &data["p_matrix"];
        assert_eq!(matrix["row_names"].as_array().unwrap().len(), p.p.n_rows());
        assert_eq!(matrix["col_names"].as_array().unwrap().len(), p.n_cols());
        for entry in matrix["entries"].as_array().unwrap() {
            let i = entry[0].as_u64().unwrap() as usize;
            let j = entry[1].as_u64().unwrap() as usize;
            assert_eq!(entry[2], "1");
            assert_eq!(p.p.get(i, j), 1);
        }
        for (j, a) in p.objective.as_ref().unwrap().alpha.iter().enumerate() {
            assert_eq!(data["alpha"]["alpha"][j], a.to_string());
        }
        for i in 0..p.p.n_rows() {
            for j in 0..p.n_cols() {
                assert_eq!(data["lp"]["A_eq"][i + 1][j], p.p.get(i, j).to_string());
            }
            assert_eq!(data["lp"]["b_eq"][i + 1]["observable"], p.p.rows[i].symbol);
        }
        let solved = co_bounds::solve(&parsed, &SolveOptions::default(), &CddBackend).unwrap();
        let (mapped, _) =
            explain_data(&json!({"model":m,"steps":["dual_vertices","term_map"]})).unwrap();
        let dump = co_bounds::matrices::to_json(&solved);
        assert_eq!(mapped["dual_vertices"], dump["dual"]);
        let map = mapped["term_map"].as_array().unwrap();
        for (side, dual) in [("lower", &solved.lower), ("upper", &solved.upper)] {
            for vertex in 0..dual.term_of_vertex.len() {
                let term = dual.result_term_of_vertex(vertex);
                assert!(map.contains(&json!({"vertex":vertex,"bound":side,"term":term})));
            }
        }
        assert_eq!(
            map.len(),
            solved.lower.term_of_vertex.len() + solved.upper.term_of_vertex.len()
        );
    }

    #[test]
    fn certificates_verify_and_at_witness_is_exact() {
        let m = model_json();
        let parsed = model(&json!({"model":m})).unwrap();
        let solved = co_bounds::solve(&parsed, &SolveOptions::default(), &CddBackend).unwrap();
        let lp = BoundsLp::from_problem(solved.compiled.problem()).unwrap();
        let (certs, _) = certificates(&json!({"model":m})).unwrap();
        let mut bound = solved.result.clone();
        bound.certificates = Some(certs);
        co_cert::verify_bound_result(&bound, &lp).unwrap();
        let mut q = vec![num::zero(); lp.n_cols()];
        q[0] = num::one();
        let point = lp.p_of(&q);
        let at: Map<String, Value> = lp
            .symbols
            .iter()
            .zip(&point)
            .map(|(s, p)| (s.clone(), json!(num::to_string(p))))
            .collect();
        let (at_certs, _) =
            certificates(&json!({"model":m,"bounds":solved.result,"at":at,"side":"lower"}))
                .unwrap();
        let parsed_certs = Certificates::from_json(&at_certs, &lp).unwrap();
        assert_eq!(parsed_certs.sharpness.len(), 1);
        let witness = &parsed_certs.sharpness[0];
        assert_eq!(witness.side, Side::Lower);
        assert_eq!(witness.at, point);
        let display_at: Map<String, Value> = lp
            .symbols
            .iter()
            .zip(&point)
            .map(|(s, p)| {
                (
                    solved.result.observables.get(s).unwrap().display_form(),
                    json!(num::to_string(p)),
                )
            })
            .collect();
        let (display_certs, _) =
            certificates(&json!({"model":m,"at":display_at,"side":"upper"})).unwrap();
        assert_eq!(display_certs["sharpness"][0]["bound"], "upper");
        let term = lp
            .dense_term(&solved.result.lower.terms[witness.term])
            .unwrap();
        co_cert::verify_witness(&lp, &term, &witness.at, &witness.q).unwrap();
    }

    #[test]
    fn symbolic_lp_is_compile_only_and_constraints_are_exact() {
        let mut m = model_json();
        m["parameters"] = json!([{"name":"delta","lower":"0","upper":"1/2"}]);
        m["constraints"] = json!(["p{Y(X = 1) = 1} <= delta", "p{Y(X = 0) = 1} == 1/2"]);
        let request = json!({"model":m,"steps":["lp"]});
        let (data, _) = explain_data(&request).unwrap();
        assert_eq!(data["lp"]["b_ineq"][0]["parameters"]["delta"], "1");
        assert_eq!(
            data["lp"]["b_eq"].as_array().unwrap().last().unwrap(),
            "1/2"
        );
        assert!(explain_data(&json!({"model":m,"steps":["dual_vertices"]})).is_ok());
        let mut without_query = model_json();
        without_query.as_object_mut().unwrap().remove("query");
        without_query["sides"] = json!({"left": [], "right": ["X", "Y"]});
        let no_query =
            explain_data(&json!({"model":without_query,"steps":["p_matrix","response_types"]}));
        assert!(no_query.is_ok(), "{no_query:?}");
        assert!(explain_data(&json!({"model":without_query,"steps":["alpha"]})).is_err());
    }

    #[test]
    fn certificates_with_inequality_and_equality_rows_verify() {
        let mut m = model_json();
        m["constraints"] = json!(["p{Y(X = 1) = 1} == 1/2", "p{Y(X = 0) = 1} <= 1/2"]);
        let parsed = model(&json!({"model":m})).unwrap();
        let mut solved = co_bounds::solve(&parsed, &SolveOptions::default(), &CddBackend).unwrap();
        let lp = BoundsLp::from_problem(solved.compiled.problem()).unwrap();
        assert_eq!(lp.rows.len(), 2);
        let (certs, _) = certificates(&json!({"model":m})).unwrap();
        solved.result.certificates = Some(certs);
        co_cert::verify_bound_result(&solved.result, &lp).unwrap();
    }

    #[test]
    fn public_json_envelopes_return_real_data_and_errors() {
        let m = model_json();
        let response: Value = serde_json::from_str(&crate::api::explain_data(
            &json!({"api_version":"1","model":m,"steps":["p_matrix"]}).to_string(),
        ))
        .unwrap();
        assert_eq!(response["ok"], true);
        assert!(!response["result"]["p_matrix"]["entries"]
            .as_array()
            .unwrap()
            .is_empty());
        let response: Value = serde_json::from_str(&crate::api::certificates(
            &json!({"api_version":"1","model":m,"side":"lower"}).to_string(),
        ))
        .unwrap();
        assert_eq!(response["ok"], true);
        assert!(!response["result"]["validity"]
            .as_array()
            .unwrap()
            .is_empty());
        assert!(response["result"]["validity"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["bound"] == "lower"));
        let response: Value = serde_json::from_str(&crate::api::certificates(
            &json!({"api_version":"1","bounds":{}}).to_string(),
        ))
        .unwrap();
        assert_eq!(response["ok"], false);
        assert_eq!(response["diagnostics"][0]["code"], "C401");
    }

    #[test]
    fn bounds_only_returns_stored_filtered_unverified_certificates() {
        let m = model_json();
        let response = crate::solve_api::solve(
            &json!({"model":m,"options":{"certificates":true,"prune":false}}),
        )
        .unwrap()
        .0;
        let original = response["certificates"].clone();
        let (returned, warnings) = certificates(&json!({"bounds":response})).unwrap();
        assert_eq!(returned, original);
        assert_eq!(warnings[0].code, "W401");
        let envelope: Value = serde_json::from_str(&crate::api::certificates(
            &json!({"api_version":"1","bounds":response,"side":"upper"}).to_string(),
        ))
        .unwrap();
        assert_eq!(envelope["ok"], true);
        assert_eq!(envelope["diagnostics"][0]["code"], "W401");
        assert!(envelope["result"]["validity"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["bound"] == "upper"));
        for side in ["lower", "upper"] {
            let (filtered, _) = certificates(&json!({"bounds":response,"side":side})).unwrap();
            for field in ["validity", "sharpness", "unattained"] {
                if let Some(values) = filtered.get(field).and_then(Value::as_array) {
                    let expected = original[field]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|x| x["bound"] == side)
                        .cloned()
                        .collect::<Vec<_>>();
                    assert_eq!(*values, expected);
                }
            }
        }
        assert!(
            certificates(&json!({"bounds":response,"at":{}})).unwrap_err()[0]
                .message
                .contains("model")
        );
        let mut missing = response.clone();
        missing.as_object_mut().unwrap().remove("certificates");
        assert!(certificates(&json!({"bounds":missing})).is_err());
        let mut incomplete = response.clone();
        incomplete["certificates"]["validity"] = json!([]);
        assert!(certificates(&json!({"bounds":incomplete})).is_err());
        let mut one_side = response.clone();
        one_side["certificates"]["validity"]
            .as_array_mut()
            .unwrap()
            .retain(|v| v["bound"] == "lower");
        assert!(certificates(&json!({"bounds":one_side,"side":"lower"})).is_ok());
        assert!(certificates(&json!({"bounds":one_side,"side":"upper"})).is_err());
        let mut unattained = response.clone();
        unattained["certificates"]["unattained"] =
            json!([{"bound":"lower","term":0},{"bound":"upper","term":0}]);
        let (only_upper, _) = certificates(&json!({"bounds":unattained,"side":"upper"})).unwrap();
        assert_eq!(
            only_upper["unattained"],
            json!([{"bound":"upper","term":0}])
        );
        let mut malformed = response.clone();
        malformed["certificates"]["validity"][0]["term"] = json!(999999);
        assert!(certificates(&json!({"bounds":malformed})).is_err());
        let mut malformed = response.clone();
        malformed["certificates"]["sharpness"][0]["at"] = json!({});
        assert!(certificates(&json!({"bounds":malformed})).is_err());
    }

    #[test]
    fn invalid_requests_and_limits_fail_explicitly() {
        let m = model_json();
        assert!(explain_data(&json!({"model":m,"steps":["unknown"]})).is_err());
        assert!(
            explain_data(&json!({"model":m,"steps":["p_matrix"],"limits":{"max_rows":0}})).is_err()
        );
        assert!(certificates(&json!({"bounds":{}})).is_err());
        assert!(certificates(&json!({"model":m,"at":{}})).is_err());
        assert!(certificates(&json!({"model":m,"side":"invalid"})).is_err());
        assert!(certificates(&json!({"model":m,"timeout_ms":1})).is_err());
        let mut bad = model_json();
        bad["constraints"] = json!(["p{Y = 1} ≥ p{W = 0}"]);
        let ds = explain_data(&json!({"model":bad,"steps":["p_matrix"]})).unwrap_err();
        let diagnostic = ds.iter().find(|d| d.code == "Q101").unwrap();
        assert_eq!(diagnostic.span.unwrap(), co_query::Span::new(13, 14));
    }
}
