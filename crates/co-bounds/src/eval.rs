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

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::ast::BoundResult;
use crate::num::{self, Q};

/// The evaluation at one distribution of the observables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvalRow {
    /// Lower bound.
    pub lower: Q,
    /// Upper bound.
    pub upper: Q,
    /// Index of the first active lower term.
    pub lower_term: usize,
    /// Index of the first active upper term.
    pub upper_term: usize,
    /// All active lower terms (ties).
    pub lower_active: Vec<usize>,
    /// All active upper terms (ties).
    pub upper_active: Vec<usize>,
    /// True if every observable constraint holds (and no probability is negative).
    pub valid: bool,
    /// Indices of the violated observable constraints.
    pub violations: Vec<usize>,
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
    let negative = p.values().any(num_traits::Signed::is_negative);
    Ok(EvalRow {
        lower: lo.value,
        upper: up.value,
        lower_term: lo.active[0],
        upper_term: up.active[0],
        lower_active: lo.active,
        upper_active: up.active,
        valid: violations.is_empty() && !negative,
        violations,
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
pub fn probabilities_from_map(
    b: &BoundResult,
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
pub fn probabilities_from_counts(
    b: &BoundResult,
    variables: &[String],
    rows: &[(Vec<u32>, Q)],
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
    for (s, o) in &b.observables.0 {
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
        let numer: Q = rows
            .iter()
            .filter(|r| matches(r, &ev))
            .map(|r| r.1.clone())
            .sum();
        if num_traits::Zero::is_zero(&den) {
            return Err(format!(
                "no observations in the conditioning stratum of {s}, so it cannot be estimated"
            ));
        }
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
type CountTable = (Vec<String>, Vec<(Vec<u32>, Q)>);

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
pub fn distributions_from_json(
    b: &BoundResult,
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
pub fn distributions_from_csv(
    b: &BoundResult,
    text: &str,
) -> Result<Vec<BTreeMap<String, Q>>, String> {
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    let header: Vec<String> = split_csv(lines.next().ok_or("empty CSV")?);
    let rows: Vec<Vec<String>> = lines.map(split_csv).collect();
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
    if header.iter().all(|h| b.observables.resolve(h).is_some()) {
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
    for r in &rows {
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
    Ok(vec![probabilities_from_counts(b, &vars, &table)?])
}
