//! Certificates of a whole bound result: computation from a solved model ([`certify`],
//! [`certify_at`]), the `certificates` member of the bound-result schema ([`Certificates::to_json`],
//! [`Certificates::from_json`], [`attach_certificates`]) and its exact re-check
//! ([`verify_bound_result`]).
//!
//! JSON shape (`spec/bound-result.schema.json`, `$defs/certificates`):
//!
//! ```json
//! {"validity":   [{"bound": "lower", "term": 0, "dual": {"1": "1", "p_X_0_Y_0__Z_0": "-1"}}],
//!  "sharpness":  [{"bound": "lower", "term": 0, "method": "restricted_lp",
//!                  "at": {"p_X_0_Y_0__Z_0": "1/2", …}, "primal": {"x0y1": "1/2", …}}],
//!  "unattained": [{"bound": "upper", "term": 3}]}
//! ```
//!
//! `dual` is keyed by the dual coordinates (`"1"` for `y₀`, observable symbols for `y_P`,
//! `"constraint <i>"` for the multiplier of constraint row `i`); `primal` by response-type
//! (column) names; zero entries are omitted. `term` indexes the bound's `terms`.

use co_bounds::num::{self, Q};
use co_bounds::{BoundResult, PolyBackend, Side, Solved};
use num_traits::Zero;
use serde_json::{json, Map, Value};

use crate::lp::BoundsLp;
use crate::term::{term_witness, validity_certificate, verify_validity, verify_witness};
use crate::CertError;

/// A validity certificate of one bound term.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TermValidity {
    /// Which bound.
    pub side: Side,
    /// Index of the term in the bound.
    pub term: usize,
    /// The dual vector `[y₀, y_P, y_B]`.
    pub y: Vec<Q>,
}

/// A sharpness witness of one bound term at one point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TermWitness {
    /// Which bound.
    pub side: Side,
    /// Index of the term in the bound.
    pub term: usize,
    /// The observable distribution `p` (all observables).
    pub at: Vec<Q>,
    /// The response-type distribution attaining the term at `p` (all columns).
    pub q: Vec<Q>,
}

/// The certificates of a bound result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Certificates {
    /// One validity certificate per term.
    pub validity: Vec<TermValidity>,
    /// Sharpness witnesses.
    pub sharpness: Vec<TermWitness>,
    /// Terms attained nowhere on the model (dominated terms). With pruning on (the
    /// default) such terms are removed from the bound, so this list is empty; it only
    /// reports dominated terms of an unpruned bound. Computed exactly but not certified.
    pub unattained: Vec<(Side, usize)>,
}

/// Options of [`certify`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CertifyOptions {
    /// Also compute one sharpness witness per term (at a point of the model where the term
    /// is attained).
    pub witnesses: bool,
}

impl Default for CertifyOptions {
    fn default() -> Self {
        CertifyOptions { witnesses: true }
    }
}

fn bound_of(result: &BoundResult, side: Side) -> &co_bounds::Bound {
    match side {
        Side::Lower => &result.lower,
        Side::Upper => &result.upper,
    }
}

/// Certify every term of a solved model: a validity certificate per term (the dual vertex of
/// the term, or an LP solution when the vertex's term differs from the canonical one by an
/// identity that involves the constraint rows) and, if requested, a sharpness witness per
/// term. Every certificate is verified before it is returned.
pub fn certify(
    solved: &Solved,
    opts: &CertifyOptions,
    backend: &dyn PolyBackend,
) -> Result<Certificates, CertError> {
    let lp = BoundsLp::from_problem(solved.compiled.problem())?;
    let mut out = Certificates::default();
    for side in [Side::Lower, Side::Upper] {
        let ds = match side {
            Side::Lower => &solved.lower,
            Side::Upper => &solved.upper,
        };
        for (k, term) in bound_of(&solved.result, side).terms.iter().enumerate() {
            let t = lp.dense_term(term).map_err(CertError::Input)?;
            let hint = ds
                .generators
                .points
                .iter()
                .enumerate()
                .find_map(|(v, _)| (ds.result_term_of_vertex(v) == Some(k)).then_some(v))
                .map(|v| ds.generators.points[v].as_slice());
            let y = validity_certificate(&lp, side, &t, hint, backend).map_err(|e| match e {
                CertError::NotValid(m) => {
                    CertError::NotValid(format!("{} term {k}: {m}", side.as_str()))
                }
                e => e,
            })?;
            verify_validity(&lp, side, &t, &y).map_err(CertError::Backend)?;
            out.validity.push(TermValidity { side, term: k, y });
            if opts.witnesses {
                match term_witness(&lp, &t, None, backend)? {
                    Some(q) => out.sharpness.push(TermWitness {
                        side,
                        term: k,
                        at: lp.p_of(&q),
                        q,
                    }),
                    None => out.unattained.push((side, k)),
                }
            }
        }
    }
    Ok(out)
}

/// Sharpness at the user's data (api `certify_at`; 1.x `cell_certificate_at_p` for the active
/// term): for each side, a witness for the first active term of the bound at `p`. The bound
/// result must come from the same LP. Fails with [`CertError::NoWitness`] if `p` is outside
/// the model (no response-type distribution is compatible with it).
pub fn certify_at(
    lp: &BoundsLp,
    result: &BoundResult,
    p: &[Q],
    backend: &dyn PolyBackend,
) -> Result<Vec<TermWitness>, CertError> {
    if p.len() != lp.n_obs() {
        return Err(CertError::Input(format!(
            "p has {} entries, expected {}",
            p.len(),
            lp.n_obs()
        )));
    }
    let get = |s: &str| lp.symbols.iter().position(|x| x == s).map(|i| p[i].clone());
    let mut out = Vec::new();
    for side in [Side::Lower, Side::Upper] {
        let b = bound_of(result, side);
        let v = b.eval(&get).map_err(CertError::Input)?;
        let k = v.active[0];
        let t = lp.dense_term(&b.terms[k]).map_err(CertError::Input)?;
        match term_witness(lp, &t, Some(p), backend)? {
            Some(q) => out.push(TermWitness {
                side,
                term: k,
                at: p.to_vec(),
                q,
            }),
            None => {
                return Err(CertError::NoWitness(format!(
                    "no response-type distribution attains the {} bound at this p (p is outside the model)",
                    side.as_str()
                )))
            }
        }
    }
    Ok(out)
}

fn sparse(names: &[String], v: &[Q], keep_zeros: bool) -> Map<String, Value> {
    names
        .iter()
        .zip(v)
        .filter(|(_, x)| keep_zeros || !x.is_zero())
        .map(|(n, x)| (n.clone(), Value::String(num::to_string(x))))
        .collect()
}

fn dense(names: &[String], v: &Value, what: &str) -> Result<Vec<Q>, String> {
    let obj = v
        .as_object()
        .ok_or_else(|| format!("{what} must be an object"))?;
    let mut out = vec![num::zero(); names.len()];
    for (k, x) in obj {
        let i = names
            .iter()
            .position(|n| n == k)
            .ok_or_else(|| format!("{what}: unknown key {k:?}"))?;
        let s = x
            .as_str()
            .ok_or_else(|| format!("{what}.{k} must be a rational string"))?;
        out[i] = num::parse_canonical(s).map_err(|e| format!("{what}.{k}: {e}"))?;
    }
    Ok(out)
}

fn side_of(v: &Value) -> Result<Side, String> {
    match v.as_str() {
        Some("lower") => Ok(Side::Lower),
        Some("upper") => Ok(Side::Upper),
        _ => Err(format!("bound must be \"lower\" or \"upper\", got {v}")),
    }
}

fn term_of(v: &Value) -> Result<usize, String> {
    v.as_u64()
        .map(|x| x as usize)
        .ok_or_else(|| format!("term must be a non-negative integer, got {v}"))
}

impl Certificates {
    /// The `certificates` member of the bound result.
    pub fn to_json(&self, lp: &BoundsLp) -> Value {
        let dual_names = lp.dual_names();
        let validity: Vec<Value> = self
            .validity
            .iter()
            .map(|c| {
                json!({
                    "bound": c.side.as_str(),
                    "term": c.term,
                    "dual": sparse(&dual_names, &c.y, false),
                })
            })
            .collect();
        let sharpness: Vec<Value> = self
            .sharpness
            .iter()
            .map(|w| {
                json!({
                    "bound": w.side.as_str(),
                    "term": w.term,
                    "method": "restricted_lp",
                    "at": sparse(&lp.symbols, &w.at, true),
                    "primal": sparse(&lp.column_names, &w.q, false),
                })
            })
            .collect();
        let mut out = Map::new();
        out.insert("validity".into(), Value::Array(validity));
        out.insert("sharpness".into(), Value::Array(sharpness));
        if !self.unattained.is_empty() {
            out.insert(
                "unattained".into(),
                Value::Array(
                    self.unattained
                        .iter()
                        .map(|(s, k)| json!({"bound": s.as_str(), "term": k}))
                        .collect(),
                ),
            );
        }
        Value::Object(out)
    }

    /// Parse the `certificates` member of a bound result against the LP it certifies.
    pub fn from_json(v: &Value, lp: &BoundsLp) -> Result<Certificates, String> {
        let dual_names = lp.dual_names();
        let arr = |k: &str| -> Result<Vec<Value>, String> {
            match v.get(k) {
                None | Some(Value::Null) => Ok(Vec::new()),
                Some(Value::Array(a)) => Ok(a.clone()),
                Some(_) => Err(format!("certificates.{k} must be an array")),
            }
        };
        let mut out = Certificates::default();
        for (i, c) in arr("validity")?.iter().enumerate() {
            out.validity.push(TermValidity {
                side: side_of(&c["bound"]).map_err(|e| format!("validity[{i}]: {e}"))?,
                term: term_of(&c["term"]).map_err(|e| format!("validity[{i}]: {e}"))?,
                y: dense(&dual_names, &c["dual"], &format!("validity[{i}].dual"))?,
            });
        }
        for (i, c) in arr("sharpness")?.iter().enumerate() {
            out.sharpness.push(TermWitness {
                side: side_of(&c["bound"]).map_err(|e| format!("sharpness[{i}]: {e}"))?,
                term: term_of(&c["term"]).map_err(|e| format!("sharpness[{i}]: {e}"))?,
                at: dense(&lp.symbols, &c["at"], &format!("sharpness[{i}].at"))?,
                q: dense(
                    &lp.column_names,
                    &c["primal"],
                    &format!("sharpness[{i}].primal"),
                )?,
            });
        }
        for (i, c) in arr("unattained")?.iter().enumerate() {
            out.unattained.push((
                side_of(&c["bound"]).map_err(|e| format!("unattained[{i}]: {e}"))?,
                term_of(&c["term"]).map_err(|e| format!("unattained[{i}]: {e}"))?,
            ));
        }
        Ok(out)
    }
}

/// Certify a solved model ([`certify`] with default options) and store the result in
/// `solved.result.certificates`.
pub fn attach_certificates(
    solved: &mut Solved,
    backend: &dyn PolyBackend,
) -> Result<(), CertError> {
    let lp = BoundsLp::from_problem(solved.compiled.problem())?;
    let c = certify(solved, &CertifyOptions::default(), backend)?;
    solved.result.certificates = Some(c.to_json(&lp));
    Ok(())
}

/// Rebuild the LP a bound result was solved from: compile `model` with the options recorded in
/// `provenance.options` (`merge_columns`, `relax_sides`), after checking that the model hash
/// matches `provenance.model_hash`. The observation regime is part of the model (`.cobound` 1.1,
/// card X1) and is applied by `co_lp::compile`. Results that record the provisional `hidden`
/// option of card E5 (removed by X1) are rejected: re-solve them from a model that declares the
/// regime. Use with [`verify_bound_result`].
pub fn lp_of_result(model: &co_model::Model, result: &BoundResult) -> Result<BoundsLp, CertError> {
    let hash =
        co_bounds::model_hash(model.document()).map_err(|e| CertError::Input(e.to_string()))?;
    if hash != result.provenance.model_hash {
        return Err(CertError::Input(format!(
            "the model hash {hash} differs from the bound result's {}",
            result.provenance.model_hash
        )));
    }
    // An embedded model (schema 1.4) must hash to the same provenance hash; this is the
    // verify-path counterpart of `BoundResult::validate` for callers holding the model
    // externally.
    if let Some(embedded) = &result.model {
        let embedded_hash =
            co_bounds::model_hash_value(embedded).map_err(|e| CertError::Input(e.to_string()))?;
        if embedded_hash != result.provenance.model_hash {
            return Err(CertError::Input(format!(
                "the embedded model hash {embedded_hash} differs from the bound result's {}",
                result.provenance.model_hash
            )));
        }
    }
    let o = result.provenance.options.clone().unwrap_or_default();
    let flag = |k: &str, default: bool| o.get(k).and_then(Value::as_bool).unwrap_or(default);
    let mut opts = co_lp::CompileOptions::default();
    opts.merge_columns = flag("merge_columns", opts.merge_columns);
    opts.relax_sides = flag("relax_sides", opts.relax_sides);
    if o.get("hidden")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
    {
        return Err(CertError::Input(
            "the bound result was solved with the provisional `hidden` option, which the observation regimes of .cobound 1.1 replaced; declare the unobserved variables with the `marginal` regime and solve again".into(),
        ));
    }
    let c = co_lp::compile(model, &opts).map_err(|e| {
        CertError::Input(format!(
            "the model does not compile: {}",
            e.diagnostics
                .iter()
                .map(|d| d.message.clone())
                .collect::<Vec<_>>()
                .join("; ")
        ))
    })?;
    BoundsLp::from_problem(c.problem())
}

/// What [`verify_bound_result`] checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VerifyReport {
    /// Terms (lower + upper).
    pub terms: usize,
    /// Validity certificates verified (at least one per term).
    pub validity: usize,
    /// Sharpness witnesses verified.
    pub sharpness: usize,
    /// Terms listed as attained nowhere (not certified).
    pub unattained: usize,
}

/// Re-check the certificates of a bound result exactly against the LP of its model (rebuilt
/// from the model by the caller, e.g. `BoundsLp::from_problem(compile(model).problem())`).
/// Every listed certificate must verify, and every term must have a validity certificate.
/// No LP is solved. Returns the problems found.
pub fn verify_bound_result(
    result: &BoundResult,
    lp: &BoundsLp,
) -> Result<VerifyReport, Vec<String>> {
    let Some(v) = &result.certificates else {
        return Err(vec!["the bound result has no certificates".into()]);
    };
    let c = Certificates::from_json(v, lp).map_err(|e| vec![e])?;
    let mut problems = Vec::new();
    // An embedded model (schema 1.4) must hash to the recorded provenance hash, so a
    // tampered embedded document fails verification even though the certificates check out.
    if let Some(embedded) = &result.model {
        match co_bounds::model_hash_value(embedded) {
            Ok(h) if h != result.provenance.model_hash => problems.push(format!(
                "embedded model hash {h} differs from provenance.model_hash {}",
                result.provenance.model_hash
            )),
            Ok(_) => {}
            Err(e) => problems.push(format!("embedded model: {e}")),
        }
    }
    let term = |side: Side, k: usize| -> Result<Vec<Q>, String> {
        let b = bound_of(result, side);
        let t = b
            .terms
            .get(k)
            .ok_or_else(|| format!("{} term {k} does not exist", side.as_str()))?;
        lp.dense_term(t)
    };
    let mut covered = std::collections::BTreeSet::new();
    for (i, cert) in c.validity.iter().enumerate() {
        match term(cert.side, cert.term).and_then(|t| verify_validity(lp, cert.side, &t, &cert.y)) {
            Ok(()) => {
                covered.insert((cert.side, cert.term));
            }
            Err(e) => problems.push(format!(
                "validity[{i}] ({} term {}): {e}",
                cert.side.as_str(),
                cert.term
            )),
        }
    }
    let n_terms = result.lower.terms.len() + result.upper.terms.len();
    for side in [Side::Lower, Side::Upper] {
        for k in 0..bound_of(result, side).terms.len() {
            if !covered.contains(&(side, k)) {
                problems.push(format!(
                    "{} term {k} has no verified validity certificate",
                    side.as_str()
                ));
            }
        }
    }
    for (i, w) in c.sharpness.iter().enumerate() {
        if let Err(e) = term(w.side, w.term).and_then(|t| verify_witness(lp, &t, &w.at, &w.q)) {
            problems.push(format!(
                "sharpness[{i}] ({} term {}): {e}",
                w.side.as_str(),
                w.term
            ));
        }
    }
    for (side, k) in &c.unattained {
        if bound_of(result, *side).terms.get(*k).is_none() {
            problems.push(format!(
                "unattained {} term {k} does not exist",
                side.as_str()
            ));
        }
    }
    if problems.is_empty() {
        Ok(VerifyReport {
            terms: n_terms,
            validity: c.validity.len(),
            sharpness: c.sharpness.len(),
            unattained: c.unattained.len(),
        })
    } else {
        Err(problems)
    }
}
