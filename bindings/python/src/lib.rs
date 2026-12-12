//! Python glue for causaloptim2: one JSON-in/JSON-out entry point (`co_api`) that mirrors the
//! engine API of `spec/api.md` §12 (the R binding's dispatch, adapted for PyO3).
//!
//! Every call returns an envelope
//!
//! ```json
//! {"ok": true,  "result": ..., "diagnostics": [...]}
//! {"ok": false, "diagnostics": [...]}
//! ```
//!
//! where a diagnostic is `{code, severity, message, span, path, fix, nodes}` (the engine's
//! shape). Errors are never returned as Rust `Err`: the Python layer turns `ok: false`
//! into a `causaloptim2.EngineError` carrying the diagnostics.
//!
//! On Windows MSVC, lrslib is not compiled (see `bindings/python/Cargo.toml`);
//! `backend="lrslib"` is rejected with a clear error and `version` does not list it.
//!
//! Operations (`request.op`):
//!
//! | op | request | result |
//! |---|---|---|
//! | `model` | `model` (object or JSON text) | `{document, model_hash, variables, edges, ...}` |
//! | `compile` | `model`, `options` | sides, Conditions, OnlyR, sizes, response types |
//! | `solve` | `model`, `options` | bound-result JSON (+ `certificates` if asked) |
//! | `solve_at` | `model`, `at` | exact lower/upper values at `p` (no enumeration) |
//! | `evaluate` | `bounds`, `data`, `exact` | `{rows: [{lower, upper, ...}]}` |
//! | `evaluate_bounds` | `bounds`, `probabilities`, optional `parameters` | one exact evaluation |
//! | `evaluate_parameter_grid` | `bounds`, `probabilities`, `points` | ordered exact evaluations or errors |
//! | `simulate` | `model`, `bounds`, `draws` (unmerged weights) | exact coverage, numeric summaries |
//! | `check_constraints` | `bounds`, `data`, `tol` | residuals of the observable constraints |
//! | `export` | `bounds`, `format`, `options` | `{text, mime, filename}` |
//! | `lp` | `model` | the primal LP of the bounds (symbolic in `p`) |
//! | `export_lp` | `model`, `format`, `side`, `at` | `{text, mime, filename}` |
//! | `matrices` | `model`, `options` | every intermediate (co-bounds `matrices`) |
//! | `certificates` | `model` or `bounds`, `at`, `side` | certificates JSON |
//! | `verify` | `bounds`, `model` | re-check of the certificates (no LP) |
//! | `parse` | `text`, `start`, `model` | canonical text, AST, diagnostics |
//! | `check` | `model` | graph/model diagnostics only |
//! | `version` | — | engine and schema versions |

use std::collections::BTreeMap;

use co_bounds::eval::{distributions_from_json, evaluate, evaluate_any, evaluate_with_parameters};
use co_bounds::num::{self, Q};
use co_bounds::{
    export, matrices, solve, text, AutoBackend, BackendChoice, BoundResult, CddBackend,
    DualProblem, Side, SolveOptions,
};
use co_cov::{average_bounds, condition_bounds};
use co_lp::{compile, CompileOptions, Diagnostic};
use co_model::Model;
use pyo3::prelude::*;
use serde_json::{json, Value};

mod inspection;
type Reply = Result<(Value, Vec<Value>), Vec<Value>>;

/// Diagnostic code of a certificate failure (`spec/api.md` §0).
const CERT_FAILED: &str = "C401";
// Match the CLI's work limit for the optional side-specific reduction.
const HYPERARC_MAX_WORK: u64 = 10_000_000;

// ---------------------------------------------------------------------------- envelopes

fn diag_values(ds: impl IntoIterator<Item = Diagnostic>) -> Vec<Value> {
    ds.into_iter()
        .map(|d| {
            serde_json::to_value(&d)
                .unwrap_or_else(|_| json!({"code": "X000", "message": d.message}))
        })
        .collect()
}

fn model_diag_values(e: co_model::LoadError) -> Vec<Value> {
    diag_values(e.diagnostics.into_iter().map(Diagnostic::from_model))
}

fn err_value(code: &str, message: impl Into<String>) -> Value {
    json!({
        "code": code,
        "severity": "error",
        "message": message.into(),
        "span": null,
        "path": null,
        "fix": null,
    })
}

fn cert_diag(e: co_cert::CertError) -> Value {
    err_value(CERT_FAILED, e.to_string())
}

fn probability_tolerance(req: &Value) -> Result<Q, Vec<Value>> {
    let raw = match req.get("prob_tol") {
        None | Some(Value::Null) => "0",
        Some(Value::String(s)) => s,
        _ => {
            return Err(vec![err_value(
                "X001",
                "prob_tol must be a nonnegative rational string",
            )])
        }
    };
    let tol = num::parse_lenient(raw).map_err(|e| vec![err_value("X001", e)])?;
    if tol < num::zero() {
        return Err(vec![err_value("X001", "prob_tol must be nonnegative")]);
    }
    Ok(tol)
}

fn snap_warning(max_change: &Q) -> Vec<Value> {
    if max_change == &num::zero() {
        return vec![];
    }
    vec![
        json!({"code":"W402", "severity":"warning", "message":format!(
        "probabilities rescaled to the simplex (max change {})", format_q(max_change)
    ), "span":null, "path":null, "fix":null}),
    ]
}

fn ok(result: Value, diagnostics: Vec<Value>) -> String {
    json!({"ok": true, "result": result, "diagnostics": diagnostics}).to_string()
}

fn fail(diagnostics: Vec<Value>) -> String {
    json!({"ok": false, "diagnostics": diagnostics}).to_string()
}

// ---------------------------------------------------------------------------- helpers

fn parse_model(v: &Value) -> Result<Model, Vec<Value>> {
    let text = match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    Model::from_json_str(&text).map_err(model_diag_values)
}

fn parse_bounds(v: &Value) -> Result<BoundResult, Vec<Value>> {
    let text = match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    BoundResult::from_json_str(&text)
        .map_err(|e| vec![err_value("M001", format!("invalid bound result: {e}"))])
}

fn side_of(name: &str) -> Result<Side, Vec<Value>> {
    match name {
        "lower" => Ok(Side::Lower),
        "upper" => Ok(Side::Upper),
        other => Err(vec![err_value(
            "X001",
            format!("unknown side {other:?} (expected \"lower\" or \"upper\")"),
        )]),
    }
}

/// `p` as a map from observable symbol to exact rational (lenient: decimals are read exactly).
fn p_map(m: &Value) -> Result<BTreeMap<String, Q>, Vec<Value>> {
    let obj = m
        .as_object()
        .ok_or_else(|| vec![err_value("X001", "expected an object {observable: value}")])?;
    let mut out = BTreeMap::new();
    for (k, v) in obj {
        let q = match v {
            Value::String(s) => num::parse_lenient(s),
            Value::Number(n) => num::parse_lenient(&n.to_string()),
            other => Err(format!(
                "value {other} is not a number or a rational string"
            )),
        }
        .map_err(|e| vec![err_value("X001", format!("{k}: {e}"))])?;
        out.insert(k.clone(), q);
    }
    Ok(out)
}

fn p_at(pm: &BTreeMap<String, Q>, symbol: &str, display: &str) -> Result<Q, Vec<Value>> {
    pm.get(symbol)
        .or_else(|| pm.get(display))
        .cloned()
        .ok_or_else(|| {
            vec![err_value(
                "X001",
                format!("the distribution has no entry for observable {symbol}"),
            )]
        })
}

fn compile_opts(options: &Value) -> CompileOptions {
    let mut o = CompileOptions::default();
    if let Some(b) = options.get("merge_columns").and_then(Value::as_bool) {
        o.merge_columns = b;
    }
    if let Some(b) = options.get("relax_sides").and_then(Value::as_bool) {
        o.relax_sides = b;
    }
    o
}

/// `options.redundancy` (`"none"`, `"duplicates"` or `"full"`; the engine default is
/// `"duplicates"`). Unknown spellings fall back to the default rather than failing, because this
/// is a performance knob and not part of the R API's contract.
fn redundancy_of(options: &Value) -> co_bounds::Redundancy {
    match options.get("redundancy").and_then(Value::as_str) {
        Some("none") => co_bounds::Redundancy::None,
        Some("full") => co_bounds::Redundancy::Full,
        _ => co_bounds::Redundancy::Duplicates,
    }
}

fn hyperarc_limit(options: &Value) -> Option<u64> {
    (options["hyperarc"].as_bool() == Some(true)).then_some(HYPERARC_MAX_WORK)
}

fn solve_opts(options: &Value) -> Result<SolveOptions, Vec<Value>> {
    let prune_budget = match options.get("prune_budget") {
        None => SolveOptions::default().prune_budget,
        Some(value) => value.as_u64().ok_or_else(|| {
            vec![err_value(
                "X001",
                "prune_budget must be a non-negative integer",
            )]
        })?,
    };
    Ok(SolveOptions {
        compile: compile_opts(options),
        observable_constraints: options["observable_constraints"].as_bool().unwrap_or(true),
        created: None,
        redundancy: redundancy_of(options),
        hyperarc_max_work: hyperarc_limit(options),
        prune: options["prune"].as_bool().unwrap_or(true),
        prune_budget,
    })
}

fn format_q(q: &Q) -> String {
    num::to_string(q)
}

/// `P` (rows: observables, columns: response types) as a sparse 0/1 matrix.
fn p_json(prob: &co_lp::LinearProblem) -> Value {
    let rows: Vec<String> = prob.p.rows.iter().map(|o| o.symbol.clone()).collect();
    let display: Vec<String> = prob.p.rows.iter().map(|o| o.display.clone()).collect();
    let mut entries: Vec<[usize; 2]> = prob
        .p
        .columns
        .iter()
        .enumerate()
        .flat_map(|(j, col)| col.iter().map(move |&i| [i as usize, j]))
        .collect();
    entries.sort_unstable();
    json!({
        "rows": rows,
        "rows_display": display,
        "columns": prob.column_names,
        "entries": entries,
        "n_rows": prob.p.n_rows(),
        "n_cols": prob.p.n_cols(),
    })
}

fn objective_json(prob: &co_lp::LinearProblem) -> Value {
    match &prob.objective {
        None => Value::Null,
        Some(o) => json!({
            "constant": o.constant.to_string(),
            "alpha": o.alpha.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "terms": o.terms.iter().map(|t| json!({
                "coefficient": t.coefficient.to_string(),
                "probability": t.text,
                "indicator": t.indicator.iter().map(|&b| u8::from(b)).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        }),
    }
}

fn constraint_rows_json(prob: &co_lp::LinearProblem) -> Value {
    json!(prob
        .constraint_rows
        .iter()
        .map(|r| json!({
            "constraint": r.constraint,
            "text": r.text,
            "relation": r.rel,
            "b": r.b.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "d": r.d.constant.to_string(),
            "parameters": r.d.parameters.iter().map(|(n, v)| json!({"name": n, "coefficient": v.to_string()})).collect::<Vec<_>>(),
        }))
        .collect::<Vec<_>>())
}

// ---------------------------------------------------------------------------- ops

fn op_model(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let model = parse_model(&req["model"])?;
    let doc = serde_json::to_value(model.document())
        .map_err(|e| vec![err_value("M001", e.to_string())])?;
    let hash = co_bounds::model_hash(model.document())
        .map_err(|e| vec![err_value("M001", e.to_string())])?;
    let variables: Vec<Value> = model
        .variables()
        .iter()
        .map(|v| {
            json!({
                "name": v.name,
                "levels": v.levels,
                "labels": v.labels,
                "role": v.role,
            })
        })
        .collect();
    let edges: Vec<Value> = model
        .edges()
        .iter()
        .map(|&(a, b)| json!([model.name(a), model.name(b)]))
        .collect();
    let latent: Vec<Value> = model
        .latent_sets()
        .iter()
        .map(|s| {
            let names: Vec<&str> = s.members.iter().map(|&v| model.name(v)).collect();
            json!(names)
        })
        .collect();
    let monotone: Vec<Value> = model
        .monotone_edges()
        .iter()
        .map(|&(a, b)| json!(format!("{} -> {}", model.name(a), model.name(b))))
        .collect();
    let rat = |r: (i128, i128)| format!("{}/{}", r.0, r.1);
    let parameters: Vec<Value> = model
        .parameters()
        .iter()
        .map(|p| {
            json!({"name": p.name, "lower": rat(p.lower), "upper": rat(p.upper),
                   "default": rat(p.default)})
        })
        .collect();
    Ok((
        json!({
            "document": doc,
            "document_json": serde_json::to_string_pretty(&doc).unwrap_or_default(),
            "model_hash": hash,
            "variables": variables,
            "edges": edges,
            "latent_sets": latent,
            "monotone_edges": monotone,
            "parameters": parameters,
            "query": model.query(),
            "constraints": model.constraints(),
        }),
        vec![],
    ))
}

fn op_compile(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let model = parse_model(&req["model"])?;
    let opts = compile_opts(&req["options"]);
    let c = compile(&model, &opts).map_err(|e| diag_values(e.diagnostics))?;
    let hyperarc_counts = hyperarc_limit(&req["options"])
        .map(|limit| {
            c.hyperarc_encoding(limit)
                .map(|h| (h.n_hyperarcs, h.groups.len()))
        })
        .transpose()
        .map_err(|e| vec![err_value(co_bounds::codes::HYPERARC_LIMIT, e.to_string())])?;
    let hash = co_bounds::model_hash(model.document())
        .map_err(|e| vec![err_value("M001", e.to_string())])?;
    let size = model.size_estimate(&c.sides.right);
    let problem = c.problem();
    let mut result = json!({
        "model_hash": hash,
        "sides": {"left": c.sides.left_names(&model), "right": c.sides.right_names(&model)},
        "side_origin": c.sides.origin,
        "model_used": c.model_used,
        "query": model.query(),
        "query_expanded": c.query_expanded,
        "constraints": model.constraints(),
        "constraints_expanded": c.constraints_expanded,
        "only_r": c.only_r,
        "sharpness_reasons": c.sharpness_reasons,
        "size": size,
        "sizes": {
            "n_response_types": c.types.n_types,
            "n_columns_merged": problem.n_cols(),
            "n_columns_full": c.full.n_cols(),
            "n_observables": problem.p.n_rows(),
            "n_structural_zeros": c.structural_zeros.len(),
        },
        "response_types": c.response_type_table(),
        "P": p_json(problem),
        "P_full": p_json(&c.full),
        "objective": objective_json(problem),
        "objective_full": objective_json(&c.full),
        "constraint_rows": constraint_rows_json(problem),
        "Lambda": {
            "left_marginals": problem.p.left_marginals.iter().map(|o| o.symbol.clone()).collect::<Vec<_>>(),
            "left_marginals_display": problem.p.left_marginals.iter().map(|o| o.display.clone()).collect::<Vec<_>>(),
            "row_block": problem.p.row_block.iter().map(|b| match b { Some(b) => json!(b), None => Value::Null }).collect::<Vec<_>>(),
        },
        "observables": problem.p.rows.iter().map(|o| o.symbol.clone()).collect::<Vec<_>>(),
        "observables_display": problem.p.rows.iter().map(|o| o.display.clone()).collect::<Vec<_>>(),
        "column_names": problem.column_names.clone(),
        "structural_zeros": c.structural_zeros.iter().map(|o| o.symbol.clone()).collect::<Vec<_>>(),
        "variables": model.variables().iter().map(|v| json!({"name": v.name, "levels": v.levels, "labels": v.labels})).collect::<Vec<_>>(),
    });
    if let Some((arcs, fibers)) = hyperarc_counts {
        result["sizes"]["n_hyperarcs"] = json!(arcs);
        result["sizes"]["n_hyperarc_fibers"] = json!(fibers);
    }
    Ok((result, diag_values(c.diagnostics)))
}

fn op_solve(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let model = parse_model(&req["model"])?;
    let backend_name = req["options"]["backend"].as_str().unwrap_or("auto");
    // lrslib is not compiled for Windows MSVC (Cargo.toml gates it off); reject
    // it with a clear error instead of a generic backend failure.
    if backend_name == "lrslib" && cfg!(target_env = "msvc") {
        return Err(vec![err_value(
            "B301",
            "backend \"lrslib\" is not available on Windows MSVC (lrslib needs POSIX headers); use \"cddlib\" or \"auto\"",
        )]);
    }
    let backend = AutoBackend::new(match backend_name {
        "auto" => BackendChoice::Auto,
        "cddlib" => BackendChoice::Cdd,
        "lrslib" => BackendChoice::Lrs,
        other => {
            return Err(vec![err_value(
                "B301",
                format!("unsupported backend {other:?}"),
            )])
        }
    });
    let opts = solve_opts(&req["options"])?;
    let mut solved = solve(&model, &opts, &backend).map_err(|e| diag_values(e.diagnostics))?;
    let diagnostics = diag_values(solved.diagnostics.clone());
    if req["options"]["certificates"].as_bool().unwrap_or(false) {
        co_cert::attach_certificates(&mut solved, &CddBackend).map_err(|e| vec![cert_diag(e)])?;
    }
    let result =
        serde_json::to_value(&solved.result).map_err(|e| vec![err_value("X001", e.to_string())])?;
    Ok((result, diagnostics))
}

fn op_solve_at(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let model = parse_model(&req["model"])?;
    let opts = compile_opts(&req["options"]);
    let c = compile(&model, &opts).map_err(|e| diag_values(e.diagnostics))?;
    let lp = co_cert::BoundsLp::from_problem(c.problem()).map_err(|e| vec![cert_diag(e)])?;
    let pm = p_map(&req["at"])?;
    let p: Vec<Q> = c
        .problem()
        .p
        .rows
        .iter()
        .map(|o| p_at(&pm, &o.symbol, &o.display))
        .collect::<Result<_, _>>()?;
    let tol = probability_tolerance(req)?;
    let mut point: BTreeMap<String, Q> = c
        .problem()
        .p
        .rows
        .iter()
        .zip(p)
        .map(|(o, q)| (o.symbol.clone(), q))
        .collect();
    let change = co_bounds::eval::snap_compiled_probabilities(c.problem(), &mut point, &tol)
        .map_err(|e| vec![err_value("X001", e)])?;
    let p: Vec<Q> = c
        .problem()
        .p
        .rows
        .iter()
        .map(|o| point[&o.symbol].clone())
        .collect();
    let mut out = json!({});
    for side in [Side::Lower, Side::Upper] {
        let m = co_cert::mint_at(&lp, side, &p, &CddBackend).map_err(|e| vec![cert_diag(e)])?;
        out[side.as_str()] = json!({
            "value": format_q(&m.value),
            "q": m.q.iter().zip(&lp.column_names).map(|(v, n)| (n.clone(), json!(format_q(v)))).collect::<serde_json::Map<String, Value>>(),
        });
    }
    let mut diagnostics = diag_values(c.diagnostics);
    diagnostics.extend(snap_warning(&change));
    Ok((out, diagnostics))
}

fn op_evaluate(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let exact = req["exact"].as_bool().unwrap_or(false);
    let tol = probability_tolerance(req)?;
    // Covariate-averaged results (schema 1.1) evaluate per stratum.
    if parse_bounds(&req["bounds"]).is_err() {
        let text = match &req["bounds"] {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        if let Ok(any) = BoundResult::from_json_any(&text) {
            let mut dists = distributions_from_json(&any, &req["data"])
                .map_err(|e| vec![err_value("E001", e)])?;
            let mut rows = Vec::with_capacity(dists.len());
            let mut change = num::zero();
            for p in &mut dists {
                change = change.max(
                    co_bounds::eval::snap_probabilities(&any, p, &tol)
                        .map_err(|e| vec![err_value("E001", e)])?,
                );
                let row = evaluate_any(&any, p).map_err(|e| vec![err_value("E002", e)])?;
                let mut v = row.to_json(exact);
                if let Some(o) = v.as_object_mut() {
                    o.insert(
                        "p".into(),
                        json!(p
                            .iter()
                            .map(|(k, q)| {
                                (
                                    k.clone(),
                                    if exact {
                                        json!(format_q(q))
                                    } else {
                                        json!(num::to_f64(q))
                                    },
                                )
                            })
                            .collect::<serde_json::Map<String, Value>>()),
                    );
                }
                rows.push(v);
            }
            return Ok((json!({"rows": rows}), snap_warning(&change)));
        }
    }
    let b = parse_bounds(&req["bounds"])?;
    let mut dists =
        distributions_from_json(&b, &req["data"]).map_err(|e| vec![err_value("E001", e)])?;
    let mut rows = Vec::with_capacity(dists.len());
    let mut change = num::zero();
    for p in &mut dists {
        change = change.max(
            co_bounds::eval::snap_probabilities(&b, p, &tol)
                .map_err(|e| vec![err_value("E001", e)])?,
        );
        let row = evaluate(&b, p).map_err(|e| vec![err_value("E002", e)])?;
        let mut v = row.to_json(exact);
        // The probability vector actually used (after counts/rows were normalised).
        if let Some(o) = v.as_object_mut() {
            o.insert(
                "p".into(),
                json!(p
                    .iter()
                    .map(|(k, q)| {
                        (
                            k.clone(),
                            if exact {
                                json!(format_q(q))
                            } else {
                                json!(num::to_f64(q))
                            },
                        )
                    })
                    .collect::<serde_json::Map<String, Value>>()),
            );
        }
        rows.push(v);
    }
    Ok((json!({"rows": rows}), snap_warning(&change)))
}

fn op_evaluate_bounds(req: &Value) -> Reply {
    let b = parse_bounds(&req["bounds"])?;
    let p = p_map(&req["probabilities"])?;
    let row = if let Some(point) = req.get("parameters") {
        evaluate_with_parameters(&b, &p, &p_map(point)?)
    } else {
        evaluate(&b, &p)
    }
    .map_err(|e| vec![err_value("E002", e)])?;
    Ok((row.to_json(true), vec![]))
}

fn op_evaluate_parameter_grid(req: &Value) -> Reply {
    let b = parse_bounds(&req["bounds"])?;
    let p = p_map(&req["probabilities"])?;
    if p.len() != b.observables.0.len() || b.observables.symbols().any(|k| !p.contains_key(k)) {
        return Err(vec![err_value("E001", "missing or unknown observable")]);
    }
    let points = req["points"]
        .as_array()
        .ok_or_else(|| vec![err_value("E001", "expected an array of parameter points")])?;
    let results = points
        .iter()
        .map(|point| {
            // The R layer validates the shape and can send a per-point error message.
            let result = if let Some(error) = point.as_str() {
                Err(error.to_owned())
            } else {
                p_map(point)
                    .map_err(|e| {
                        e[0]["message"]
                            .as_str()
                            .unwrap_or("invalid parameter point")
                            .to_owned()
                    })
                    .and_then(|theta| evaluate_with_parameters(&b, &p, &theta))
            };
            match result {
                Ok(row) => json!({"result": row.to_json(true), "error": null}),
                Err(error) => json!({"result": null, "error": error}),
            }
        })
        .collect();
    Ok((Value::Array(results), vec![]))
}

/// Evaluate both the true effect and the bounds against the same exact draw.
fn op_simulate(req: &Value) -> Reply {
    let b = parse_bounds(&req["bounds"])?;
    let model = parse_model(&req["model"])?;
    let c = compile(&model, &CompileOptions::default()).map_err(|e| diag_values(e.diagnostics))?;
    let lp = &c.full;
    let objective = lp
        .objective
        .as_ref()
        .ok_or_else(|| vec![err_value("B303", "the model has no query")])?;
    if !lp.constraint_rows.is_empty() {
        return Err(vec![err_value(
            "X105",
            "simulation does not support additional linear probability constraints",
        )]);
    }
    let draws = req["draws"]
        .as_array()
        .ok_or_else(|| vec![err_value("X001", "draws must be an array")])?;
    let mut rows = Vec::with_capacity(draws.len());
    for draw in draws {
        let weights = draw
            .as_array()
            .filter(|w| w.len() == lp.n_cols())
            .ok_or_else(|| {
                vec![err_value(
                    "X001",
                    "draw must have one weight per response type",
                )]
            })?;
        let mut p = vec![num::zero(); lp.p.n_rows()];
        let mut truth = num::zero();
        let mut total = num::zero();
        for ((w, column), alpha) in weights.iter().zip(&lp.p.columns).zip(&objective.alpha) {
            let w = w
                .as_f64()
                .filter(|x| *x >= 0.0)
                .and_then(num::from_f64)
                .ok_or_else(|| vec![err_value("X001", "invalid simulation weight")])?;
            if w == num::zero() {
                continue;
            }
            total += &w;
            // alpha includes the objective constant, using sum(q) = 1.
            truth += &alpha.0 * &w;
            for &i in column {
                p[i as usize] += &w;
            }
        }
        if total == num::zero() {
            return Err(vec![err_value("X001", "draw has zero total weight")]);
        }
        truth /= &total;
        let p =
            lp.p.rows
                .iter()
                .zip(p)
                .map(|(o, w)| (o.symbol.clone(), w / &total))
                .collect();
        let e = evaluate(&b, &p).map_err(|e| vec![err_value("E002", e)])?;
        rows.push(json!({
            "truth": num::to_f64(&truth),
            "lower": num::to_f64(&e.lower),
            "upper": num::to_f64(&e.upper),
            "width": num::to_f64(&(&e.upper - &e.lower)),
            "covered": e.lower <= truth && truth <= e.upper,
        }));
    }
    Ok((json!({"rows": rows}), vec![]))
}

fn op_check_constraints(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let b = parse_bounds(&req["bounds"])?;
    let tol = req["tol"].as_f64().unwrap_or(0.0);
    let dists =
        distributions_from_json(&b, &req["data"]).map_err(|e| vec![err_value("E001", e)])?;
    let mut rows = Vec::with_capacity(dists.len());
    for p in &dists {
        let get = |s: &str| p.get(s).cloned();
        let mut residual = Vec::with_capacity(b.observable_constraints.len());
        let mut holds = Vec::with_capacity(b.observable_constraints.len());
        for c in &b.observable_constraints {
            let t = co_bounds::Term {
                constant: c.constant.clone(),
                coefficients: c.coefficients.clone(),
                parameter_coefficients: BTreeMap::new(),
                label: None,
                active: None,
            };
            let v = t.eval(&get).map_err(|e| vec![err_value("E002", e)])?;
            let ok = match c.relation {
                co_bounds::Relation::Ge => {
                    if tol == 0.0 {
                        !num_traits::Signed::is_negative(&v)
                    } else {
                        num::to_f64(&v) >= -tol
                    }
                }
                co_bounds::Relation::Eq => {
                    if tol == 0.0 {
                        num_traits::Zero::is_zero(&v)
                    } else {
                        num::to_f64(&v).abs() <= tol
                    }
                }
            };
            residual.push(format_q(&v));
            holds.push(ok);
        }
        rows.push(json!({"residual": residual, "holds": holds,
            "violations": holds.iter().enumerate().filter(|(_, &h)| !h).map(|(i, _)| i).collect::<Vec<_>>()}));
    }
    Ok((json!({"rows": rows}), vec![]))
}

fn op_export(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let b = parse_bounds(&req["bounds"])?;
    let format: export::Format = req["format"]
        .as_str()
        .unwrap_or("latex")
        .parse()
        .map_err(|e: export::ExportError| vec![err_value("X001", e.to_string())])?;
    let opts = export::ExportOptions::from_json(&req["options"])
        .map_err(|e| vec![err_value("X001", e.to_string())])?;
    let ex =
        export::export(&b, format, &opts).map_err(|e| vec![err_value("X001", e.to_string())])?;
    Ok((
        json!({"text": ex.text, "mime": ex.mime, "filename": ex.filename}),
        vec![],
    ))
}

fn op_matrices(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let model = parse_model(&req["model"])?;
    let opts = solve_opts(&req["options"])?;
    let solved = solve(&model, &opts, &CddBackend).map_err(|e| diag_values(e.diagnostics))?;
    let diagnostics = diag_values(solved.diagnostics.clone());
    Ok((matrices::to_json(&solved), diagnostics))
}

/// The primal bounds LP (`q >= 0`, `1'q = 1`, `P q = p`, constraint rows), symbolic in `p`.
fn lp_json(lp: &co_lp::LinearProblem, side: Side) -> Result<Value, Vec<Value>> {
    let obj = lp
        .objective
        .as_ref()
        .ok_or_else(|| vec![err_value("B303", "the model has no query")])?;
    let mut a_eq = vec![vec!["1".to_string(); lp.n_cols()]];
    let mut b_eq = vec!["1".to_string()];
    let mut b_eq_kind = vec!["constant"];
    let mut b_eq_parameters = vec![BTreeMap::new()];
    let mut row_names = vec!["normalisation".to_string()];
    for (i, observable) in lp.p.rows.iter().enumerate() {
        let row: Vec<_> =
            lp.p.columns
                .iter()
                .map(|col| {
                    if col.contains(&(i as u32)) {
                        "1".to_string()
                    } else {
                        "0".to_string()
                    }
                })
                .collect();
        a_eq.push(row);
        b_eq.push(observable.symbol.clone());
        b_eq_kind.push("observable");
        b_eq_parameters.push(BTreeMap::new());
        row_names.push(observable.symbol.clone());
    }
    let (mut a_ineq, mut b_ineq, mut b_ineq_parameters, mut ineq_names) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut constraint_names = Vec::new();
    let mut seen = BTreeMap::<usize, usize>::new();
    for r in &lp.constraint_rows {
        let occurrence = seen.entry(r.constraint).or_default();
        *occurrence += 1;
        let mut label = format!("constraint {}", r.constraint);
        if *occurrence > 1 {
            label.push_str(&format!(" #{occurrence}"));
        }
        constraint_names.push(label.clone());
        let coefficients = r.b.iter().map(|x| format_q(&x.0)).collect::<Vec<_>>();
        let rhs = format_q(&r.d.constant.0);
        let parameters: BTreeMap<_, _> =
            r.d.parameters
                .iter()
                .map(|(name, q)| (name.clone(), format_q(&q.0)))
                .collect();
        if r.rel == co_lp::RowRel::Eq {
            a_eq.push(coefficients);
            b_eq.push(rhs);
            b_eq_kind.push(if parameters.is_empty() {
                "constant"
            } else {
                "affine"
            });
            b_eq_parameters.push(parameters);
            row_names.push(label);
        } else {
            a_ineq.push(coefficients);
            b_ineq.push(rhs);
            b_ineq_parameters.push(parameters);
            ineq_names.push(label);
        }
    }
    row_names.extend(ineq_names);
    Ok(json!({
        "sense": if side == Side::Lower { "minimize" } else { "maximize" },
        "side": side.as_str(),
        "variable_names": lp.column_names,
        "row_names": row_names,
        "A_eq": a_eq,
        "b_eq": b_eq,
        "b_eq_kind": b_eq_kind,
        "b_eq_parameters": b_eq_parameters,
        "A_ineq": a_ineq,
        "b_ineq": b_ineq,
        "b_ineq_parameters": b_ineq_parameters,
        "objective": obj.alpha.iter().map(|x| format_q(&x.0)).collect::<Vec<_>>(),
        "constraint_rows": constraint_names,
        "observables": lp.p.rows.iter().map(|o| &o.symbol).collect::<Vec<_>>(),
        "note": "q >= 0; 1'q = 1; P q = p; add the listed parameter coefficients to the constant right-hand sides. Rationals are exact strings.",
    }))
}

fn op_lp(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let model = parse_model(&req["model"])?;
    let c =
        compile(&model, &compile_opts(&req["options"])).map_err(|e| diag_values(e.diagnostics))?;
    let side = match req["side"].as_str() {
        None => Side::Lower,
        Some(s) => side_of(s)?,
    };
    let result = lp_json(c.problem(), side)?;
    Ok((result, diag_values(c.diagnostics)))
}

/// `H-representation` in cddlib's `.ine` format.
fn cdd_ine(h: &co_bounds::HMatrix, name: &str) -> String {
    let mut s = String::new();
    s.push_str(&format!("* {name}\n"));
    s.push_str("H-representation\n");
    if !h.linearity.is_empty() {
        let idx: Vec<String> = h.linearity.iter().map(|i| (i + 1).to_string()).collect();
        s.push_str(&format!(
            "linearity {} {}\n",
            h.linearity.len(),
            idx.join(" ")
        ));
    }
    s.push_str("begin\n");
    s.push_str(&format!("{} {} rational\n", h.rows.len(), h.dim + 1));
    for r in &h.rows {
        let entries: Vec<String> = r.iter().map(format_q).collect();
        s.push_str(&entries.join(" "));
        s.push('\n');
    }
    s.push_str("end\n");
    s
}

/// `H-representation` in lrslib's format.
fn lrs(h: &co_bounds::HMatrix, name: &str) -> String {
    let mut s = String::new();
    s.push_str(&format!("{name}\n"));
    s.push_str("H-representation\n");
    s.push_str("begin\n");
    s.push_str(&format!("{} {} rational\n", h.rows.len(), h.dim + 1));
    if !h.linearity.is_empty() {
        let idx: Vec<String> = h.linearity.iter().map(|i| (i + 1).to_string()).collect();
        s.push_str(&format!(
            "linearity {} {}\n",
            h.linearity.len(),
            idx.join(" ")
        ));
    }
    for r in &h.rows {
        let entries: Vec<String> = r.iter().map(format_q).collect();
        s.push_str(&entries.join(" "));
        s.push('\n');
    }
    s.push_str("end\n");
    s
}

/// Free-format MPS of the primal bounds LP at `p` (numbers as doubles).
fn mps(lp: &co_cert::BoundsLp, side: Side, p: &[Q]) -> String {
    let mut s = String::new();
    let sense = if side == Side::Lower {
        "MINIMIZE"
    } else {
        "MAXIMIZE"
    };
    s.push_str(&format!(
        "* causaloptim2 bounds LP, {} side, objective sense {sense}\n",
        side.as_str()
    ));
    s.push_str("* variables: response types (columns of P); rows: normalisation, observables, constraints\n");
    s.push_str(&format!(
        "NAME          BOUNDS\nOBJSENSE\n {sense}\nROWS\n N  OBJ\n"
    ));
    s.push_str(" E  NORM\n");
    for (i, _) in lp.symbols.iter().enumerate() {
        s.push_str(&format!(" E  OBS{i:07}\n"));
    }
    for (k, r) in lp.rows.iter().enumerate() {
        let c = match r.rel {
            co_lp::RowRel::Eq => "E",
            co_lp::RowRel::Le => "L",
        };
        s.push_str(&format!(" {c}  CON{k:07}\n"));
    }
    s.push_str("COLUMNS\n");
    for (j, name) in lp.column_names.iter().enumerate() {
        if !num_traits::Zero::is_zero(&lp.alpha[j]) {
            s.push_str(&format!("    {name}  OBJ  {}\n", num::to_f64(&lp.alpha[j])));
        }
        s.push_str(&format!("    {name}  NORM  1\n"));
        for &i in &lp.columns[j] {
            s.push_str(&format!("    {name}  OBS{i:07}  1\n"));
        }
        for (k, r) in lp.rows.iter().enumerate() {
            let v = &r.b[j];
            if !num_traits::Zero::is_zero(v) {
                s.push_str(&format!("    {name}  CON{k:07}  {}\n", num::to_f64(v)));
            }
        }
    }
    s.push_str("RHS\n    RHS  NORM  1\n");
    for (i, v) in p.iter().enumerate() {
        s.push_str(&format!("    RHS  OBS{i:07}  {}\n", num::to_f64(v)));
    }
    for (k, r) in lp.rows.iter().enumerate() {
        s.push_str(&format!("    RHS  CON{k:07}  {}\n", num::to_f64(&r.d)));
    }
    s.push_str("BOUNDS\n");
    for name in &lp.column_names {
        s.push_str(&format!(" LO BND  {name}  0\n"));
    }
    s.push_str("ENDATA\n");
    s
}

/// CPLEX LP format of the primal bounds LP at `p` (numbers as doubles).
fn cplex_lp(lp: &co_cert::BoundsLp, side: Side, p: &[Q]) -> String {
    let mut s = String::new();
    let obj = if side == Side::Lower {
        "Minimize"
    } else {
        "Maximize"
    };
    s.push_str(&format!(
        "\\ causaloptim2 bounds LP, {} side\n{obj}\n obj:",
        side.as_str()
    ));
    for (j, name) in lp.column_names.iter().enumerate() {
        if num_traits::Zero::is_zero(&lp.alpha[j]) {
            continue;
        }
        let v = num::to_f64(&lp.alpha[j]);
        s.push_str(&format!(
            " {}{}",
            if v < 0.0 { "- " } else { "+ " },
            fmt_num(v.abs())
        ));
        s.push_str(&format!(" {name}"));
    }
    if lp.alpha.iter().all(num_traits::Zero::is_zero) {
        s.push_str(&format!(" 0 {}", lp.column_names[0]));
    }
    s.push_str("\nSubject To\n");
    s.push_str(" norm: ");
    s.push_str(&lp.column_names.join(" + "));
    s.push_str(" = 1\n");
    for (i, _) in lp.symbols.iter().enumerate() {
        s.push_str(&format!(" OBS{i:07}: "));
        let mut first = true;
        for (j, name) in lp.column_names.iter().enumerate() {
            if lp.columns[j].contains(&(i as u32)) {
                if !first {
                    s.push_str(" + ");
                }
                s.push_str(name);
                first = false;
            }
        }
        if first {
            s.push_str(&format!("0 {}", lp.column_names[0]));
        }
        s.push_str(&format!(" = {}\n", fmt_num(num::to_f64(&p[i]))));
    }
    for (k, r) in lp.rows.iter().enumerate() {
        let rel = match r.rel {
            co_lp::RowRel::Eq => "=",
            co_lp::RowRel::Le => "<=",
        };
        s.push_str(&format!(" CON{k:07}: "));
        let mut first = true;
        for (j, name) in lp.column_names.iter().enumerate() {
            let v = &r.b[j];
            if num_traits::Zero::is_zero(v) {
                continue;
            }
            let x = num::to_f64(v);
            if !first {
                s.push_str(if x < 0.0 { " - " } else { " + " });
            } else if x < 0.0 {
                s.push('-');
            }
            s.push_str(&format!("{} {}", fmt_num(x.abs()), name));
            first = false;
        }
        if first {
            s.push_str(&format!("0 {}", lp.column_names[0]));
        }
        s.push_str(&format!(" {rel} {}\n", fmt_num(num::to_f64(&r.d))));
    }
    s.push_str("Bounds\n");
    for name in &lp.column_names {
        s.push_str(&format!(" {name} >= 0\n"));
    }
    s.push_str("End\n");
    s
}

fn fmt_num(x: f64) -> String {
    if x == x.trunc() && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

fn op_export_lp(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let model = parse_model(&req["model"])?;
    let c =
        compile(&model, &compile_opts(&req["options"])).map_err(|e| diag_values(e.diagnostics))?;
    let problem = c.problem();
    let side = match req["side"].as_str() {
        None => Side::Lower,
        Some(s) => side_of(s)?,
    };
    let format = req["format"].as_str().unwrap_or("cdd_ine");
    let name = format!(
        "causaloptim2 {} {}",
        side.as_str(),
        c.query_expanded.clone().unwrap_or_default()
    );
    let diagnostics = diag_values(c.diagnostics.clone());
    let text_and_mime = |text: String, mime: &str, ext: &str| {
        json!({"text": text, "mime": mime,
               "filename": format!("bounds-{}.{ext}", side.as_str())})
    };
    let out = match format {
        "cdd_ine" | "cdd" | "ine" => {
            let d = DualProblem::new(problem, side);
            text_and_mime(cdd_ine(&d.h, &name), "text/plain", "ine")
        }
        "lrs" => {
            let d = DualProblem::new(problem, side);
            text_and_mime(lrs(&d.h, &name), "text/plain", "lrs")
        }
        "mps" | "lp" | "json" => {
            if format == "json" {
                text_and_mime(
                    serde_json::to_string_pretty(&lp_json(problem, side)?).expect("json"),
                    "application/json",
                    "json",
                )
            } else {
                let lp =
                    co_cert::BoundsLp::from_problem(problem).map_err(|e| vec![cert_diag(e)])?;
                let at = req.get("at").filter(|v| !v.is_null());
                let Some(at) = at else {
                    return Err(vec![err_value(
                        "X002",
                        format!(
                            "format {format:?} is numeric: pass `at` (a distribution over the observables) to fix the right-hand side of P q = p"
                        ),
                    )]);
                };
                let pm = p_map(at)?;
                let p: Vec<Q> = problem
                    .p
                    .rows
                    .iter()
                    .map(|o| p_at(&pm, &o.symbol, &o.display))
                    .collect::<Result<_, _>>()?;
                // Human-readable response-type labels can contain spaces, colons, and
                // duplicate suffixes; neither MPS nor CPLEX LP accepts them reliably.
                let mut numeric_lp = lp.clone();
                numeric_lp.column_names = (0..lp.n_cols()).map(|j| format!("X{j:07}")).collect();
                if format == "mps" {
                    text_and_mime(mps(&numeric_lp, side, &p), "text/plain", "mps")
                } else {
                    text_and_mime(cplex_lp(&numeric_lp, side, &p), "text/plain", "lp")
                }
            }
        }
        other => {
            return Err(vec![err_value(
                "X001",
                format!("unknown LP format {other:?} (expected cdd_ine, lrs, mps, lp or json)"),
            )])
        }
    };
    Ok((out, diagnostics))
}

fn op_certificates(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    // The model is required: certificates are checked against the LP the model compiles to.
    if req.get("model").is_none_or(Value::is_null) {
        return Err(vec![err_value(
            "X003",
            "certificates: pass the model (certificates are checked against the LP it compiles to)",
        )]);
    }
    let model = parse_model(&req["model"])?;
    let opts = solve_opts(&req["options"])?;
    let supplied = req.get("bounds").map(parse_bounds).transpose()?;
    let sides: Vec<Side> = match req.get("side") {
        Some(Value::String(s)) => vec![side_of(s)?],
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| side_of(v.as_str().unwrap_or("")))
            .collect::<Result<_, _>>()?,
        _ => vec![Side::Lower, Side::Upper],
    };
    let at = req.get("at").filter(|v| !v.is_null());
    if let Some(at) = at {
        let (bounds, diagnostics) = match supplied {
            Some(b) => (b, vec![]),
            None => {
                let solved =
                    solve(&model, &opts, &CddBackend).map_err(|e| diag_values(e.diagnostics))?;
                (solved.result, diag_values(solved.diagnostics))
            }
        };
        let lp = co_cert::lp_of_result(&model, &bounds).map_err(|e| vec![cert_diag(e)])?;
        let pm = p_map(at)?;
        let p: Vec<Q> = lp
            .symbols
            .iter()
            .map(|s| {
                let display = bounds.observables.get(s).map(|o| o.display_form());
                p_at(&pm, s, display.as_deref().unwrap_or(s))
            })
            .collect::<Result<_, _>>()?;
        let mut out = Vec::new();
        let w =
            co_cert::certify_at(&lp, &bounds, &p, &CddBackend).map_err(|e| vec![cert_diag(e)])?;
        for t in w.into_iter().filter(|t| sides.contains(&t.side)) {
            out.push(json!({
                    "side": t.side.as_str(),
                    "term": t.term,
                    "at": lp.symbols.iter().zip(&t.at).map(|(s, v)| (s.clone(), json!(format_q(v)))).collect::<serde_json::Map<String, Value>>(),
                    "q": lp.column_names.iter().zip(&t.q).filter(|(_, v)| !num_traits::Zero::is_zero(*v)).map(|(n, v)| (n.clone(), json!(format_q(v)))).collect::<serde_json::Map<String, Value>>(),
                }));
        }
        return Ok((json!({"witnesses": out, "bounds": bounds}), diagnostics));
    }
    let mut solved = solve(&model, &opts, &CddBackend).map_err(|e| diag_values(e.diagnostics))?;
    let diagnostics = diag_values(solved.diagnostics.clone());
    if let Some(b) = supplied {
        solved.result = b;
    }
    let lp = co_cert::lp_of_result(&model, &solved.result).map_err(|e| vec![cert_diag(e)])?;
    let opts = co_cert::CertifyOptions {
        witnesses: req["witnesses"].as_bool().unwrap_or(true),
    };
    let mut certs =
        co_cert::certify(&solved, &opts, &CddBackend).map_err(|e| vec![cert_diag(e)])?;
    if sides.len() == 1 {
        certs.validity.retain(|c| c.side == sides[0]);
        certs.sharpness.retain(|c| c.side == sides[0]);
        certs.unattained.retain(|c| c.0 == sides[0]);
    }
    let mut value = certs.to_json(&lp);
    value["bounds"] = json!(solved.result);
    Ok((value, diagnostics))
}

fn op_verify(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let b = parse_bounds(&req["bounds"])?;
    let model = parse_model(&req["model"])?;
    let lp = co_cert::lp_of_result(&model, &b).map_err(|e| vec![cert_diag(e)])?;
    if let Some(raw) = req.get("selected") {
        // Verify the exact submitted rows (which may be only one side), not witnesses
        // recalculated by the solver. These checks include every primal constraint row.
        let selected = match co_cert::Certificates::from_json(raw, &lp) {
            Ok(c) => c,
            Err(e) => {
                return Ok((
                    json!({"ok": false, "problems": [err_value(CERT_FAILED, e)]}),
                    vec![],
                ))
            }
        };
        let term =
            |side: Side, index: usize| {
                let terms = if side == Side::Lower {
                    &b.lower.terms
                } else {
                    &b.upper.terms
                };
                lp.dense_term(terms.get(index).ok_or_else(|| {
                    format!("{} term {} does not exist", side.as_str(), index + 1)
                })?)
            };
        let mut problems = Vec::new();
        for cert in selected.validity {
            if let Err(e) = term(cert.side, cert.term)
                .and_then(|t| co_cert::verify_validity(&lp, cert.side, &t, &cert.y))
            {
                problems.push(err_value(
                    CERT_FAILED,
                    format!("{} term {}: {e}", cert.side.as_str(), cert.term + 1),
                ));
            }
        }
        for w in selected.sharpness {
            let check = term(w.side, w.term).and_then(|t| {
                co_cert::verify_witness(&lp, &t, &w.at, &w.q)?;
                if req["point"].as_bool() == Some(true) {
                    let p = lp
                        .symbols
                        .iter()
                        .cloned()
                        .zip(w.at.iter().cloned())
                        .collect();
                    let ev = evaluate(&b, &p)?;
                    let active = if w.side == Side::Lower {
                        ev.lower_active
                    } else {
                        ev.upper_active
                    };
                    if !active.contains(&w.term) {
                        return Err("term is not active at this distribution".into());
                    }
                }
                Ok(())
            });
            if let Err(e) = check {
                problems.push(err_value(
                    CERT_FAILED,
                    format!("{} term {}: {e}", w.side.as_str(), w.term + 1),
                ));
            }
        }
        return Ok((
            json!({"ok": problems.is_empty(), "problems": problems}),
            vec![],
        ));
    }
    match co_cert::verify_bound_result(&b, &lp) {
        Ok(r) => Ok((
            json!({"ok": true, "terms": r.terms, "validity": r.validity,
                   "sharpness": r.sharpness, "unattained": r.unattained}),
            vec![],
        )),
        Err(problems) => {
            let ds: Vec<Value> = problems
                .into_iter()
                .map(|p| err_value(CERT_FAILED, p))
                .collect();
            Ok((json!({"ok": false, "problems": ds}), ds))
        }
    }
}

fn op_parse(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let text = req["text"]
        .as_str()
        .ok_or_else(|| vec![err_value("X001", "parse: `text` must be a string")])?;
    let start = req["start"].as_str().unwrap_or("query");
    let vocab = match req.get("model").filter(|v| !v.is_null()) {
        Some(m) => {
            let model = parse_model(m)?;
            Some(co_lp::vocabulary(&model))
        }
        None => None,
    };
    let value = match start {
        "query" => {
            let a = co_query::analyze_query(text, vocab.as_ref());
            serde_json::to_value(&a).map_err(|e| vec![err_value("X001", e.to_string())])?
        }
        "constraint" => {
            let a = co_query::analyze_constraint(text, vocab.as_ref());
            serde_json::to_value(&a).map_err(|e| vec![err_value("X001", e.to_string())])?
        }
        other => {
            return Err(vec![err_value(
                "X001",
                format!(
                    "parse: unknown start symbol {other:?} (expected \"query\" or \"constraint\")"
                ),
            )])
        }
    };
    Ok((value, vec![]))
}

fn op_version(_req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let backends: Vec<&str> = if cfg!(target_env = "msvc") {
        vec!["cddlib"]
    } else {
        vec!["cddlib", "lrslib"]
    };
    Ok((
        json!({
            "engine_version": env!("CARGO_PKG_VERSION"),
            "schema_versions": {"cobound": "1.2.0", "bound_result": "1.4.0"},
            "backends": backends,
            "api_version": "1",
            "python_package": env!("CARGO_PKG_VERSION"),
        }),
        vec![],
    ))
}

fn op_condition_bounds(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let b = parse_bounds(&req["bounds"])?;
    let covariate = req["covariate"].as_str().unwrap_or("");
    let level = req["level"].as_u64().unwrap_or(0) as u32;
    let out = condition_bounds(&b, covariate, level)
        .map_err(|e| vec![err_value("V501", e.to_string())])?;
    serde_json::to_value(&out)
        .map_err(|e| vec![err_value("X001", e.to_string())])
        .map(|v| (v, vec![]))
}

fn op_average_bounds(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let b = parse_bounds(&req["bounds"])?;
    let covariate = req["covariate"].as_str().unwrap_or("");
    let levels = req["levels"].as_u64().unwrap_or(0) as u32;
    let out = average_bounds(&b, covariate, levels)
        .map_err(|e| vec![err_value("V501", e.to_string())])?;
    serde_json::to_value(&out)
        .map_err(|e| vec![err_value("X001", e.to_string())])
        .map(|v| (v, vec![]))
}

// ---------------------------------------------------------------------------- entry point

fn dispatch(req: &Value) -> Result<(Value, Vec<Value>), Vec<Value>> {
    let op = req["op"].as_str().unwrap_or("");
    match op {
        "model" => op_model(req),
        "validate_bounds" => {
            let text = match &req["bounds"] {
                Value::String(s) => s.clone(),
                value => value.to_string(),
            };
            let b = co_bounds::AnyBoundResult::from_json_any(&text)
                .map_err(|e| vec![err_value("M001", format!("invalid bound result: {e}"))])?;
            Ok((
                json!({"model_json": b.model.map(|m| m.to_string())}),
                vec![],
            ))
        }
        "compile" => op_compile(req),
        "check" => inspection::check(req),
        "query_paths" => inspection::query_paths(req),
        "solve" => op_solve(req),
        "solve_at" => op_solve_at(req),
        "evaluate" => op_evaluate(req),
        "evaluate_bounds" => op_evaluate_bounds(req),
        "evaluate_parameter_grid" => op_evaluate_parameter_grid(req),
        "simulate" => op_simulate(req),
        "check_constraints" => op_check_constraints(req),
        "export" => op_export(req),
        "lp" => op_lp(req),
        "export_lp" => op_export_lp(req),
        "matrices" => op_matrices(req),
        "certificates" => op_certificates(req),
        "verify" => op_verify(req),
        "parse" => op_parse(req),
        "version" => op_version(req),
        "condition_bounds" => op_condition_bounds(req),
        "average_bounds" => op_average_bounds(req),
        other => Err(vec![err_value("X001", format!("unknown op {other:?}"))]),
    }
}

/// The single Python entry point: a JSON request in, a JSON envelope out.
#[pyfunction]
fn co_api(request: String) -> String {
    // The covariate analysis has its own envelope (spec/api.md §12); pass it through.
    if request.contains("\"covariates\"") {
        let probe: Value = serde_json::from_str(&request).unwrap_or(Value::Null);
        if probe["op"].as_str() == Some("covariates") {
            return co_cov::api::covariates(&request, &CddBackend);
        }
    }
    let req: Value = match serde_json::from_str(&request) {
        Ok(v) => v,
        Err(e) => {
            return fail(vec![err_value(
                "X001",
                format!("invalid request JSON: {e}"),
            )])
        }
    };
    match dispatch(&req) {
        Ok((result, diagnostics)) => ok(result, diagnostics),
        Err(diagnostics) => fail(diagnostics),
    }
}

/// The engine's bound result rendered as text (used by `print`/`format`).
#[pyfunction]
fn co_bounds_text(bounds_json: String) -> String {
    match BoundResult::from_json_str(&bounds_json) {
        Ok(b) => text::render(&b),
        Err(e) => match BoundResult::from_json_any(&bounds_json) {
            Ok(any) => text::render_any(&any),
            Err(_) => format!("invalid bound result: {e}"),
        },
    }
}

#[pymodule]
fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(co_api, m)?)?;
    m.add_function(wrap_pyfunction!(co_bounds_text, m)?)?;
    Ok(())
}
