//! Evaluating a bound result on data (`spec/api.md` §4 and the engine `evaluate` call):
//! probabilities, counts or individual-level rows → the lower and upper bound, the active
//! terms, and the testable implications (observable constraints) that fail.
//!
//! All arithmetic is exact: decimal input such as `0.1` is read as the rational `1/10`.
//! JSON numbers parsed with serde_json retain their decimal representation via its
//! `arbitrary_precision` feature. Values already constructed from floats cannot recover
//! precision lost before reaching this API; use JSON text or rational strings instead.
//! Counts are turned into the observables of the bound result: `p[event | given] =
//! n(event, given) / n(given)` (with `n(∅) = N`, the total count).

use std::collections::{BTreeMap, BTreeSet};

use num_traits::Signed;
use serde_json::{json, Value};

use crate::ast::{AnyBoundResult, BoundNode, BoundResult, ExprValue, ObservableDict};
use crate::num::{self, Q};

/// Extension recording strata proved to sum to one on the compiled P domain.
pub const NORMALIZED_GROUPS: &str = "x-normalized-observable-groups";

/// Read the optional normalization metadata. Absence does not imply completeness:
/// an old result may describe only part of a table.
pub fn normalized_groups<B>(b: &BoundResult<B>) -> Result<Vec<Vec<String>>, String> {
    let Some(value) = b.extensions.as_ref().and_then(|e| e.get(NORMALIZED_GROUPS)) else {
        return Ok(Vec::new());
    };
    let groups: Vec<Vec<String>> = serde_json::from_value(value.clone())
        .map_err(|_| "invalid normalized observable groups".to_string())?;
    let mut seen = BTreeSet::new();
    for group in &groups {
        if group.is_empty() {
            return Err("empty normalized observable group".into());
        }
        let mut first = None;
        for symbol in group {
            let o = b
                .observables
                .get(symbol)
                .ok_or_else(|| format!("unknown normalized observable {symbol}"))?;
            if !seen.insert(symbol) {
                return Err(format!("duplicate normalized observable {symbol}"));
            }
            let key = (
                o.event.keys().cloned().collect::<Vec<_>>(),
                &o.given,
                &o.intervention,
            );
            if first.as_ref().is_some_and(|f| *f != key) {
                return Err("normalized observable group mixes strata".into());
            }
            first = Some(key);
        }
    }
    Ok(groups)
}

/// Snap a floating-origin point using the same proved groups as the probability checks.
/// Returns the greatest absolute change from the original point, in exact arithmetic.
pub fn snap_probabilities<B>(
    b: &BoundResult<B>,
    p: &mut BTreeMap<String, Q>,
    tol: &Q,
) -> Result<Q, String> {
    snap_point(&b.observables, &normalized_groups(b)?, p, tol)
}

/// Snap at a compiled LP, deriving exactly the groups recorded by the solve pipeline.
pub fn snap_compiled_probabilities(
    lp: &co_lp::LinearProblem,
    p: &mut BTreeMap<String, Q>,
    tol: &Q,
) -> Result<Q, String> {
    if tol == &num::zero() {
        return Ok(num::zero());
    }
    let observables = crate::solve::observable_dict(lp);
    let groups = crate::solve::normalized_observable_groups(lp);
    snap_point(&observables, &groups, p, tol)
}

fn snap_point(
    observables: &ObservableDict,
    groups: &[Vec<String>],
    p: &mut BTreeMap<String, Q>,
    tol: &Q,
) -> Result<Q, String> {
    if tol < &num::zero() {
        return Err("prob_tol must be nonnegative".into());
    }
    if tol == &num::zero() {
        return Ok(num::zero());
    }
    let before = p.clone();
    for value in p.values_mut() {
        if *value < num::zero() && *value >= -tol.clone() {
            *value = num::zero();
        }
    }
    // Never hide a cell outside the permitted envelope by normalization.
    let upper = num::one() + tol;
    let eligible = |v: &Q| v >= &num::zero() && v <= &upper;
    for group in groups {
        if group.iter().all(|s| p.get(s).is_some_and(eligible)) {
            let sum: Q = group.iter().map(|s| p[s].clone()).sum();
            if sum != num::zero() && (&sum - num::one()).abs() <= *tol {
                for s in group {
                    *p.get_mut(s).expect("group is present") /= &sum;
                }
            }
        }
    }
    type Key = (Vec<String>, BTreeMap<String, u32>, BTreeMap<String, u32>);
    let mut strata: BTreeMap<Key, Vec<&str>> = BTreeMap::new();
    for (s, o) in &observables.0 {
        strata
            .entry((
                o.event.keys().cloned().collect(),
                o.given.clone(),
                o.intervention.clone(),
            ))
            .or_default()
            .push(s);
    }
    for symbols in strata.values() {
        let present: Vec<&str> = symbols
            .iter()
            .copied()
            .filter(|s| p.contains_key(*s))
            .collect();
        if present.iter().all(|s| eligible(&p[*s])) {
            let sum: Q = present.iter().map(|s| p[*s].clone()).sum();
            if sum > num::one() && sum <= upper {
                for s in present {
                    *p.get_mut(s).expect("cell is present") /= &sum;
                }
            }
        }
    }
    Ok(p.iter()
        .map(|(s, q)| (q - &before[s]).abs())
        .max()
        .unwrap_or_else(num::zero))
}

/// Exact standard-probability checks, separate from model-specific implications.
/// A group must sum to one only if proved complete and every member is supplied.
/// Incomplete disjoint cells may sum to at most one.
pub fn probability_violations<B>(
    b: &BoundResult<B>,
    p: &BTreeMap<String, Q>,
) -> Result<Vec<String>, String> {
    let normalized = normalized_groups(b)?;
    let mut issues = Vec::new();
    for (s, value) in p {
        if value < &num::zero() || value > &num::one() {
            issues.push(format!("{s} is outside [0,1]"));
        }
    }
    type Key = (Vec<String>, BTreeMap<String, u32>, BTreeMap<String, u32>);
    let mut strata: BTreeMap<Key, Vec<&str>> = BTreeMap::new();
    for (s, o) in &b.observables.0 {
        strata
            .entry((
                o.event.keys().cloned().collect(),
                o.given.clone(),
                o.intervention.clone(),
            ))
            .or_default()
            .push(s);
    }
    for symbols in strata.values() {
        let sum: Q = symbols.iter().filter_map(|s| p.get(*s)).cloned().sum();
        if sum > num::one() {
            issues.push(format!(
                "observable cells in {symbols:?} sum to more than one"
            ));
        }
    }
    for group in normalized {
        if group.iter().all(|s| p.contains_key(s)) {
            let sum: Q = group.iter().map(|s| p[s].clone()).sum();
            if sum != num::one() {
                issues.push(format!(
                    "normalized observable cells {group:?} do not sum to one"
                ));
            }
        }
    }
    Ok(issues)
}

/// The evaluation at one distribution of the observables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvalRow {
    /// Lower bound.
    pub lower: Q,
    /// Upper bound.
    pub upper: Q,
    /// Zero-based index of the first active term in `BoundResult::lower.terms`.
    pub lower_term: usize,
    /// Zero-based index of the first active term in `BoundResult::upper.terms`.
    pub upper_term: usize,
    /// All active lower term indices in ascending order, including exact ties.
    pub lower_active: Vec<usize>,
    /// All active upper term indices in ascending order, including exact ties.
    pub upper_active: Vec<usize>,
    /// True if the listed implications and standard probability checks hold.
    pub valid: bool,
    /// Indices of the violated observable constraints.
    pub violations: Vec<usize>,
    /// Standard-probability failures, distinct from testable implications.
    pub probability_violations: Vec<String>,
}

/// Evaluate at `p` (symbol → probability; every symbol used by a term must be present).
pub fn evaluate(b: &BoundResult, p: &BTreeMap<String, Q>) -> Result<EvalRow, String> {
    if b.joint_domain.is_some() {
        return Err("parameterized result requires evaluate_with_parameters".into());
    }
    let get = |s: &str| p.get(s).cloned();
    let lo = b.lower.eval(&get)?;
    let up = b.upper.eval(&get)?;
    let mut violations = Vec::new();
    for (i, c) in b.observable_constraints.iter().enumerate() {
        if !c.holds(&get)? {
            violations.push(i);
        }
    }
    let probability_violations = probability_violations(b, p)?;
    Ok(EvalRow {
        lower: lo.value,
        upper: up.value,
        lower_term: lo.active[0],
        upper_term: up.active[0],
        lower_active: lo.active,
        upper_active: up.active,
        valid: violations.is_empty() && probability_violations.is_empty(),
        violations,
        probability_violations,
    })
}

/// Evaluate an exact joint point, rejecting missing coordinates and infeasible points.
pub fn evaluate_with_parameters(
    b: &BoundResult,
    p: &BTreeMap<String, Q>,
    theta: &BTreeMap<String, Q>,
) -> Result<EvalRow, String> {
    let domain = b
        .joint_domain
        .as_ref()
        .ok_or("result has no joint domain")?;
    if p.len() != b.observables.0.len() || b.observables.symbols().any(|k| !p.contains_key(k)) {
        return Err("missing or unknown observable".into());
    }
    if theta.len() != b.parameters.len() || b.parameters.keys().any(|k| !theta.contains_key(k)) {
        return Err("missing or unknown parameter".into());
    }
    if !probability_violations(b, p)?.is_empty() {
        return Err("infeasible joint point".into());
    }
    let value = |constant: &crate::ast::Rat,
                 obs: &BTreeMap<String, crate::ast::Rat>,
                 params: &BTreeMap<String, crate::ast::Rat>|
     -> Result<Q, String> {
        let mut v = constant.0.clone();
        for (k, c) in obs {
            v += &c.0 * p.get(k).ok_or_else(|| format!("unknown observable {k}"))?;
        }
        for (k, c) in params {
            v += &c.0
                * theta
                    .get(k)
                    .ok_or_else(|| format!("unknown parameter {k}"))?;
        }
        Ok(v)
    };
    for (name, range) in &b.parameters {
        let x = &theta[name];
        if x < &range.lower.0 || x > &range.upper.0 {
            return Err("infeasible joint point".into());
        }
    }
    for c in domain {
        let v = value(&c.constant, &c.coefficients, &c.parameter_coefficients)?;
        let holds = match c.relation {
            crate::ast::Relation::Eq => num_traits::Zero::is_zero(&v),
            crate::ast::Relation::Ge => v >= num::zero(),
        };
        if !holds {
            return Err("infeasible joint point".into());
        }
    }
    let bound = |b: &crate::ast::Bound| -> Result<crate::ast::BoundValue, String> {
        let mut best: Option<Q> = None;
        let mut active = Vec::new();
        for (i, t) in b.terms.iter().enumerate() {
            let v = value(&t.constant, &t.coefficients, &t.parameter_coefficients)?;
            let better = best.as_ref().is_none_or(|x| match b.kind {
                crate::ast::BoundKind::Max => v > *x,
                crate::ast::BoundKind::Min => v < *x,
            });
            if better {
                best = Some(v);
                active = vec![i];
            } else if best.as_ref() == Some(&v) {
                active.push(i);
            }
        }
        Ok(crate::ast::BoundValue {
            value: best.ok_or("empty bound")?,
            active,
        })
    };
    let lo = bound(&b.lower)?;
    let up = bound(&b.upper)?;
    Ok(EvalRow {
        lower: lo.value,
        upper: up.value,
        lower_term: lo.active[0],
        upper_term: up.active[0],
        lower_active: lo.active,
        upper_active: up.active,
        valid: true,
        violations: vec![],
        probability_violations: vec![],
    })
}

/// Evaluate each point of a sensitivity grid independently.
pub fn evaluate_parameter_grid(
    b: &BoundResult,
    p: &BTreeMap<String, Q>,
    points: &[BTreeMap<String, Q>],
) -> Vec<Result<EvalRow, String>> {
    points
        .iter()
        .map(|theta| evaluate_with_parameters(b, p, theta))
        .collect()
}

impl EvalRow {
    /// JSON object (`exact`: rationals as strings; otherwise numbers).
    pub fn to_json(&self, exact: bool) -> Value {
        let n = |q: &Q| {
            if exact {
                json!(num::to_string(q))
            } else {
                json!(num::to_f64(q))
            }
        };
        json!({
            "lower": n(&self.lower),
            "upper": n(&self.upper),
            "lower_term": self.lower_term,
            "upper_term": self.upper_term,
            "lower_active": self.lower_active,
            "upper_active": self.upper_active,
            "valid": self.valid,
            "violations": self.violations,
            "probability_violations": self.probability_violations,
        })
    }
}

/// The evaluation of a bound result of any kind ([`AnyBoundResult`]) at one distribution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnyEvalRow {
    /// Lower bound, with its active terms or per-stratum values.
    pub lower: ExprValue,
    /// Upper bound, with its active terms or per-stratum values.
    pub upper: ExprValue,
    /// True if the listed implications and standard probability checks hold.
    pub valid: bool,
    /// Indices of the violated observable constraints.
    pub violations: Vec<usize>,
    /// Standard-probability failures, distinct from testable implications.
    pub probability_violations: Vec<String>,
}

/// Evaluate a bound result of any kind at `p` (symbol → probability). Strata of an averaged
/// bound with weight zero are skipped, and so are the observable constraints that use a
/// symbol without a value (conditional observables of an empty stratum).
pub fn evaluate_any(b: &AnyBoundResult, p: &BTreeMap<String, Q>) -> Result<AnyEvalRow, String> {
    if b.joint_domain.is_some()
        || !b.parameters.is_empty()
        || b.lower.node_has_parameters()
        || b.upper.node_has_parameters()
    {
        return Err(
            "parameterized result requires evaluate_with_parameters on an affine bound".into(),
        );
    }
    let get = |s: &str| p.get(s).cloned();
    let lower = b.lower.eval(&get)?;
    let upper = b.upper.eval(&get)?;
    let mut violations = Vec::new();
    for (i, c) in b.observable_constraints.iter().enumerate() {
        if c.coefficients.keys().all(|s| p.contains_key(s)) && !c.holds(&get)? {
            violations.push(i);
        }
    }
    let probability_violations = probability_violations(b, p)?;
    Ok(AnyEvalRow {
        lower,
        upper,
        valid: violations.is_empty() && probability_violations.is_empty(),
        violations,
        probability_violations,
    })
}

impl AnyEvalRow {
    /// JSON object: `lower`/`upper` values, their details (`lower_detail`, `upper_detail`:
    /// active terms or strata), `valid` and `violations`.
    pub fn to_json(&self, exact: bool) -> Value {
        let n = |q: &Q| {
            if exact {
                json!(num::to_string(q))
            } else {
                json!(num::to_f64(q))
            }
        };
        json!({
            "lower": n(&self.lower.value),
            "upper": n(&self.upper.value),
            "lower_detail": self.lower.to_json(exact),
            "upper_detail": self.upper.to_json(exact),
            "valid": self.valid,
            "violations": self.violations,
            "probability_violations": self.probability_violations,
        })
    }
}

fn number(v: &Value) -> Result<Q, String> {
    match v {
        Value::String(s) => num::parse_lenient(s),
        Value::Number(n) => num::parse_lenient(&n.to_string()),
        other => Err(format!(
            "expected a number or a rational string, got {other}"
        )),
    }
}

/// Probabilities keyed by identifier or display form → by identifier form.
pub fn probabilities_from_map<B>(
    b: &BoundResult<B>,
    m: &serde_json::Map<String, Value>,
) -> Result<BTreeMap<String, Q>, String> {
    let mut out = BTreeMap::new();
    for (k, v) in m {
        let s = b.observables.resolve(k).ok_or_else(|| {
            format!("unknown observable {k:?} (not in the bound result's observables)")
        })?;
        if out.insert(s.to_string(), number(v)?).is_some() {
            return Err(format!("observable {s} given twice"));
        }
    }
    Ok(out)
}

/// Observables from cell counts over `variables` (`rows`: levels and a count).
///
/// For a result with covariate-averaged bounds, an observable whose conditioning stratum is
/// empty is left out instead of rejected (its stratum has weight zero and is skipped by
/// [`evaluate_any`]).
pub fn probabilities_from_counts<B: BoundNode>(
    b: &BoundResult<B>,
    variables: &[String],
    rows: &[(Vec<u32>, Q)],
) -> Result<BTreeMap<String, Q>, String> {
    let lenient = b.lower.node_has_average() || b.upper.node_has_average();
    observables_from_counts(&b.observables, variables, rows, lenient)
}

/// The observables of `dict` from cell counts (or joint probabilities) over `variables`:
/// `p[event | given] = n(event, given) / n(given)`. With `skip_empty`, observables whose
/// conditioning stratum has no observations are left out; otherwise they are an error.
pub fn observables_from_counts(
    dict: &ObservableDict,
    variables: &[String],
    rows: &[(Vec<u32>, Q)],
    skip_empty: bool,
) -> Result<BTreeMap<String, Q>, String> {
    for r in rows {
        if r.0.len() != variables.len() {
            return Err(format!(
                "a row has {} levels but there are {} variables",
                r.0.len(),
                variables.len()
            ));
        }
        if num_traits::Signed::is_negative(&r.1) {
            return Err("negative count".into());
        }
    }
    let col = |name: &str| variables.iter().position(|v| v == name);
    let mut out = BTreeMap::new();
    for (s, o) in &dict.0 {
        if !o.intervention.is_empty() {
            return Err(format!(
                "{s} is an experimental-arm observable ({}); observational counts cannot estimate it: supply the observables as probabilities",
                o.display_form()
            ));
        }

        let mut cond: Vec<(usize, u32)> = Vec::new();
        for (n, &l) in &o.given {
            cond.push((
                col(n).ok_or_else(|| format!("the data have no column {n} (needed for {s})"))?,
                l,
            ));
        }
        let mut ev = cond.clone();
        for (n, &l) in &o.event {
            ev.push((
                col(n).ok_or_else(|| format!("the data have no column {n} (needed for {s})"))?,
                l,
            ));
        }
        let matches = |r: &(Vec<u32>, Q), c: &[(usize, u32)]| c.iter().all(|&(i, l)| r.0[i] == l);
        let den: Q = rows
            .iter()
            .filter(|r| matches(r, &cond))
            .map(|r| r.1.clone())
            .sum();
        if num_traits::Zero::is_zero(&den) {
            if skip_empty {
                continue;
            }
            return Err(format!(
                "no observations in the conditioning stratum of {s}, so it cannot be estimated"
            ));
        }
        let numer: Q = rows
            .iter()
            .filter(|r| matches(r, &ev))
            .map(|r| r.1.clone())
            .sum();
        out.insert(s.clone(), numer / den);
    }
    Ok(out)
}
fn level(v: &Value) -> Result<u32, String> {
    match v {
        Value::Number(n) => n
            .as_u64()
            .and_then(|x| u32::try_from(x).ok())
            .ok_or_else(|| format!("level {n} is not a non-negative integer")),
        Value::String(s) => s
            .trim()
            .parse()
            .map_err(|_| format!("level {s:?} is not a non-negative integer")),
        other => Err(format!("level {other} is not a non-negative integer")),
    }
}

/// Cell counts: variable names and `(levels, count)` rows.
pub type CountTable = (Vec<String>, Vec<(Vec<u32>, Q)>);

/// A count table from JSON `{"variables": [...], "rows": [[levels..., count], ...]}`
/// (`with_count`), or individual rows `[[levels...], ...]` (each counted once).
pub fn count_table(v: &Value, with_count: bool) -> Result<CountTable, String> {
    table(v, with_count)
}

/// A count table from the JSON data forms `{"counts": {...}}` or `{"rows": {...}}`
/// (`None` for other forms, e.g. probabilities keyed by observable).
pub fn count_table_from_json(v: &Value) -> Option<Result<CountTable, String>> {
    let obj = v.as_object()?;
    match (obj.get("counts"), obj.get("rows")) {
        (Some(_), Some(_)) => Some(Err("give exactly one of counts or rows".into())),
        (Some(c), None) => Some(table(c, true)),
        (None, Some(r)) => Some(table(r, false)),
        (None, None) => None,
    }
}

/// A count table from CSV text with variable columns and an optional weight column
/// (`count`, `n`, `prob`, `p`, `probability`, `freq`); without one, each row counts once.
pub fn count_table_from_csv(text: &str) -> Result<CountTable, String> {
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    let header: Vec<String> = split_csv(lines.next().ok_or("empty CSV")?);
    let rows: Vec<Vec<String>> = lines.map(split_csv).collect();
    table_from_csv_rows(&header, &rows)
}

fn table_from_csv_rows(header: &[String], rows: &[Vec<String>]) -> Result<CountTable, String> {
    for (i, r) in rows.iter().enumerate() {
        if r.len() != header.len() {
            return Err(format!(
                "CSV row {} has {} fields, the header has {}",
                i + 2,
                r.len(),
                header.len()
            ));
        }
    }
    let weight = header.iter().position(|h| {
        matches!(
            h.to_ascii_lowercase().as_str(),
            "count" | "n" | "prob" | "p" | "probability" | "freq"
        )
    });
    let vars: Vec<String> = header
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != weight)
        .map(|(_, h)| h.clone())
        .collect();
    let mut table = Vec::with_capacity(rows.len());
    for r in rows {
        let mut levels = Vec::with_capacity(vars.len());
        let mut w = num::one();
        for (i, x) in r.iter().enumerate() {
            if Some(i) == weight {
                w = num::parse_lenient(x)?;
            } else {
                levels.push(x.parse::<u32>().map_err(|_| {
                    format!(
                        "level {x:?} in column {} is not a non-negative integer",
                        header[i]
                    )
                })?);
            }
        }
        table.push((levels, w));
    }
    Ok((vars, table))
}

fn table(v: &Value, with_count: bool) -> Result<CountTable, String> {
    let vars: Vec<String> = v["variables"]
        .as_array()
        .ok_or("expected \"variables\": [names]")?
        .iter()
        .map(|x| {
            x.as_str()
                .map(str::to_string)
                .ok_or("variable names must be strings")
        })
        .collect::<Result<_, _>>()?;
    let rows = v["rows"]
        .as_array()
        .ok_or("expected \"rows\": [[...], ...]")?;
    let k = vars.len();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let r = r.as_array().ok_or("each row must be an array")?;
        let want = if with_count { k + 1 } else { k };
        if r.len() != want {
            return Err(format!("a row has {} entries, expected {want}", r.len()));
        }
        let levels = r[..k].iter().map(level).collect::<Result<Vec<_>, _>>()?;
        let count = if with_count {
            number(&r[k])?
        } else {
            num::one()
        };
        out.push((levels, count));
    }
    Ok((vars, out))
}

/// The distributions of an engine `evaluate` request (or of a CLI JSON data file):
/// `{"probabilities": {...} | [{...}, ...]}`, `{"counts": {"variables", "rows"}}`,
/// `{"rows": {"variables", "rows"}}`, or a bare `{symbol: value}` object / array of them.
pub fn distributions_from_json<B: BoundNode>(
    b: &BoundResult<B>,
    v: &Value,
) -> Result<Vec<BTreeMap<String, Q>>, String> {
    let obj = v.as_object();
    let has = |k: &str| obj.is_some_and(|o| o.contains_key(k));
    let n_kinds = ["probabilities", "counts", "rows"]
        .iter()
        .filter(|k| has(k))
        .count();
    if n_kinds > 1 {
        return Err("give exactly one of probabilities, counts or rows".into());
    }
    if has("probabilities") {
        return distributions_from_json(b, &v["probabilities"]);
    }
    if has("counts") {
        let (vars, rows) = table(&v["counts"], true)?;
        return Ok(vec![probabilities_from_counts(b, &vars, &rows)?]);
    }
    if has("rows") {
        let (vars, rows) = table(&v["rows"], false)?;
        return Ok(vec![probabilities_from_counts(b, &vars, &rows)?]);
    }
    match v {
        Value::Object(m) => Ok(vec![probabilities_from_map(b, m)?]),
        Value::Array(a) => a
            .iter()
            .map(|x| {
                x.as_object()
                    .ok_or_else(|| "each scenario must be an object {symbol: value}".to_string())
                    .and_then(|m| probabilities_from_map(b, m))
            })
            .collect(),
        _ => Err("unrecognised data: expected an object".into()),
    }
}

/// Split one CSV line into fields (RFC 4180 quoting: `"a,b"`, `""` for a quote).
fn split_csv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => out.push(std::mem::take(&mut cur).trim().to_string()),
            (c, _) => cur.push(c),
        }
    }
    out.push(cur.trim().to_string());
    out
}

/// Parse CSV text (comma-separated, header row, RFC 4180 quoting; display-form headers such
/// as `p[X=1,Y=0|Z=1]` must be quoted):
/// * columns that are all observables (identifier or display form): one scenario per row;
/// * variable columns plus a `count` (or `n`) column: a contingency table;
/// * variable columns plus a `prob` (or `p`, `probability`) column: a joint-probability table
///   (treated like counts, so conditional observables are normalised within strata);
/// * variable columns only: individual-level data.
pub fn distributions_from_csv<B: BoundNode>(
    b: &BoundResult<B>,
    text: &str,
) -> Result<Vec<BTreeMap<String, Q>>, String> {
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    let header: Vec<String> = split_csv(lines.next().ok_or("empty CSV")?);
    let rows: Vec<Vec<String>> = lines.map(split_csv).collect();
    if header.iter().all(|h| b.observables.resolve(h).is_some()) {
        for (i, r) in rows.iter().enumerate() {
            if r.len() != header.len() {
                return Err(format!(
                    "CSV row {} has {} fields, the header has {}",
                    i + 2,
                    r.len(),
                    header.len()
                ));
            }
        }
        return rows
            .iter()
            .map(|r| {
                let mut m = BTreeMap::new();
                for (h, x) in header.iter().zip(r) {
                    let s = b.observables.resolve(h).expect("checked").to_string();
                    m.insert(s, num::parse_lenient(x)?);
                }
                Ok(m)
            })
            .collect();
    }
    let (vars, table) = table_from_csv_rows(&header, &rows)?;
    Ok(vec![probabilities_from_counts(b, &vars, &table)?])
}
