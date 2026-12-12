//! Solve, evaluate, and export at the JSON engine boundary.
use std::collections::{BTreeMap, BTreeSet};

use co_bounds::{
    eval, export as render, AnyBoundResult, AutoBackend, BackendChoice, BoundExpr, SolveOptions,
};
#[cfg(test)]
use co_bounds::{BoundResult, CddBackend};
use co_lp::Diagnostic;
use num_traits::{Signed, Zero};
use serde_json::{json, Map, Value};

use crate::{error, model, ApiResult};

const INPUT: &str = "E001";
const UNSUPPORTED: &str = "E002";

fn options(req: &Value) -> Result<&Map<String, Value>, Vec<Diagnostic>> {
    match req.get("options") {
        None | Some(Value::Null) => {
            // An empty object shared by all calls.
            static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
            Ok(EMPTY.get_or_init(Map::new))
        }
        Some(Value::Object(o)) => Ok(o),
        _ => Err(error(INPUT, "options must be an object")),
    }
}

fn check_keys(
    map: &Map<String, Value>,
    allowed: &[&str],
    context: &str,
) -> Result<(), Vec<Diagnostic>> {
    for k in map.keys() {
        if !allowed.contains(&k.as_str()) {
            return Err(error(INPUT, format!("unknown {context} option {k:?}")));
        }
    }
    Ok(())
}

fn request_keys(req: &Value, allowed: &[&str]) -> Result<(), Vec<Diagnostic>> {
    let obj = req
        .as_object()
        .ok_or_else(|| error(INPUT, "request must be an object"))?;
    check_keys(obj, allowed, "request")
}

fn bool_opt(opts: &Map<String, Value>, key: &str, default: bool) -> Result<bool, Vec<Diagnostic>> {
    match opts.get(key) {
        None => Ok(default),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| error(INPUT, format!("{key} must be a boolean"))),
    }
}

/// Bound-result schema version of a result with the full model embedded (schema 1.4).
const EMBEDDED_SCHEMA_VERSION: &str = "1.4.0";

/// Generic witnesses are tagged `origin: "attained"`, witnesses at one data point
/// are tagged `origin: "data"`. Untagged witnesses are conservatively treated as data-specific.
fn is_data_specific_witness(entry: &Value) -> bool {
    if entry.get("origin").and_then(Value::as_str) != Some("attained") {
        return true;
    }
    if entry.get("data_specific").and_then(Value::as_bool) == Some(true) {
        return true;
    }
    matches!(
        entry.get("method").and_then(Value::as_str),
        Some("at_data" | "certify_at" | "data" | "at")
    )
}

/// Tag every untagged sharpness witness as generic (`origin: "attained"`) so stripping
/// can tell it apart from a data-specific witness (schema-compatible: sharpness items
/// allow additional properties).
fn tag_attained_witnesses(v: &mut Value) {
    if let Some(sharpness) = v
        .get_mut("certificates")
        .and_then(|c| c.get_mut("sharpness"))
        .and_then(Value::as_array_mut)
    {
        for entry in sharpness.iter_mut() {
            if entry.get("origin").is_none() {
                if let Some(obj) = entry.as_object_mut() {
                    obj.insert("origin".into(), Value::String("attained".into()));
                }
            }
        }
    }
}

/// Remove data-specific and untagged sharpness witnesses, retaining tagged generic ones.
fn strip_data_witnesses(v: &mut Value) {
    if let Some(sharpness) = v
        .get_mut("certificates")
        .and_then(|c| c.get_mut("sharpness"))
        .and_then(Value::as_array_mut)
    {
        sharpness.retain(|entry| !is_data_specific_witness(entry));
    }
}

/// Validate the complete input, including its embedded-model hash.
fn parse_any_bound_result(value: &Value) -> Result<AnyBoundResult, String> {
    AnyBoundResult::from_json_any(&value.to_string()).map_err(|e| e.to_string())
}

// co-lp and co-bounds diagnostics use byte offsets; the engine uses UTF-16.
fn model_spans(mut diagnostics: Vec<Diagnostic>, model: &co_model::Model) -> Vec<Diagnostic> {
    for d in &mut diagnostics {
        let source = match d.path.as_deref() {
            Some("/query") => model.query(),
            Some(p) => p
                .strip_prefix("/constraints/")
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(|i| model.constraints().get(i).map(String::as_str)),
            _ => None,
        };
        if let (Some(span), Some(source)) = (d.span, source) {
            d.span = Some(span.to_utf16(source));
        }
    }
    diagnostics
}

#[cfg(test)]
fn bounds(req: &Value) -> Result<BoundResult, Vec<Diagnostic>> {
    let value = req
        .get("bounds")
        .ok_or_else(|| error(INPUT, "bounds is required"))?;
    BoundResult::from_json_str(&value.to_string())
        .map_err(|e| error(INPUT, format!("invalid bounds: {e}")))
}

pub(crate) fn solve(req: &Value) -> ApiResult {
    request_keys(
        req,
        &["api_version", "job_id", "model", "options", "timeout_ms"],
    )?;
    let o = options(req)?;
    check_keys(
        o,
        &[
            "backend",
            "prune",
            "prune_budget",
            "hyperarc",
            "certificates",
            "timeout_ms",
            "omit_model",
            "include_model",
        ],
        "solve",
    )?;
    let mut backend = AutoBackend::default();
    if let Some(v) = o.get("backend") {
        match v.as_str() {
            Some("auto") => {}
            Some("cddlib") => backend = AutoBackend::new(BackendChoice::Cdd),
            Some(other) => {
                return Err(error(
                    UNSUPPORTED,
                    format!("backend {other:?} is not available; use auto or cddlib"),
                ))
            }
            None => return Err(error(INPUT, "backend must be a string")),
        }
    }
    let prune = bool_opt(o, "prune", true)?;
    let prune_budget = match o.get("prune_budget") {
        None => SolveOptions::default().prune_budget,
        Some(v) => v
            .as_u64()
            .ok_or_else(|| error(INPUT, "prune_budget must be a non-negative integer"))?,
    };
    let hyperarc = bool_opt(o, "hyperarc", false)?;
    let certificates = bool_opt(o, "certificates", false)?;
    // Embed the full model by default (schema 1.4); `omit_model: true` or
    // `include_model: false` suppresses it. Giving both is an error.
    let include_model = match (
        o.contains_key("omit_model"),
        o.contains_key("include_model"),
    ) {
        (true, true) => {
            return Err(error(
                INPUT,
                "omit_model and include_model must not both be given",
            ))
        }
        (true, false) => !bool_opt(o, "omit_model", false)?,
        (false, true) => bool_opt(o, "include_model", true)?,
        (false, false) => true,
    };
    let raw_model = req.get("model").cloned();
    if req.get("timeout_ms").is_some() && o.contains_key("timeout_ms") {
        return Err(error(INPUT, "timeout_ms must not be supplied twice"));
    }
    if let Some(v) = o.get("timeout_ms").or_else(|| req.get("timeout_ms")) {
        if !v.is_null() {
            if v.as_u64().is_none() {
                return Err(error(
                    INPUT,
                    "timeout_ms must be a non-negative integer or null",
                ));
            }
            return Err(error(
                UNSUPPORTED,
                "solve timeouts are not supported by this solver",
            ));
        }
    }
    let m = model(req)?;
    let opts = SolveOptions {
        prune,
        prune_budget,
        hyperarc_max_work: hyperarc.then_some(10_000_000),
        ..SolveOptions::default()
    };
    let mut s =
        co_bounds::solve(&m, &opts, &backend).map_err(|e| model_spans(e.diagnostics, &m))?;
    if certificates {
        co_cert::attach_certificates(&mut s, &backend)
            .map_err(|e| error("C401", format!("{e}")))?;
    }
    let diagnostics = model_spans(s.diagnostics, &m);
    let mut result = serde_json::to_value(s.result).map_err(|e| error(INPUT, e.to_string()))?;
    if certificates {
        tag_attained_witnesses(&mut result);
    }
    if include_model {
        // Preserve the incoming raw value verbatim (metadata/layout intact).
        if let (Some(raw), Some(obj)) = (&raw_model, result.as_object_mut()) {
            obj.insert("model".into(), raw.clone());
            obj.insert(
                "schema_version".into(),
                Value::String(EMBEDDED_SCHEMA_VERSION.into()),
            );
        }
    }
    Ok((result, diagnostics))
}

pub(crate) fn evaluate(req: &Value) -> ApiResult {
    request_keys(
        req,
        &[
            "api_version",
            "job_id",
            "bounds",
            "probabilities",
            "counts",
            "rows",
            "exact",
            "prob_tol",
        ],
    )?;
    let value = req
        .get("bounds")
        .ok_or_else(|| error(INPUT, "bounds is required"))?;
    let b =
        parse_any_bound_result(value).map_err(|e| error(INPUT, format!("invalid bounds: {e}")))?;
    let kinds: Vec<_> = ["probabilities", "counts", "rows"]
        .into_iter()
        .filter(|k| req.get(k).is_some())
        .collect();
    if kinds.len() != 1 {
        return Err(error(
            INPUT,
            "give exactly one of probabilities, counts or rows",
        ));
    }
    let exact = match req.get("exact") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| error(INPUT, "exact must be a boolean"))?,
    };
    let key = kinds[0];
    let tol = match req.get("prob_tol") {
        None => co_bounds::num::zero(),
        Some(Value::String(s)) => co_bounds::num::parse_lenient(s)
            .map_err(|e| error(INPUT, format!("invalid prob_tol: {e}")))?,
        _ => return Err(error(INPUT, "prob_tol must be a rational string")),
    };
    if tol < co_bounds::num::zero() {
        return Err(error(INPUT, "prob_tol must be nonnegative"));
    }
    if key == "probabilities" {
        let valid_shape = match &req[key] {
            Value::Object(_) => true,
            Value::Array(scenarios) => scenarios.iter().all(Value::is_object),
            _ => false,
        };
        if !valid_shape {
            return Err(error(
                INPUT,
                "probabilities must be an object or an array of objects",
            ));
        }
        // Prevent the CLI parser's recursive wrapper syntax from changing the requested kind.
        let nested = |v: &Value| {
            v.as_object().is_some_and(|m| {
                ["probabilities", "counts", "rows"]
                    .iter()
                    .any(|k| m.contains_key(*k))
            })
        };
        if nested(&req[key]) || req[key].as_array().is_some_and(|a| a.iter().any(nested)) {
            return Err(error(
                INPUT,
                "probabilities must map observable symbols to values",
            ));
        }
    }
    if key != "probabilities" {
        if let Some(table) = req[key].as_object() {
            check_keys(table, &["variables", "rows"], "data table")?;
        }
        // Duplicate variable names silently select the first column in co-bounds.
        if let Some(names) = req[key].get("variables").and_then(Value::as_array) {
            let mut seen = BTreeSet::new();
            for name in names {
                if let Some(name) = name.as_str() {
                    if !seen.insert(name) {
                        return Err(error(INPUT, format!("duplicate data variable {name:?}")));
                    }
                }
            }
        }
    }
    // Pass only the data field, not the envelope or `bounds`, to the CLI's parser.
    let mut input = Map::new();
    input.insert(key.to_string(), req[key].clone());
    let distributions =
        eval::distributions_from_json(&b, &Value::Object(input)).map_err(|e| error(INPUT, e))?;
    let mut rows = Vec::with_capacity(distributions.len());
    let affine = b.clone().into_affine().ok();
    let mut max_change = co_bounds::num::zero();
    for mut p in distributions {
        if key == "probabilities" {
            max_change = max_change
                .max(eval::snap_probabilities(&b, &mut p, &tol).map_err(|e| error(INPUT, e))?);
        }
        let above_one = p.values().any(|v| v > &num_traits::One::one());
        if let Some(affine) = &affine {
            let mut row = eval::evaluate(affine, &p).map_err(|e| error(INPUT, e))?;
            row.valid &= !above_one;
            rows.push(row.to_json(exact));
        } else {
            // evaluate_any skips implications with missing inputs for empty strata. Do not
            // silently skip implications for missing inputs in a populated stratum.
            let mut zero_contexts = Vec::new();
            type Context = BTreeMap<String, u32>;
            type ZeroContext = (Context, Context);
            fn collect_zero(
                expr: &BoundExpr,
                b: &AnyBoundResult,
                p: &BTreeMap<String, co_bounds::num::Q>,
                out: &mut Vec<ZeroContext>,
            ) {
                if let BoundExpr::Average(a) = expr {
                    for s in &a.strata {
                        if p.get(&s.weight).is_some_and(Zero::is_zero) {
                            if let Some(o) = b.observables.get(&s.weight) {
                                let mut context = o.given.clone();
                                context.extend(o.event.clone());
                                out.push((context, o.intervention.clone()));
                            }
                        } else {
                            collect_zero(&s.bound, b, p, out);
                        }
                    }
                }
            }
            collect_zero(&b.lower, &b, &p, &mut zero_contexts);
            collect_zero(&b.upper, &b, &p, &mut zero_contexts);
            // Listed levels are disjoint but need not exhaust the covariate.
            fn disjoint_weights_valid(
                expr: &BoundExpr,
                b: &AnyBoundResult,
                p: &BTreeMap<String, co_bounds::num::Q>,
            ) -> bool {
                match expr {
                    BoundExpr::Affine(_) => true,
                    BoundExpr::Average(a) => {
                        let mut sums = BTreeMap::<Context, co_bounds::num::Q>::new();
                        for s in &a.strata {
                            if let (Some(weight), Some(observable)) =
                                (p.get(&s.weight), b.observables.get(&s.weight))
                            {
                                *sums.entry(observable.intervention.clone()).or_default() += weight;
                            }
                        }
                        sums.values().all(|sum| sum <= &num_traits::One::one())
                            && a.strata.iter().all(|s| {
                                p.get(&s.weight).is_none_or(|w| w.is_zero())
                                    || disjoint_weights_valid(&s.bound, b, p)
                            })
                    }
                }
            }
            for symbol in b
                .observable_constraints
                .iter()
                .flat_map(|c| c.coefficients.keys())
            {
                if !p.contains_key(symbol) {
                    let o = b.observables.get(symbol).expect("validated symbol");
                    if !zero_contexts.iter().any(|(ctx, regime)| {
                        o.intervention == *regime
                            && ctx.iter().all(|(k, v)| o.given.get(k) == Some(v))
                    }) {
                        return Err(error(INPUT, format!("no value for observable {symbol}")));
                    }
                }
            }
            let mut row = eval::evaluate_any(&b, &p).map_err(|e| error(INPUT, e))?;
            row.valid &= !above_one
                && disjoint_weights_valid(&b.lower, &b, &p)
                && disjoint_weights_valid(&b.upper, &b, &p);
            rows.push(row.to_json(exact));
        }
    }
    let diagnostics = if max_change.is_zero() {
        vec![]
    } else {
        vec![Diagnostic::new(
            "W402",
            co_lp::diag::Severity::Warning,
            format!(
                "probabilities rescaled to the simplex (max change {})",
                co_bounds::num::to_string(&max_change)
            ),
        )]
    };
    Ok((json!({"rows": rows}), diagnostics))
}

fn lp_export(req: &Value, format: &str, o: &Map<String, Value>) -> ApiResult {
    if req.get("bounds").is_some() {
        return Err(error(INPUT, "LP export takes model, not bounds"));
    }
    check_keys(
        o,
        match format {
            "json" => &[],
            "mps" | "lp" => &["side", "at"],
            _ => &["side"],
        },
        "LP export",
    )?;
    let side = match o.get("side") {
        None => co_bounds::Side::Lower,
        Some(v) => match v.as_str() {
            Some("lower") => co_bounds::Side::Lower,
            Some("upper") => co_bounds::Side::Upper,
            _ => return Err(error(INPUT, "side must be lower or upper")),
        },
    };
    let m = model(req)?;
    let compiled = co_lp::compile(&m, &co_lp::CompileOptions::default())
        .map_err(|e| model_spans(e.diagnostics, &m))?;
    let problem = compiled.problem();
    if problem.objective.is_none() {
        return Err(error(
            "B303",
            "The model has no query, so there is nothing to bound.",
        ));
    }
    let warnings = model_spans(
        compiled
            .diagnostics
            .iter()
            .filter(|d| !d.is_error())
            .cloned()
            .collect(),
        &m,
    );
    if format == "json" {
        let text =
            serde_json::to_string_pretty(problem).map_err(|e| error(INPUT, e.to_string()))? + "\n";
        return Ok((
            json!({"text":text,"mime":"application/json","filename":"problem.json"}),
            warnings,
        ));
    }
    if problem
        .constraint_rows
        .iter()
        .any(|r| !r.d.parameters.is_empty())
    {
        return Err(error(
            "Q121",
            "LP export of symbolic parameters is not supported",
        ));
    }
    if matches!(format, "mps" | "lp") {
        let at = o
            .get("at")
            .ok_or_else(|| error(INPUT, "numeric LP export requires options.at probabilities"))?;
        let p = numeric_probabilities(at, problem)?;
        let text = numeric_lp(problem, &p, side, format);
        return Ok((
            json!({"text":text, "mime":"text/plain",
            "filename":if format == "mps" {"problem.mps"} else {"problem.lp"}}),
            warnings,
        ));
    }
    let dual = co_bounds::DualProblem::new(problem, side);
    let h = &dual.h;
    let mut text = String::from("H-representation\n");
    if !h.linearity.is_empty() {
        text.push_str(&format!(
            "linearity {} {}\n",
            h.linearity.len(),
            h.linearity
                .iter()
                .map(|i| (i + 1).to_string())
                .collect::<Vec<_>>()
                .join(" ")
        ));
    }
    text.push_str(&format!("begin\n{} {} rational\n", h.rows.len(), h.dim + 1));
    for row in &h.rows {
        text.push_str(
            &row.iter()
                .map(co_bounds::num::to_string)
                .collect::<Vec<_>>()
                .join(" "),
        );
        text.push('\n');
    }
    text.push_str("end\n");
    let filename = if format == "lrs" {
        "problem.lrs"
    } else {
        "problem.ine"
    };
    Ok((
        json!({"text":text,"mime":"text/plain","filename":filename}),
        warnings,
    ))
}

// Resolve both public observable spellings; do not silently accept duplicates or missing data.
fn numeric_probabilities(
    v: &Value,
    p: &co_lp::LinearProblem,
) -> Result<Vec<co_bounds::num::Q>, Vec<Diagnostic>> {
    let map = v
        .as_object()
        .ok_or_else(|| error(INPUT, "options.at must be a probability object"))?;
    let mut out = vec![None; p.p.n_rows()];
    for (key, value) in map {
        let i =
            p.p.rows
                .iter()
                .position(|row| row.symbol == *key || row.display == *key)
                .ok_or_else(|| error(INPUT, format!("unknown observable {key:?}")))?;
        if out[i].is_some() {
            return Err(error(
                INPUT,
                format!(
                    "observable {:?} is specified more than once",
                    p.p.rows[i].symbol
                ),
            ));
        }
        let text = match value {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => {
                return Err(error(
                    INPUT,
                    format!("{key} must be a rational string or number"),
                ))
            }
        };
        let q = co_bounds::num::parse_lenient(&text)
            .map_err(|e| error(INPUT, format!("{key}: {e}")))?;
        if q < co_bounds::num::zero() || q > co_bounds::num::one() {
            return Err(error(INPUT, format!("{key} is outside [0,1]")));
        }
        out[i] = Some(q);
    }
    out.into_iter()
        .enumerate()
        .map(|(i, v)| {
            v.ok_or_else(|| {
                error(
                    INPUT,
                    format!("missing observable {:?}", p.p.rows[i].symbol),
                )
            })
        })
        .collect()
}

struct NumericRow {
    name: String,
    eq: bool,
    // q columns followed by a free objective variable z.
    coefficients: Vec<co_bounds::num::Q>,
    rhs: co_bounds::num::Q,
}

// MPS and CPLEX LP do not portably support rational literals. Scale each complete row
// (including its RHS) by a positive rational to exact integers. A free z constrained to
// alpha'q preserves the objective value itself even when alpha has nonterminating fractions.
fn numeric_lp(
    p: &co_lp::LinearProblem,
    at: &[co_bounds::num::Q],
    side: co_bounds::Side,
    format: &str,
) -> String {
    use co_bounds::num::{int, one, primitive, zero};
    let n = p.n_cols();
    let mut rows = Vec::new();
    let mut add = |name: String, eq: bool, mut coefficients: Vec<_>, rhs| {
        coefficients.push(rhs);
        primitive(&mut coefficients);
        let rhs = coefficients.pop().unwrap();
        rows.push(NumericRow {
            name,
            eq,
            coefficients,
            rhs,
        });
    };
    let mut norm = vec![one(); n];
    norm.push(zero());
    add("norm".into(), true, norm, one());
    for (i, rhs) in at.iter().enumerate() {
        let mut coeffs = (0..n)
            .map(|j| int(i64::from(p.p.get(i, j))))
            .collect::<Vec<_>>();
        coeffs.push(zero());
        add(format!("p{i}"), true, coeffs, rhs.clone());
    }
    for (i, row) in p.constraint_rows.iter().enumerate() {
        let mut coeffs = row.b.iter().map(|x| x.0.clone()).collect::<Vec<_>>();
        coeffs.push(zero());
        add(
            format!("c{i}"),
            row.rel == co_lp::RowRel::Eq,
            coeffs,
            row.d.constant.0.clone(),
        );
    }
    let mut objective = p
        .objective
        .as_ref()
        .unwrap()
        .alpha
        .iter()
        .map(|x| -x.0.clone())
        .collect::<Vec<_>>();
    objective.push(one());
    add("objdef".into(), true, objective, zero());
    let names = (0..n)
        .map(|i| format!("q{i}"))
        .chain(std::iter::once("z".to_string()))
        .collect::<Vec<_>>();
    let sense = if side == co_bounds::Side::Lower {
        "MIN"
    } else {
        "MAX"
    };
    if format == "mps" {
        let mut s = format!("NAME          PROBLEM\nOBJSENSE\n {sense}\nROWS\n N  OBJ\n");
        for r in &rows {
            s.push_str(&format!(" {}  {}\n", if r.eq { "E" } else { "L" }, r.name));
        }
        s.push_str("COLUMNS\n");
        for (j, name) in names.iter().enumerate() {
            if j == n {
                s.push_str(&format!("    {name}  OBJ  1\n"));
            }
            for r in &rows {
                if !r.coefficients[j].is_zero() {
                    s.push_str(&format!(
                        "    {name}  {}  {}\n",
                        r.name,
                        r.coefficients[j].numer()
                    ));
                }
            }
        }
        s.push_str("RHS\n");
        for r in &rows {
            if !r.rhs.is_zero() {
                s.push_str(&format!("    RHS1  {}  {}\n", r.name, r.rhs.numer()));
            }
        }
        s.push_str("BOUNDS\n FR BND1 z\nENDATA\n");
        s
    } else {
        let mut s = format!(
            "{}\n obj: z\nSubject To\n",
            if side == co_bounds::Side::Lower {
                "Minimize"
            } else {
                "Maximize"
            }
        );
        for r in &rows {
            s.push_str(&format!(" {}:", r.name));
            let mut any = false;
            let mut count = 0;
            for (j, a) in r.coefficients.iter().enumerate() {
                if !a.is_zero() {
                    if count > 0 && count % 6 == 0 {
                        s.push_str("\n  ");
                    }
                    s.push_str(&format!(
                        " {} {} {}",
                        if a.is_negative() { "-" } else { "+" },
                        a.numer().abs(),
                        names[j]
                    ));
                    any = true;
                    count += 1;
                }
            }
            if !any {
                s.push_str(" 0 q0");
            }
            s.push_str(&format!(
                " {} {}\n",
                if r.eq { "=" } else { "<=" },
                r.rhs.numer()
            ));
        }
        s.push_str("Bounds\n");
        for name in &names[..n] {
            s.push_str(&format!(" {name} >= 0\n"));
        }
        s.push_str(" z free\nEnd\n");
        s
    }
}

pub(crate) fn export(req: &Value) -> ApiResult {
    request_keys(
        req,
        &[
            "api_version",
            "job_id",
            "bounds",
            "model",
            "format",
            "options",
        ],
    )?;
    let format = req
        .get("format")
        .and_then(Value::as_str)
        .ok_or_else(|| error(INPUT, "format must be a string"))?;
    let o = options(req)?;
    match format {
        "cdd_ine" | "lrs" | "mps" | "lp" => return lp_export(req, format, o),
        "json" if req.get("model").is_some() => return lp_export(req, format, o),
        _ => {}
    }
    if req.get("model").is_some() {
        return Err(error(
            INPUT,
            "this export format requires bounds, not model",
        ));
    }
    let f: render::Format = format
        .parse()
        .map_err(|e: render::ExportError| error(INPUT, e.to_string()))?;
    // `strip_data_certificates` (alias `strip_data_specific_certificates`) removes only
    // explicitly data-specific sharpness witnesses; it is accepted for every bound export
    // and is a no-op for formats that do not emit certificates.
    const STRIP_KEYS: &[&str] = &[
        "strip_data_certificates",
        "strip_data_specific_certificates",
    ];
    let strip_data = match STRIP_KEYS.iter().filter(|k| o.contains_key(**k)).count() {
        0 => false,
        1 => {
            let key = STRIP_KEYS.iter().find(|k| o.contains_key(**k)).unwrap();
            bool_opt(o, key, false)?
        }
        _ => return Err(error(
            INPUT,
            "strip_data_certificates and strip_data_specific_certificates must not both be given",
        )),
    };
    // Validate option applicability rather than silently letting an exporter ignore it.
    let allowed: &[&str] = match f {
        render::Format::Latex => &[
            "prob",
            "notation",
            "env",
            "standalone",
            "uppercase",
            "strip_data_certificates",
            "strip_data_specific_certificates",
        ],
        render::Format::Mathml => &[
            "prob",
            "notation",
            "standalone",
            "uppercase",
            "strip_data_certificates",
            "strip_data_specific_certificates",
        ],
        render::Format::Markdown => &[
            "prob",
            "notation",
            "uppercase",
            "math",
            "strip_data_certificates",
            "strip_data_specific_certificates",
        ],
        render::Format::Text => &[
            "uppercase",
            "style",
            "order",
            "strip_data_certificates",
            "strip_data_specific_certificates",
        ],
        render::Format::Json => &[
            "strip_data_certificates",
            "strip_data_specific_certificates",
        ],
        _ => &[
            "name",
            "strip_data_certificates",
            "strip_data_specific_certificates",
        ],
    };
    check_keys(o, allowed, "export")?;
    let mut export_opts_map = o.clone();
    for k in STRIP_KEYS {
        export_opts_map.remove(*k);
    }
    let opts = render::ExportOptions::from_json(&Value::Object(export_opts_map))
        .map_err(|e| error(INPUT, e.to_string()))?;
    if f == render::Format::Markdown
        && !opts.math
        && (o.contains_key("prob") || o.contains_key("notation"))
    {
        return Err(error(
            INPUT,
            "markdown prob and notation options require math=true",
        ));
    }
    if f == render::Format::Text {
        if opts.style != render::TextStyle::Causaloptim1x && o.contains_key("order") {
            return Err(error(INPUT, "text order requires style=1x"));
        }
        if opts.style == render::TextStyle::Causaloptim1x && o.contains_key("uppercase") {
            return Err(error(INPUT, "uppercase is not applicable to text style=1x"));
        }
    }
    let value = req
        .get("bounds")
        .ok_or_else(|| error(INPUT, "bounds is required"))?;
    let mut value = value.clone();
    if strip_data {
        strip_data_witnesses(&mut value);
    }
    let b =
        parse_any_bound_result(&value).map_err(|e| error(INPUT, format!("invalid bounds: {e}")))?;
    let result = render::export_any(&b, f, &opts).map_err(|e| error(INPUT, e.to_string()))?;
    Ok((
        serde_json::to_value(result).map_err(|e| error(INPUT, e.to_string()))?,
        vec![],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model_value() -> Value {
        json!({"schema_version":"1.0.0", "variables":[{"name":"X","levels":2},{"name":"Y","levels":2}],
            "edges":[{"from":"X","to":"Y"}], "latent_sets":[{"members":["X","Y"]}], "query":"ATE(X -> Y)"})
    }

    fn iv_bounds() -> Value {
        serde_json::from_str(include_str!(
            "../../co-bounds/tests/data/export/iv_ate.bounds.json"
        ))
        .unwrap()
    }

    fn iv_probabilities() -> Value {
        let b = bounds(&json!({"bounds":iv_bounds()})).unwrap();
        let mut p = Map::new();
        for (s, _) in &b.observables.0 {
            p.insert(s.clone(), json!("1/4"));
        }
        Value::Object(p)
    }

    #[test]
    fn solve_matches_cli_core_and_certificates_verify() {
        let m = model_value();
        // omit_model: the result must equal the core result exactly.
        let req = json!({"model":m,"options":{"backend":"cddlib","prune":false,"hyperarc":false,"omit_model":true}});
        let (actual, diagnostics) = solve(&req).unwrap();
        let typed = model(&req).unwrap();
        let solved = co_bounds::solve(
            &typed,
            &SolveOptions {
                prune: false,
                ..SolveOptions::default()
            },
            &AutoBackend::new(BackendChoice::Cdd),
        )
        .unwrap();
        assert_eq!(actual, serde_json::to_value(&solved.result).unwrap());
        assert_eq!(diagnostics, solved.diagnostics);
        let (_, default_diags) = solve(&json!({"model":m})).unwrap();
        assert!(!default_diags.iter().any(|d| d.code == "W301"));
        let (certified, _) = solve(
            &json!({"model":m,"options":{"prune":false,"certificates":true,"omit_model":true}}),
        )
        .unwrap();
        let b = BoundResult::from_json_str(&certified.to_string()).unwrap();
        assert!(b.certificates.is_some());
        let lp = co_cert::lp_of_result(&typed, &b).unwrap();
        co_cert::verify_bound_result(&b, &lp).unwrap();
    }

    #[test]
    fn solve_embeds_model_by_default_preserving_metadata_and_layout() {
        let m = json!({"schema_version":"1.0.0",
            "metadata":{"title":"t","authors":["a"]},
            "layout":{"nodes":{"X":{"x":1,"y":2}}},
            "variables":[{"name":"X","levels":2},{"name":"Y","levels":2}],
            "edges":[{"from":"X","to":"Y"}], "latent_sets":[{"members":["X","Y"]}], "query":"ATE(X -> Y)"});
        // Default: embedded, schema 1.4, raw model verbatim.
        let (actual, _) = solve(&json!({"model":m})).unwrap();
        assert_eq!(actual["schema_version"], "1.4.0");
        assert_eq!(actual["model"], m);
        assert_eq!(actual["model"]["metadata"]["title"], "t");
        assert_eq!(actual["model"]["layout"]["nodes"]["X"]["x"], 1);
        // omit_model / include_model: false suppress it; include_model: true forces it.
        let (omitted, _) = solve(&json!({"model":m,"options":{"omit_model":true}})).unwrap();
        assert!(omitted.get("model").is_none());
        assert_eq!(omitted["schema_version"], "1.0.0");
        let (omitted2, _) = solve(&json!({"model":m,"options":{"include_model":false}})).unwrap();
        assert!(omitted2.get("model").is_none());
        let (included, _) = solve(&json!({"model":m,"options":{"include_model":true}})).unwrap();
        assert_eq!(included["model"], m);
        assert_eq!(included["schema_version"], "1.4.0");
        // Both given is an error; non-boolean values are rejected.
        assert!(
            solve(&json!({"model":m,"options":{"omit_model":true,"include_model":true}})).is_err()
        );
        assert!(solve(&json!({"model":m,"options":{"omit_model":"yes"}})).is_err());
        assert!(solve(&json!({"model":m,"options":{"include_model":0}})).is_err());
    }

    #[test]
    fn solve_tags_generic_witnesses_and_export_strips_only_data_specific() {
        let m = model_value();
        let (certified, _) =
            solve(&json!({"model":m,"options":{"prune":false,"certificates":true}})).unwrap();
        assert_eq!(certified["schema_version"], "1.4.0");
        let sharpness = certified["certificates"]["sharpness"].as_array().unwrap();
        assert!(!sharpness.is_empty());
        assert!(sharpness.iter().all(|w| w["origin"] == "attained"));
        // Inject a data-specific witness (certify_at output shape, explicitly tagged).
        let mut with_data = certified.clone();
        let mut data_witness = sharpness[0].clone();
        data_witness["origin"] = json!("data");
        with_data["certificates"]["sharpness"]
            .as_array_mut()
            .unwrap()
            .push(data_witness);
        // Without stripping, the data witness survives the JSON export.
        let (kept, _) = export(&json!({"bounds":with_data,"format":"json"})).unwrap();
        let kept_doc: Value = serde_json::from_str(kept["text"].as_str().unwrap()).unwrap();
        assert_eq!(
            kept_doc["certificates"]["sharpness"]
                .as_array()
                .unwrap()
                .len(),
            sharpness.len() + 1
        );
        assert_eq!(kept_doc["model"], certified["model"]);
        // With stripping, only the data witness goes; generic witnesses and validity stay.
        let (stripped, _) = export(
            &json!({"bounds":with_data,"format":"json","options":{"strip_data_certificates":true}}),
        )
        .unwrap();
        let stripped_doc: Value = serde_json::from_str(stripped["text"].as_str().unwrap()).unwrap();
        assert_eq!(
            stripped_doc["certificates"]["sharpness"]
                .as_array()
                .unwrap()
                .len(),
            sharpness.len()
        );
        assert!(stripped_doc["certificates"]["sharpness"]
            .as_array()
            .unwrap()
            .iter()
            .all(|w| w["origin"] == "attained"));
        assert_eq!(
            stripped_doc["certificates"]["validity"],
            certified["certificates"]["validity"]
        );
        // The alias works; stripping generic-only certificates removes nothing.
        let (stripped2, _) = export(
            &json!({"bounds":certified,"format":"json","options":{"strip_data_specific_certificates":true}}),
        )
        .unwrap();
        let stripped2_doc: Value =
            serde_json::from_str(stripped2["text"].as_str().unwrap()).unwrap();
        assert_eq!(
            stripped2_doc["certificates"]["sharpness"]
                .as_array()
                .unwrap()
                .len(),
            sharpness.len()
        );
        // Stripping also applies before a non-JSON export (no-op there, must succeed).
        assert!(export(
            &json!({"bounds":with_data,"format":"text","options":{"strip_data_certificates":true}})
        )
        .is_ok());
        // Bad strip options are rejected.
        assert!(export(
            &json!({"bounds":with_data,"format":"json","options":{"strip_data_certificates":"yes"}})
        )
        .is_err());
        assert!(export(&json!({"bounds":with_data,"format":"json","options":{"strip_data_certificates":true,"strip_data_specific_certificates":true}})).is_err());
    }

    #[test]
    fn errors_report_utf16_and_reject_top_level_options() {
        let mut m = model_value();
        m["constraints"] = json!(["p{Y = 1} ≥ p{W = 0}"]);
        for ds in [
            solve(&json!({"model":m,"options":{"prune":false}})).unwrap_err(),
            export(&json!({"model":m,"format":"lrs"})).unwrap_err(),
        ] {
            let d = ds.iter().find(|d| d.code == "Q101").unwrap();
            assert_eq!(d.span.unwrap(), co_query::Span::new(13, 14));
        }
        assert!(solve(&json!({"model":model_value(),"timeout_ms":1})).is_err());
        assert!(solve(
            &json!({"model":model_value(),"timeout_ms":null,"options":{"timeout_ms":null}})
        )
        .is_err());
        assert!(solve(&json!({"model":model_value(),"prune":true})).is_err());
        assert!(evaluate(
            &json!({"bounds":iv_bounds(),"probabilities":iv_probabilities(),"exactt":true})
        )
        .is_err());
    }

    #[test]
    fn solve_rejects_unsupported_and_bad_options() {
        for options in [
            json!({"prune":"yes"}),
            json!({"hyperarc":"yes"}),
            json!({"backend":"native"}),
            json!({"timeout_ms":10}),
            json!({"timeout_ms":-1}),
            json!({"certificates":"yes"}),
            json!({"unknown":1}),
            json!([]),
        ] {
            assert!(
                solve(&json!({"model":model_value(),"options":options})).is_err(),
                "{options}"
            );
        }
    }

    #[test]
    fn evaluate_scenarios_counts_and_rows_match_cli_core() {
        let b = iv_bounds();
        let probs = iv_probabilities();
        let req = json!({"bounds":b,"probabilities":[probs.clone(),probs],"exact":true});
        let (actual, _) = evaluate(&req).unwrap();
        let typed = bounds(&req).unwrap();
        let distributions =
            eval::distributions_from_json(&typed, &json!({"probabilities":req["probabilities"]}))
                .unwrap();
        let expected: Vec<_> = distributions
            .iter()
            .map(|p| eval::evaluate(&typed, p).unwrap().to_json(true))
            .collect();
        assert_eq!(actual["rows"], json!(expected));
        assert!(actual["rows"][0]["lower"].as_str().is_some());
        let counts = json!({"variables":["Z","X","Y"],"rows":[[0,0,0,1],[0,0,1,1],[0,1,0,1],[0,1,1,1], [1,0,0,1],[1,0,1,1],[1,1,0,1],[1,1,1,1]]});
        let rows = json!({"variables":["Z","X","Y"],"rows":[[0,0,0],[0,0,1],[0,1,0],[0,1,1], [1,0,0],[1,0,1],[1,1,0],[1,1,1]]});
        let counted = evaluate(&json!({"bounds":b,"counts":counts,"exact":true}))
            .unwrap()
            .0;
        let individuals = evaluate(&json!({"bounds":b,"rows":rows,"exact":true}))
            .unwrap()
            .0;
        assert_eq!(counted["rows"][0], actual["rows"][0]);
        assert_eq!(individuals["rows"][0], actual["rows"][0]);
        let float = evaluate(&json!({"bounds":b,"probabilities":iv_probabilities()}))
            .unwrap()
            .0;
        assert!(float["rows"][0]["lower"].is_number());
    }

    #[test]
    fn evaluate_probability_tolerance_is_opt_in_and_warns_on_change() {
        let mut b = iv_bounds();
        let mut p = iv_probabilities();
        let groups: Vec<Vec<String>> = ["__Z_0", "__Z_1"]
            .iter()
            .map(|suffix| {
                p.as_object()
                    .unwrap()
                    .keys()
                    .filter(|s| s.ends_with(suffix))
                    .cloned()
                    .collect()
            })
            .collect();
        b["extensions"]["x-normalized-observable-groups"] = json!(groups);
        for v in p.as_object_mut().unwrap().values_mut() {
            *v = json!("0.24999999999999999");
        }
        let strict = evaluate(&json!({"bounds":b,"probabilities":p,"exact":true})).unwrap();
        assert_eq!(strict.0["rows"][0]["valid"], false);
        assert!(strict.1.is_empty());
        let snapped =
            evaluate(&json!({"bounds":b,"probabilities":p,"exact":true,"prob_tol":"1e-9"}))
                .unwrap();
        assert_eq!(snapped.0["rows"][0]["valid"], true);
        assert_eq!(snapped.1[0].code, "W402");
        assert!(snapped.1[0].message.contains("max change"));
        assert!(evaluate(&json!({"bounds":b,"probabilities":p,"prob_tol":"-1"})).is_err());
        assert!(evaluate(&json!({"bounds":b,"probabilities":p,"prob_tol":0.0001})).is_err());
    }

    #[test]
    fn evaluation_rejects_bad_inputs_and_marks_bad_probability_invalid() {
        let b = iv_bounds();
        for data in [
            json!({}),
            json!({"probabilities":{},"rows":{}}),
            json!({"probabilities":{"counts":{"variables":[],"rows":[]}}}),
            json!({"rows":{"variables":["X","X"],"rows":[]}}),
            json!({"counts":{"variables":[],"rows":[],"bogus":1}}),
            json!({"probabilities":iv_probabilities(),"exact":"yes"}),
        ] {
            let mut request = data.as_object().unwrap().clone();
            request.insert("bounds".into(), b.clone());
            assert!(evaluate(&Value::Object(request)).is_err(), "{data}");
        }
        let mut bad = iv_probabilities();
        *bad.as_object_mut().unwrap().values_mut().next().unwrap() = json!("5/4");
        assert_eq!(
            evaluate(&json!({"bounds":b,"probabilities":bad}))
                .unwrap()
                .0["rows"][0]["valid"],
            false
        );
    }

    #[test]
    fn export_matches_core_formats_and_rejects_ignored_options() {
        let b = iv_bounds();
        let typed = bounds(&json!({"bounds":b})).unwrap();
        for format in render::Format::ALL {
            let (v, _) = export(&json!({"bounds":b,"format":format.name()})).unwrap();
            let expected =
                render::export(&typed, format, &render::ExportOptions::default()).unwrap();
            assert_eq!(v, serde_json::to_value(expected).unwrap());
        }
        for (format, opts) in [
            ("latex", json!({"style":"1x"})),
            ("text", json!({"order":["X"]})),
            ("markdown", json!({"prob":"Pr"})),
            ("json", json!({"name":"x"})),
        ] {
            assert!(export(&json!({"bounds":b,"format":format,"options":opts})).is_err());
        }
        assert!(export(
            &json!({"bounds":b,"format":"latex","options":{"env":"align","prob":"Pr"}})
        )
        .is_ok());
        assert!(export(&json!({"bounds":b,"format":"mps"})).is_err());
    }

    #[test]
    fn lp_exports_are_exact_and_reject_unsupported_options() {
        let m = model_value();
        let model_req = json!({"model":m});
        let compiled = co_lp::compile(
            &model(&model_req).unwrap(),
            &co_lp::CompileOptions::default(),
        )
        .unwrap();
        for (name, side) in [("cdd_ine", "lower"), ("lrs", "upper")] {
            let (v, _) = export(&json!({"model":m,"format":name,"options":{"side":side}})).unwrap();
            let dual = co_bounds::DualProblem::new(
                compiled.problem(),
                if side == "lower" {
                    co_bounds::Side::Lower
                } else {
                    co_bounds::Side::Upper
                },
            );
            let lines: Vec<_> = v["text"].as_str().unwrap().lines().collect();
            assert_eq!(lines[0], "H-representation");
            assert_eq!(
                lines[2],
                format!("{} {} rational", dual.h.rows.len(), dual.h.dim + 1)
            );
            for (line, row) in lines[3..3 + dual.h.rows.len()].iter().zip(&dual.h.rows) {
                assert_eq!(
                    *line,
                    row.iter()
                        .map(co_bounds::num::to_string)
                        .collect::<Vec<_>>()
                        .join(" ")
                );
            }
        }
        let (v, _) = export(&json!({"model":m,"format":"json"})).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(v["text"].as_str().unwrap()).unwrap(),
            serde_json::to_value(compiled.problem()).unwrap()
        );
        assert!(export(&json!({"model":m,"format":"cdd_ine","options":{"at":{}}})).is_err());
        assert!(export(&json!({"model":m,"format":"json","options":{"side":"upper"}})).is_err());
    }

    #[test]
    fn numeric_export_validates_at_and_preserves_exact_rows() {
        let mut m = model_value();
        m["query"] = json!("1/3*ATE(X -> Y) - 2/7");
        m["constraints"] = json!(["p{Y(X = 0) = 1} == 1/3", "p{Y(X = 1) = 1} <= 2/3"]);
        let parsed = model(&json!({"model":m})).unwrap();
        let c = co_lp::compile(&parsed, &co_lp::CompileOptions::default()).unwrap();
        let p = c.problem();
        let mut at: Map<String, Value> =
            p.p.rows
                .iter()
                .map(|r| (r.symbol.clone(), json!("1/3")))
                .collect();
        for format in ["mps", "lp"] {
            let text =
                export(&json!({"model":m,"format":format,"options":{"at":at,"side":"upper"}}))
                    .unwrap()
                    .0["text"]
                    .as_str()
                    .unwrap()
                    .to_string();
            assert!(text.contains("objdef"));
            assert!(!text.contains("1/3")); // integer scaling, not floating approximation
            assert!(text.contains("c0") && text.contains("c1"));
            let envelope: Value = serde_json::from_str(&crate::api::export(
                &json!({"api_version":"1","model":m,"format":format,"options":{"at":at,"side":"upper"}}).to_string(),
            )).unwrap();
            assert_eq!(envelope["ok"], true);
            assert_eq!(envelope["result"]["text"], text);
            assert!(export(&json!({"model":m,"format":format})).is_err());
            assert!(export(&json!({"model":m,"format":format,"options":{"at":{}}})).is_err());
            assert!(
                export(&json!({"model":m,"format":format,"options":{"at":at,"side":"bad"}}))
                    .is_err()
            );
            let mut bad = at.clone();
            bad.insert("not_an_observable".into(), json!(0));
            assert!(export(&json!({"model":m,"format":format,"options":{"at":bad}})).is_err());
            let mut bad = at.clone();
            bad.insert(p.p.rows[0].display.clone(), json!(0));
            assert!(export(&json!({"model":m,"format":format,"options":{"at":bad}})).is_err());
            let mut bad = at.clone();
            bad.insert(p.p.rows[0].symbol.clone(), json!("4/3"));
            assert!(export(&json!({"model":m,"format":format,"options":{"at":bad}})).is_err());
        }
        at.remove(&p.p.rows[0].symbol);
        at.insert(p.p.rows[0].display.clone(), json!("1/3"));
        assert!(export(&json!({"model":m,"format":"lp","options":{"at":at}})).is_ok());
        m["parameters"] = json!([{"name":"d","lower":"0","upper":"1"}]);
        m["constraints"] = json!(["p{Y(X = 0) = 1} <= d"]);
        let ds = export(&json!({"model":m,"format":"mps","options":{"at":at}})).unwrap_err();
        assert!(ds.iter().any(|d| d.code == "Q121"));
    }

    #[test]
    fn numeric_exports_solve_with_highs_when_available() {
        use std::process::Command;
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/highs_check.py");
        let probe = Command::new("python3").args([script, "--probe"]).status();
        if !probe.as_ref().is_ok_and(|s| s.success()) {
            assert!(
                std::env::var_os("CO_ENGINE_REQUIRE_HIGHS").is_none(),
                "HiGHS is required for this test"
            );
            eprintln!("skipping external solver test: Python highspy unavailable");
            return;
        }
        let dir = std::env::temp_dir().join(format!("co-engine-lp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for scenario in ["basic", "constrained", "iv"] {
            let constrained = scenario == "constrained";
            let mut m = if scenario == "iv" {
                json!({"schema_version":"1.0.0",
                    "variables":[{"name":"Z","levels":2},{"name":"X","levels":2},{"name":"Y","levels":2}],
                    "edges":[{"from":"Z","to":"X"},{"from":"X","to":"Y"}],
                    "latent_sets":[{"members":["X","Y"]}]})
            } else {
                model_value()
            };
            m["query"] = json!("1/3*ATE(X -> Y) - 2/7");
            if constrained {
                m["constraints"] = json!(["p{Y(X = 0) = 1} == 1/3", "p{Y(X = 1) = 1} <= 2/3"]);
            }
            let parsed = model(&json!({"model":m})).unwrap();
            let compiled = co_lp::compile(&parsed, &co_lp::CompileOptions::default()).unwrap();
            let lp = co_cert::BoundsLp::from_problem(compiled.problem()).unwrap();
            if scenario == "iv" {
                assert!(compiled.problem().p.row_block.iter().any(Option::is_some));
            }
            let mut q = vec![co_bounds::num::zero(); lp.n_cols()];
            if constrained {
                let rows = &compiled.problem().constraint_rows;
                let a = (0..q.len())
                    .find(|&j| rows[0].b[j].is_one() && rows[1].b[j].is_zero())
                    .unwrap();
                let b = (0..q.len())
                    .find(|&j| rows[0].b[j].is_zero() && rows[1].b[j].is_one())
                    .unwrap();
                q[a] = co_bounds::num::parse_lenient("1/3").unwrap();
                q[b] = co_bounds::num::parse_lenient("2/3").unwrap();
            } else {
                let v = co_bounds::num::parse_lenient(&format!("1/{}", q.len())).unwrap();
                q.fill(v);
            }
            let point = lp.p_of(&q);
            let at: Map<String, Value> = lp
                .symbols
                .iter()
                .zip(&point)
                .map(|(s, v)| (s.clone(), json!(co_bounds::num::to_string(v))))
                .collect();
            let unconstrained_lp = if constrained {
                let mut unconstrained = m.clone();
                unconstrained.as_object_mut().unwrap().remove("constraints");
                let other = model(&json!({"model":unconstrained})).unwrap();
                let c = co_lp::compile(&other, &co_lp::CompileOptions::default()).unwrap();
                Some(co_cert::BoundsLp::from_problem(c.problem()).unwrap())
            } else {
                None
            };
            let mut constraints_change_optimum = false;
            for (side_name, side) in [
                ("lower", co_bounds::Side::Lower),
                ("upper", co_bounds::Side::Upper),
            ] {
                let exact = co_cert::mint_at(&lp, side, &point, &CddBackend).unwrap();
                if let Some(other) = &unconstrained_lp {
                    assert_eq!(other.symbols, lp.symbols);
                    let un = co_cert::mint_at(other, side, &point, &CddBackend).unwrap();
                    constraints_change_optimum |= un.value != exact.value;
                }
                for format in ["mps", "lp"] {
                    let result = export(
                        &json!({"model":m,"format":format,"options":{"at":at,"side":side_name}}),
                    )
                    .unwrap()
                    .0;
                    let path = dir.join(format!("{scenario}_{side_name}.{format}"));
                    std::fs::write(&path, result["text"].as_str().unwrap()).unwrap();
                    let output = Command::new("python3")
                        .arg(script)
                        .arg(&path)
                        .arg(co_bounds::num::to_f64(&exact.value).to_string())
                        .arg(side_name)
                        .output()
                        .unwrap();
                    assert!(
                        output.status.success(),
                        "{}\n{}\n{}",
                        path.display(),
                        String::from_utf8_lossy(&output.stdout),
                        String::from_utf8_lossy(&output.stderr)
                    );
                    let solution: Value = serde_json::from_slice(&output.stdout).unwrap();
                    let vars = &solution["variables"];
                    let qvals = (0..lp.n_cols())
                        .map(|j| vars[format!("q{j}")].as_f64().unwrap())
                        .collect::<Vec<_>>();
                    assert!(qvals.iter().all(|x| *x >= -1e-8));
                    assert!((qvals.iter().sum::<f64>() - 1.0).abs() < 1e-7);
                    for (i, v) in point.iter().enumerate() {
                        let actual = qvals
                            .iter()
                            .enumerate()
                            .map(|(j, q)| q * f64::from(compiled.problem().p.get(i, j)))
                            .sum::<f64>();
                        assert!((actual - co_bounds::num::to_f64(v)).abs() < 1e-7);
                    }
                    for row in &compiled.problem().constraint_rows {
                        let lhs = row
                            .b
                            .iter()
                            .zip(&qvals)
                            .map(|(c, q)| co_bounds::num::to_f64(&c.0) * q)
                            .sum::<f64>();
                        let rhs = co_bounds::num::to_f64(&row.d.constant.0);
                        if row.rel == co_lp::RowRel::Eq {
                            assert!((lhs - rhs).abs() < 1e-7);
                        } else {
                            assert!(lhs <= rhs + 1e-7);
                        }
                    }
                    let objective = compiled
                        .problem()
                        .objective
                        .as_ref()
                        .unwrap()
                        .alpha
                        .iter()
                        .zip(&qvals)
                        .map(|(a, q)| co_bounds::num::to_f64(&a.0) * q)
                        .sum::<f64>();
                    assert!((objective - solution["objective"].as_f64().unwrap()).abs() < 1e-7);
                    eprintln!("{} {side_name}: objective {objective}", path.display());
                }
            }
            if constrained {
                assert!(
                    constraints_change_optimum,
                    "test constraints must change at least one optimum"
                );
            }
            let impossible: Map<String, Value> =
                lp.symbols.iter().map(|s| (s.clone(), json!(0))).collect();
            assert!(co_cert::mint_at(
                &lp,
                co_bounds::Side::Lower,
                &vec![co_bounds::num::zero(); lp.n_obs()],
                &CddBackend
            )
            .is_err());
            for format in ["mps", "lp"] {
                let result =
                    export(&json!({"model":m,"format":format,"options":{"at":impossible}}))
                        .unwrap()
                        .0;
                let path = dir.join(format!("{scenario}_infeasible.{format}"));
                std::fs::write(&path, result["text"].as_str().unwrap()).unwrap();
                let output = Command::new("python3")
                    .arg(script)
                    .arg(&path)
                    .arg("infeasible")
                    .arg("lower")
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "{}\n{}\n{}",
                    path.display(),
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
