//! The bound result (`spec/bound-result.schema.json`, schema version 1.0.0) as Rust types with
//! serde in both directions, plus the normative checks JSON Schema cannot express
//! (`spec/README.md` §5): reduced rationals, observable keys equal to the identifier form of
//! their event/given, display forms, and every used symbol defined.

use std::collections::BTreeMap;
use std::fmt;

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::num::{self, Q};

/// Canonical ordering key for an affine term.
pub type TermSortKey<'a> = (Vec<(&'a str, &'a Q)>, Vec<(&'a str, &'a Q)>, &'a Q);
type TermComponents = (Rat, BTreeMap<String, Rat>, BTreeMap<String, Rat>);

/// The schema version this crate writes for affine (`max`/`min`) bound results.
pub const SCHEMA_VERSION: &str = "1.0.0";

/// Schema 1.1 adds average bounds and interventional observables.
pub const SCHEMA_VERSION_1_1: &str = "1.1.0";
/// Schema version for results containing an average bound.
pub const SCHEMA_VERSION_AVERAGE: &str = SCHEMA_VERSION_1_1;
/// The newest bound-result minor version this reader implements.
pub const SCHEMA_MINOR: u32 = 4;
/// Alias for the newest supported minor version.
pub const SUPPORTED_MINOR: u32 = SCHEMA_MINOR;
/// Bound-result version with parameter coefficients and a joint domain.
pub const SCHEMA_VERSION_1_2: &str = "1.2.0";
/// Bound-result version with the relaxation report (card X3).
pub const SCHEMA_VERSION_1_3: &str = "1.3.0";
/// Bound-result version with the embedded model (optional top-level `model`).
pub const SCHEMA_VERSION_1_4: &str = "1.4.0";

/// An exact rational that serialises as a canonical reduced string and only deserialises from
/// one (bound-result schema `rational`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Rat(pub Q);

impl Serialize for Rat {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&num::to_string(&self.0))
    }
}

impl<'de> Deserialize<'de> for Rat {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        num::parse_canonical(&s)
            .map(Rat)
            .map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for Rat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&num::to_string(&self.0))
    }
}

/// One affine term `constant + Σ coefficient · symbol` of a max/min.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Term {
    /// The constant.
    pub constant: Rat,
    /// Nonzero coefficients by observable symbol (sorted by symbol).
    pub coefficients: BTreeMap<String, Rat>,
    /// Nonzero coefficients by sensitivity parameter name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameter_coefficients: BTreeMap<String, Rat>,
    /// Optional label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Optional active-region information (card P3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<Value>,
}

impl Term {
    /// A term from a constant and coefficients (zero coefficients are dropped).
    pub fn new(constant: Q, coefficients: impl IntoIterator<Item = (String, Q)>) -> Term {
        Term {
            constant: Rat(constant),
            coefficients: coefficients
                .into_iter()
                .filter(|(_, c)| !num_traits::Zero::is_zero(c))
                .map(|(s, c)| (s, Rat(c)))
                .collect(),
            parameter_coefficients: BTreeMap::new(),
            label: None,
            active: None,
        }
    }

    /// The canonical sort key: coefficients in symbol order, then the constant.
    pub fn sort_key(&self) -> TermSortKey<'_> {
        (
            self.coefficients
                .iter()
                .map(|(s, c)| (s.as_str(), &c.0))
                .collect(),
            self.parameter_coefficients
                .iter()
                .map(|(s, c)| (s.as_str(), &c.0))
                .collect(),
            &self.constant.0,
        )
    }

    /// Value at `p` (exact). Errors name the first symbol without a value.
    pub fn eval(&self, p: &dyn Fn(&str) -> Option<Q>) -> Result<Q, String> {
        if !self.parameter_coefficients.is_empty() {
            return Err("parameter values required; use evaluate_with_parameters".into());
        }
        let mut v = self.constant.0.clone();
        for (s, c) in &self.coefficients {
            let x = p(s).ok_or_else(|| format!("no value for observable {s}"))?;
            v += &c.0 * x;
        }
        Ok(v)
    }

    /// Plain-text form with identifier symbols, e.g. `1 - p_X_0_Y_1__Z_0 + 2*p_X_1_Y_0__Z_1`.
    pub fn to_text(&self, name: &dyn Fn(&str) -> String) -> String {
        let mut out = String::new();
        let c = &self.constant.0;
        if !num_traits::Zero::is_zero(c)
            || (self.coefficients.is_empty() && self.parameter_coefficients.is_empty())
        {
            out.push_str(&num::to_string(c));
        }
        for (s, k) in self
            .coefficients
            .iter()
            .chain(self.parameter_coefficients.iter())
        {
            let neg = num_traits::Signed::is_negative(&k.0);
            let a = num_traits::Signed::abs(&k.0);
            let body = if num_traits::One::is_one(&a) {
                name(s)
            } else {
                format!("{}*{}", num::to_string(&a), name(s))
            };
            if out.is_empty() {
                if neg {
                    out.push('-');
                }
            } else {
                out.push_str(if neg { " - " } else { " + " });
            }
            out.push_str(&body);
        }
        out
    }
}

/// `max` (lower bounds) or `min` (upper bounds).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BoundKind {
    /// The bound is the maximum of the terms.
    Max,
    /// The bound is the minimum of the terms.
    Min,
}

/// A bound: the maximum or minimum of finitely many affine terms.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bound {
    /// `max` or `min`.
    pub kind: BoundKind,
    /// The terms (at least one).
    pub terms: Vec<Term>,
}

/// The value of a bound at a point, with the active terms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundValue {
    /// The bound.
    pub value: Q,
    /// Indices of the terms attaining it (ascending; ties all listed).
    pub active: Vec<usize>,
}

impl Bound {
    /// Canonical normalization: drop zero coefficients (already enforced), sort the terms by
    /// [`Term::sort_key`], remove duplicates. Labels and active regions are kept with their
    /// term; of duplicates the first is kept.
    pub fn normalize(&mut self) {
        self.terms.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
        self.terms.dedup_by(|a, b| {
            a.constant == b.constant
                && a.coefficients == b.coefficients
                && a.parameter_coefficients == b.parameter_coefficients
        });
    }

    /// A normalized copy.
    pub fn normalized(&self) -> Bound {
        let mut b = self.clone();
        b.normalize();
        b
    }

    /// True if the two bounds have the same kind and the same term sets after normalization.
    pub fn same_as(&self, other: &Bound) -> bool {
        let strip = |b: &Bound| -> Vec<TermComponents> {
            b.normalized()
                .terms
                .into_iter()
                .map(|t| (t.constant, t.coefficients, t.parameter_coefficients))
                .collect()
        };
        self.kind == other.kind && strip(self) == strip(other)
    }

    /// Exact value at `p`: the max (or min) of the terms, with the active terms.
    pub fn eval(&self, p: &dyn Fn(&str) -> Option<Q>) -> Result<BoundValue, String> {
        let mut best: Option<Q> = None;
        let mut active = Vec::new();
        for (i, t) in self.terms.iter().enumerate() {
            let v = t.eval(p)?;
            let better = match &best {
                None => true,
                Some(b) => match self.kind {
                    BoundKind::Max => v > *b,
                    BoundKind::Min => v < *b,
                },
            };
            if better {
                best = Some(v);
                active = vec![i];
            } else if best.as_ref() == Some(&v) {
                active.push(i);
            }
        }
        best.map(|value| BoundValue { value, active })
            .ok_or_else(|| "the bound has no terms".to_string())
    }

    /// Floating-point value at `p` (no exact arithmetic; for vectorised use).
    pub fn eval_f64(&self, p: &dyn Fn(&str) -> Option<f64>) -> Result<(f64, usize), String> {
        let mut best: Option<(f64, usize)> = None;
        for (i, t) in self.terms.iter().enumerate() {
            if !t.parameter_coefficients.is_empty() {
                return Err("parameter values required; use evaluate_with_parameters".into());
            }
            let mut v = num::to_f64(&t.constant.0);
            for (s, c) in &t.coefficients {
                v += num::to_f64(&c.0)
                    * p(s).ok_or_else(|| format!("no value for observable {s}"))?;
            }
            let better = match best {
                None => true,
                Some((b, _)) => match self.kind {
                    BoundKind::Max => v > b,
                    BoundKind::Min => v < b,
                },
            };
            if better {
                best = Some((v, i));
            }
        }
        best.ok_or_else(|| "the bound has no terms".to_string())
    }

    /// Every symbol used by a term.
    pub fn symbols(&self) -> impl Iterator<Item = &str> {
        self.terms
            .iter()
            .flat_map(|t| t.coefficients.keys().map(String::as_str))
    }
}

/// One stratum `S = level` of a covariate-averaged bound: `weight · bound`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stratum {
    /// The covariate level `s`.
    pub level: u32,
    /// The observable symbol of the weight `p(S = s)` (its event is `{S: s}`).
    pub weight: String,
    /// The conditional bound `L_s`, over observables whose `given` contains `S = s`.
    pub bound: BoundExpr,
}

/// A covariate-averaged bound `Σ_s p(S = s) · L_s(p(· | S = s))` over a discrete covariate
/// (bound kind `average`, schema 1.1; Jonzon et al. 2025, card V1).
///
/// The value is exact but not affine in the observables: the weights multiply bounds over
/// conditional observables. A stratum whose weight is zero contributes zero and its bound is
/// not evaluated ("`P_S`-almost every `s`", Lean `CausalOptim.Covariates`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Average {
    /// The covariate `S`.
    pub covariate: String,
    /// One stratum per level of `S` (distinct levels, ascending).
    pub strata: Vec<Stratum>,
}

/// A bound of any kind: affine (`max`/`min`) or covariate-averaged (`average`). The
/// bound-result schema discriminates the variants by `kind`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoundExpr {
    /// `max` or `min` of affine terms.
    Affine(Bound),
    /// `average` over the strata of a covariate.
    Average(Average),
}

#[derive(Serialize)]
struct AverageOut<'a> {
    kind: &'static str,
    covariate: &'a str,
    strata: &'a [Stratum],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AverageIn {
    #[allow(dead_code)]
    kind: String,
    covariate: String,
    strata: Vec<Stratum>,
}

impl Serialize for BoundExpr {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            BoundExpr::Affine(b) => b.serialize(s),
            BoundExpr::Average(a) => AverageOut {
                kind: "average",
                covariate: &a.covariate,
                strata: &a.strata,
            }
            .serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for BoundExpr {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let v = Value::deserialize(d)?;
        let kind = v
            .get("kind")
            .and_then(Value::as_str)
            .ok_or_else(|| D::Error::custom("a bound needs a string \"kind\""))?
            .to_string();
        match kind.as_str() {
            "max" | "min" => serde_json::from_value(v)
                .map(BoundExpr::Affine)
                .map_err(D::Error::custom),
            "average" => {
                let a: AverageIn = serde_json::from_value(v).map_err(D::Error::custom)?;
                Ok(BoundExpr::Average(Average {
                    covariate: a.covariate,
                    strata: a.strata,
                }))
            }
            other => Err(D::Error::custom(format!(
                "unknown bound kind {other:?} (this reader implements \"max\", \"min\" and \"average\"; upgrade causaloptim2)"
            ))),
        }
    }
}

/// The value of a [`BoundExpr`] at a point, with what attains it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExprValue {
    /// The value.
    pub value: Q,
    /// Active terms (affine) or the per-stratum values (average).
    pub detail: ValueDetail,
}

/// What attains the value of a [`BoundExpr`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueDetail {
    /// Indices of the active terms of an affine bound (ascending; ties all listed).
    Affine(Vec<usize>),
    /// One entry per stratum of an averaged bound.
    Average(Vec<StratumValue>),
}

/// The value of one stratum of an averaged bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StratumValue {
    /// The covariate level.
    pub level: u32,
    /// `p(S = level)`.
    pub weight: Q,
    /// The conditional bound's value; `None` when the weight is zero (not evaluated).
    pub value: Option<Box<ExprValue>>,
}

impl ExprValue {
    /// The first active term of an affine bound.
    pub fn first_active(&self) -> Option<usize> {
        match &self.detail {
            ValueDetail::Affine(a) => a.first().copied(),
            ValueDetail::Average(_) => None,
        }
    }

    /// JSON form: `value` plus `active` (affine) or `strata` (average).
    pub fn to_json(&self, exact: bool) -> Value {
        let n = |q: &Q| {
            if exact {
                Value::String(num::to_string(q))
            } else {
                serde_json::json!(num::to_f64(q))
            }
        };
        match &self.detail {
            ValueDetail::Affine(a) => serde_json::json!({"value": n(&self.value), "active": a}),
            ValueDetail::Average(st) => serde_json::json!({
                "value": n(&self.value),
                "strata": st.iter().map(|s| serde_json::json!({
                    "level": s.level,
                    "weight": n(&s.weight),
                    "bound": s.value.as_ref().map(|v| v.to_json(exact)),
                })).collect::<Vec<_>>(),
            }),
        }
    }
}

impl BoundExpr {
    /// The affine bound, if this is one.
    pub fn as_affine(&self) -> Option<&Bound> {
        match self {
            BoundExpr::Affine(b) => Some(b),
            BoundExpr::Average(_) => None,
        }
    }

    /// True if an `average` node occurs anywhere.
    pub fn has_average(&self) -> bool {
        matches!(self, BoundExpr::Average(_))
    }

    /// Number of affine terms, summed over all strata.
    pub fn n_terms(&self) -> usize {
        match self {
            BoundExpr::Affine(b) => b.terms.len(),
            BoundExpr::Average(a) => a.strata.iter().map(|s| s.bound.n_terms()).sum(),
        }
    }

    /// Exact value at `p`. A stratum with weight zero is skipped (its conditional observables
    /// need not be defined).
    pub fn eval(&self, p: &dyn Fn(&str) -> Option<Q>) -> Result<ExprValue, String> {
        match self {
            BoundExpr::Affine(b) => {
                let v = b.eval(p)?;
                Ok(ExprValue {
                    value: v.value,
                    detail: ValueDetail::Affine(v.active),
                })
            }
            BoundExpr::Average(a) => {
                let mut total = num::zero();
                let mut strata = Vec::with_capacity(a.strata.len());
                for s in &a.strata {
                    let w = p(&s.weight)
                        .ok_or_else(|| format!("no value for observable {}", s.weight))?;
                    let value = if num_traits::Zero::is_zero(&w) {
                        None
                    } else {
                        let v = s.bound.eval(p)?;
                        total += &w * &v.value;
                        Some(Box::new(v))
                    };
                    strata.push(StratumValue {
                        level: s.level,
                        weight: w,
                        value,
                    });
                }
                Ok(ExprValue {
                    value: total,
                    detail: ValueDetail::Average(strata),
                })
            }
        }
    }

    /// Floating-point value at `p` (strata with weight zero skipped).
    pub fn eval_f64(&self, p: &dyn Fn(&str) -> Option<f64>) -> Result<f64, String> {
        match self {
            BoundExpr::Affine(b) => b.eval_f64(p).map(|(v, _)| v),
            BoundExpr::Average(a) => {
                let mut total = 0.0;
                for s in &a.strata {
                    let w = p(&s.weight)
                        .ok_or_else(|| format!("no value for observable {}", s.weight))?;
                    if w != 0.0 {
                        total += w * s.bound.eval_f64(p)?;
                    }
                }
                Ok(total)
            }
        }
    }

    /// Every symbol used (term coefficients and weights).
    pub fn symbols(&self) -> Vec<&str> {
        match self {
            BoundExpr::Affine(b) => b.symbols().collect(),
            BoundExpr::Average(a) => a
                .strata
                .iter()
                .flat_map(|s| std::iter::once(s.weight.as_str()).chain(s.bound.symbols()))
                .collect(),
        }
    }

    /// Normalize every affine bound ([`Bound::normalize`]).
    pub fn normalize(&mut self) {
        match self {
            BoundExpr::Affine(b) => b.normalize(),
            BoundExpr::Average(a) => a.strata.iter_mut().for_each(|s| s.bound.normalize()),
        }
    }
}

/// A bound node of a [`BoundResult`]: the affine [`Bound`] (schema 1.0) or any
/// [`BoundExpr`] (schema 1.1). Implemented for exactly these two types.
pub trait BoundNode {
    /// The problems of this node as the `name` bound (`lower` expects `max` leaves, `upper`
    /// `min` leaves), given the observable dictionary.
    fn node_problems(&self, name: &str, leaf: BoundKind, dict: &ObservableDict) -> Vec<String>;
    /// Every symbol used.
    fn node_symbols(&self) -> Vec<&str>;
    /// True if the node contains an `average`.
    fn node_has_average(&self) -> bool;
    /// True if any affine leaf term (including inside `average` strata) has parameter
    /// coefficients.
    fn node_has_parameters(&self) -> bool;
    /// Check every parameter coefficient of every affine leaf term (including inside
    /// `average` strata) against the declared `parameters`, appending problems for
    /// undefined parameters and zero coefficients.
    fn node_parameter_problems(
        &self,
        parameters: &BTreeMap<String, ParameterRange>,
        out: &mut Vec<String>,
    );
}

fn affine_problems(name: &str, b: &Bound, leaf: BoundKind) -> Vec<String> {
    let mut out = Vec::new();
    if b.kind != leaf {
        out.push(match leaf {
            BoundKind::Max => format!("{name} bound must have kind \"max\""),
            BoundKind::Min => format!("{name} bound must have kind \"min\""),
        });
    }
    if b.terms.is_empty() {
        out.push(format!("{name} bound has no terms"));
    }
    for (i, t) in b.terms.iter().enumerate() {
        for (s, c) in &t.coefficients {
            if num_traits::Zero::is_zero(&c.0) {
                out.push(format!("{name} term {i}: zero coefficient for {s}"));
            }
        }
    }
    out
}

impl BoundNode for Bound {
    fn node_problems(&self, name: &str, leaf: BoundKind, _dict: &ObservableDict) -> Vec<String> {
        affine_problems(name, self, leaf)
    }
    fn node_symbols(&self) -> Vec<&str> {
        self.symbols().collect()
    }
    fn node_has_average(&self) -> bool {
        false
    }
    fn node_has_parameters(&self) -> bool {
        self.terms
            .iter()
            .any(|t| !t.parameter_coefficients.is_empty())
    }
    fn node_parameter_problems(
        &self,
        parameters: &BTreeMap<String, ParameterRange>,
        out: &mut Vec<String>,
    ) {
        for t in &self.terms {
            for (name, c) in &t.parameter_coefficients {
                if !parameters.contains_key(name) {
                    out.push(format!("undefined parameter {name}"));
                }
                if num_traits::Zero::is_zero(&c.0) {
                    out.push(format!("zero parameter coefficient {name}"));
                }
            }
        }
    }
}

fn expr_problems(
    name: &str,
    e: &BoundExpr,
    leaf: BoundKind,
    dict: &ObservableDict,
    context: &BTreeMap<String, u32>,
    in_average: bool,
    out: &mut Vec<String>,
) {
    match e {
        BoundExpr::Affine(b) => {
            out.extend(affine_problems(name, b, leaf));
            if in_average {
                // No runtime evaluator handles parameters under an `average`: `eval` on a
                // stratum with a zero weight is skipped, so a parameter term there would be
                // silently ignored, and `evaluate_any` takes no parameter values. Reject
                // rather than validate a document no code path can evaluate.
                for (i, t) in b.terms.iter().enumerate() {
                    if !t.parameter_coefficients.is_empty() {
                        let keys: Vec<&str> = t
                            .parameter_coefficients
                            .keys()
                            .map(String::as_str)
                            .collect();
                        out.push(format!(
                            "{name} term {i}: parameter coefficients {keys:?} are not supported inside an average stratum (no runtime support for nested parameters)"
                        ));
                    }
                }
            }
            for s in b.symbols() {
                if let Some(o) = dict.get(s) {
                    for (v, l) in context {
                        if o.given.get(v) != Some(l) {
                            out.push(format!(
                                "{name}: observable {s} is not conditioned on {v} = {l} (required inside that stratum)"
                            ));
                        }
                    }
                }
            }
        }
        BoundExpr::Average(a) => {
            if !valid_name(&a.covariate) {
                out.push(format!("{name}: invalid covariate name {:?}", a.covariate));
            }
            if context.contains_key(&a.covariate) {
                out.push(format!(
                    "{name}: nested average over {} inside a stratum of {}",
                    a.covariate, a.covariate
                ));
            }
            if a.strata.is_empty() {
                out.push(format!(
                    "{name}: average over {} has no strata",
                    a.covariate
                ));
            }
            let mut levels: Vec<u32> = a.strata.iter().map(|s| s.level).collect();
            levels.sort_unstable();
            levels.dedup();
            if levels.len() != a.strata.len() {
                out.push(format!(
                    "{name}: average over {} lists a level twice",
                    a.covariate
                ));
            }
            for s in &a.strata {
                let here = format!("{name}[{}={}]", a.covariate, s.level);
                match dict.get(&s.weight) {
                    None => {} // reported as an undefined symbol
                    Some(o) => {
                        let want: BTreeMap<String, u32> =
                            [(a.covariate.clone(), s.level)].into_iter().collect();
                        if o.event != want || o.given != *context {
                            out.push(format!(
                                "{here}: weight {} is not p({} = {}{})",
                                s.weight,
                                a.covariate,
                                s.level,
                                if context.is_empty() {
                                    String::new()
                                } else {
                                    format!(
                                        " | {}",
                                        context
                                            .iter()
                                            .map(|(v, l)| format!("{v} = {l}"))
                                            .collect::<Vec<_>>()
                                            .join(", ")
                                    )
                                }
                            ));
                        }
                    }
                }
                let mut inner = context.clone();
                inner.insert(a.covariate.clone(), s.level);
                expr_problems(&here, &s.bound, leaf, dict, &inner, true, out);
            }
        }
    }
}

impl BoundNode for BoundExpr {
    fn node_problems(&self, name: &str, leaf: BoundKind, dict: &ObservableDict) -> Vec<String> {
        let mut out = Vec::new();
        expr_problems(name, self, leaf, dict, &BTreeMap::new(), false, &mut out);
        out
    }
    fn node_symbols(&self) -> Vec<&str> {
        self.symbols()
    }
    fn node_has_average(&self) -> bool {
        self.has_average()
    }
    fn node_has_parameters(&self) -> bool {
        match self {
            BoundExpr::Affine(b) => b.node_has_parameters(),
            BoundExpr::Average(a) => a.strata.iter().any(|s| s.bound.node_has_parameters()),
        }
    }
    fn node_parameter_problems(
        &self,
        parameters: &BTreeMap<String, ParameterRange>,
        out: &mut Vec<String>,
    ) {
        match self {
            BoundExpr::Affine(b) => b.node_parameter_problems(parameters, out),
            BoundExpr::Average(a) => {
                for s in &a.strata {
                    s.bound.node_parameter_problems(parameters, out);
                }
            }
        }
    }
}

/// One entry of the observable dictionary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observable {
    /// Event: variable → level.
    pub event: BTreeMap<String, u32>,
    /// Conditioning set: variable → level.
    pub given: BTreeMap<String, u32>,
    /// Intervention of an experimental arm (schema 1.1): variable → level; empty for
    /// observational data.
    #[serde(rename = "do", default, skip_serializing_if = "BTreeMap::is_empty")]
    pub intervention: BTreeMap<String, u32>,
    /// Display form, e.g. `p[X=1,Y=0|Z=1]` or `p[Y=1|do(X=1)]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
}

impl Observable {
    /// The identifier form `p_X_1_Y_0__Z_1` (or `p_Y_1__do_X_1`) of the event, given and
    /// intervention (`spec/observable-naming.md`).
    pub fn symbol(&self) -> String {
        let items = |m: &BTreeMap<String, u32>| {
            m.iter()
                .map(|(n, l)| format!("{n}_{l}"))
                .collect::<Vec<_>>()
                .join("_")
        };
        let mut s = format!("p_{}", items(&self.event));
        if !self.given.is_empty() {
            s.push_str("__");
            s.push_str(&items(&self.given));
        }
        if !self.intervention.is_empty() {
            s.push_str("__do_");
            s.push_str(&items(&self.intervention));
        }
        s
    }

    /// The display form `p[X=1,Y=0|Z=1]`.
    pub fn display_form(&self) -> String {
        let items = |m: &BTreeMap<String, u32>| {
            m.iter()
                .map(|(n, l)| format!("{n}={l}"))
                .collect::<Vec<_>>()
                .join(",")
        };
        let mut s = format!("p[{}", items(&self.event));
        if !self.given.is_empty() || !self.intervention.is_empty() {
            s.push('|');
            s.push_str(&items(&self.given));
            if !self.intervention.is_empty() {
                if !self.given.is_empty() {
                    s.push(',');
                }
                s.push_str("do(");
                s.push_str(&items(&self.intervention));
                s.push(')');
            }
        }
        s.push(']');
        s
    }
}

/// The observable dictionary: symbol → observable, in the engine's parameter order (kept on
/// a round trip).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObservableDict(pub Vec<(String, Observable)>);

impl ObservableDict {
    /// Look up a symbol.
    pub fn get(&self, symbol: &str) -> Option<&Observable> {
        self.0.iter().find(|(s, _)| s == symbol).map(|(_, o)| o)
    }

    /// Resolve a user key (identifier or display form) to the identifier form.
    pub fn resolve(&self, key: &str) -> Option<&str> {
        let k = key.trim();
        self.0
            .iter()
            .find(|(s, o)| {
                s == k || o.display.as_deref() == Some(k) || o.display_form() == k.replace(' ', "")
            })
            .map(|(s, _)| s.as_str())
    }

    /// The symbols in order.
    pub fn symbols(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(s, _)| s.as_str())
    }
}

impl Serialize for ObservableDict {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            m.serialize_entry(k, v)?;
        }
        m.end()
    }
}

impl<'de> Deserialize<'de> for ObservableDict {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = ObservableDict;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object mapping observable symbols to observables")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<ObservableDict, A::Error> {
                let mut out: Vec<(String, Observable)> = Vec::new();
                while let Some((k, v)) = a.next_entry::<String, Observable>()? {
                    if out.iter().any(|(s, _)| *s == k) {
                        return Err(serde::de::Error::custom(format!(
                            "duplicate observable {k}"
                        )));
                    }
                    out.push((k, v));
                }
                Ok(ObservableDict(out))
            }
        }
        d.deserialize_map(V)
    }
}

/// Relation of an observable constraint: `constant + Σ coefficient · symbol RELATION 0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Relation {
    /// `≥ 0`.
    #[serde(rename = ">=")]
    Ge,
    /// `= 0`.
    #[serde(rename = "==")]
    Eq,
}

/// A testable implication of the model on the observables.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservableConstraint {
    /// `>=` or `==` (against 0).
    pub relation: Relation,
    /// The constant.
    pub constant: Rat,
    /// Nonzero coefficients by symbol.
    pub coefficients: BTreeMap<String, Rat>,
}

impl ObservableConstraint {
    /// Exact check at `p`.
    pub fn holds(&self, p: &dyn Fn(&str) -> Option<Q>) -> Result<bool, String> {
        let t = Term {
            constant: self.constant.clone(),
            coefficients: self.coefficients.clone(),
            parameter_coefficients: BTreeMap::new(),
            label: None,
            active: None,
        };
        let v = t.eval(p)?;
        Ok(match self.relation {
            Relation::Ge => !num_traits::Signed::is_negative(&v),
            Relation::Eq => num_traits::Zero::is_zero(&v),
        })
    }
}

/// The sharpness label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SharpnessLabel {
    /// Prop. 4 applies to the drawn model.
    Sharp,
    /// The engine solved a relaxation (Corollary 2).
    ValidNotGuaranteedSharp,
}

/// One reason behind the sharpness label.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharpnessReason {
    /// Machine code (`conditions_hold`, `only_r_holds`, `r_confounding_added`, …).
    pub code: String,
    /// Explanation.
    pub message: String,
    /// Lean name or paper reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theorem: Option<String>,
    /// Free-form details.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

/// Guarantee label with reasons.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sharpness {
    /// The label.
    pub label: SharpnessLabel,
    /// At least one reason.
    pub reasons: Vec<SharpnessReason>,
}

/// The partition of `model_used`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sides {
    /// Conditioning side.
    pub left: Vec<String>,
    /// Outcome side.
    pub right: Vec<String>,
}

/// One entry of `latent_sets_added`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddedLatent {
    /// `left` or `right`.
    pub side: String,
    /// Members (at least two).
    pub members: Vec<String>,
}

/// Summary of the model actually used.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelUsed {
    /// The side assignment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sides: Option<Sides>,
    /// Latent sets after the per-side merge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latent_sets_used: Option<Vec<Vec<String>>>,
    /// Confounding imposed by the merge that the drawn model did not assert.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latent_sets_added: Option<Vec<AddedLatent>>,
    /// |q| after pruning and merging.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n_response_types: Option<u64>,
    /// |p|.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n_observables: Option<u64>,
}

/// One assumption of the drawn model that the merged model drops (`relaxation`, schema 1.3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DroppedAssumption {
    /// `left` or `right`.
    pub side: String,
    /// `no_common_cause` or `independent_latents`.
    pub kind: String,
    /// The variables involved, sorted.
    pub variables: Vec<String>,
    /// For `independent_latents`: the merged drawn latent sets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub latent_sets: Vec<Vec<String>>,
    /// The assumption in words.
    pub statement: String,
}

/// The relaxation report (schema 1.3, card X3): what the engine relaxed relative to the drawn
/// model and the resulting label. Present only when something was relaxed (confounding added on
/// either side by the merge of Conditions 3–4, or the right side enlarged).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relaxation {
    /// Equal to `sharpness.label`.
    pub label: SharpnessLabel,
    /// The label as display text: "sharp (Prop. 4)" or "valid; sharpness not guaranteed
    /// (Corollary 2)".
    pub summary: String,
    /// `automatic`, `override` or `enlarged`.
    pub side_origin: String,
    /// The smallest admissible right side, when the engine enlarged it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automatic_right: Option<Vec<String>>,
    /// Variables moved to the right side beyond the smallest admissible one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enlarged_by: Vec<String>,
    /// Confounding imposed by the merge that the drawn model does not assert.
    pub added_confounding: Vec<AddedLatent>,
    /// Assumptions of the drawn model the merged model does not use.
    pub dropped_assumptions: Vec<DroppedAssumption>,
    /// Why the label is what it is (decided by the right side only).
    pub reasons: Vec<SharpnessReason>,
    /// Relaxations that do not affect the label.
    #[serde(default)]
    pub notes: Vec<SharpnessReason>,
}

/// Display text of a label.
pub fn label_text(label: SharpnessLabel) -> &'static str {
    match label {
        SharpnessLabel::Sharp => "sharp (Prop. 4)",
        SharpnessLabel::ValidNotGuaranteedSharp => "valid; sharpness not guaranteed (Corollary 2)",
    }
}

impl Relaxation {
    fn problems(&self, sharpness: &Sharpness, out: &mut Vec<String>) {
        if self.label != sharpness.label {
            out.push("relaxation.label differs from sharpness.label".into());
        }
        if self.summary != label_text(self.label) {
            out.push(format!(
                "relaxation.summary {:?} is not the display text of its label ({:?})",
                self.summary,
                label_text(self.label)
            ));
        }
        if !["automatic", "override", "enlarged"].contains(&self.side_origin.as_str()) {
            out.push(format!(
                "relaxation.side_origin {:?} is not automatic, override or enlarged",
                self.side_origin
            ));
        }
        if self.added_confounding.is_empty() && self.enlarged_by.is_empty() {
            out.push(
                "relaxation is present but relaxes nothing (no added confounding, no enlargement)"
                    .into(),
            );
        }
        let r_added = self.added_confounding.iter().any(|a| a.side == "right");
        let expected = if r_added {
            SharpnessLabel::ValidNotGuaranteedSharp
        } else {
            SharpnessLabel::Sharp
        };
        if self.label != expected {
            out.push(
                "relaxation.label must be valid_not_guaranteed_sharp exactly when right-side confounding is added (Corollary 2)"
                    .into(),
            );
        }
        for a in &self.added_confounding {
            if a.side != "left" && a.side != "right" {
                out.push(format!("relaxation: invalid side {:?}", a.side));
            }
            if a.members.len() < 2 {
                out.push("relaxation: added confounding needs at least two members".into());
            }
        }
        for d in &self.dropped_assumptions {
            if d.side != "left" && d.side != "right" {
                out.push(format!("relaxation: invalid side {:?}", d.side));
            }
            match d.kind.as_str() {
                "no_common_cause" if d.variables.len() == 2 && d.latent_sets.is_empty() => {}
                "independent_latents" if d.latent_sets.len() >= 2 => {}
                k => out.push(format!(
                    "relaxation: dropped assumption of kind {k:?} is malformed"
                )),
            }
        }
        if self.reasons.is_empty() {
            out.push("relaxation.reasons is empty".into());
        }
    }
}

/// Provenance of a result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    /// Producing software (`causaloptim2`).
    pub engine: String,
    /// Its version.
    pub engine_version: String,
    /// `sha256:` + hex SHA-256 of the canonical model JSON.
    pub model_hash: String,
    /// Vertex-enumeration backend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    /// Options that affect the output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Map<String, Value>>,
    /// Creation time (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    /// Free text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A parameter's declared closed rational range.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterRange {
    pub lower: Rat,
    pub upper: Rat,
}

/// A joint affine feasibility condition, relative to zero.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JointConstraint {
    pub relation: Relation,
    pub constant: Rat,
    pub coefficients: BTreeMap<String, Rat>,
    pub parameter_coefficients: BTreeMap<String, Rat>,
}

/// A bound result (`spec/bound-result.schema.json`).
///
/// `B` is the type of the two bounds: the affine [`Bound`] for results of `solve` (schema
/// 1.0, the default), or [`BoundExpr`] for results that may contain covariate-averaged
/// bounds ([`AnyBoundResult`], schema 1.1). Schema 1.4 adds the optional top-level
/// [`model`](BoundResult::model): the full `.cobound` document the bounds were solved
/// from, as JSON (including `metadata`/`layout`); when present, its canonical hash
/// ([`crate::hash::model_hash_value`]) must equal `provenance.model_hash`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundResult<B = Bound> {
    /// Optional pointer to the schema.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// `1.m.p`.
    pub schema_version: String,
    /// The query as written.
    pub query: String,
    /// The query in expanded form (parent-normal form).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_expanded: Option<String>,
    /// The constraints as written.
    #[serde(default)]
    pub constraints: Vec<String>,
    /// Lower bound (kind `max`, or an `average` of `max` bounds).
    pub lower: B,
    /// Upper bound (kind `min`, or an `average` of `min` bounds).
    pub upper: B,
    /// The observable dictionary.
    pub observables: ObservableDict,
    /// Testable implications (standard probability constraints omitted).
    #[serde(default)]
    pub observable_constraints: Vec<ObservableConstraint>,
    /// Declared parameters (schema 1.2).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, ParameterRange>,
    /// Complete feasibility domain over observables and parameters (schema 1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joint_domain: Option<Vec<JointConstraint>>,
    /// Guarantee label.
    pub sharpness: Sharpness,
    /// The model actually used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_used: Option<ModelUsed>,
    /// The relaxation report (schema 1.3, card X3); present only when something was relaxed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relaxation: Option<Relaxation>,
    /// The full `.cobound` document the bounds were solved from, as JSON (schema 1.4,
    /// including `metadata`/`layout`). Optional; when present, its canonical hash
    /// ([`crate::hash::model_hash_value`]) must equal `provenance.model_hash`. Writers set
    /// this by embedding a model explicitly ([`BoundResult::embed_model`]); core `solve`
    /// never does so automatically.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<Value>,
    /// Certificates (provisional, card C1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificates: Option<Value>,
    /// Provenance.
    pub provenance: Provenance,
    /// Namespaced extensions (`x-…`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extensions: Option<Map<String, Value>>,
}

/// Why a bound-result document was rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError {
    /// The problems found.
    pub problems: Vec<String>,
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid bound result: {}", self.problems.join("; "))
    }
}

impl std::error::Error for ReadError {}

fn valid_name(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(ch) if ch.is_ascii_alphabetic())
        && c.all(|ch| ch.is_ascii_alphanumeric())
}

/// The model hash pattern `sha256:[0-9a-f]{64}`.
pub fn valid_model_hash(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|h| {
        h.len() == 64
            && h.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// A bound result whose bounds may be covariate-averaged (schema 1.1, kind `average`).
pub type AnyBoundResult = BoundResult<BoundExpr>;

fn version_problems(version: &str, has_average: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut parts = version.split('.');
    let (ma, mi, pa) = (parts.next(), parts.next(), parts.next());
    let num_ok = |p: Option<&str>| {
        p.is_some_and(|x| {
            !x.is_empty()
                && x.bytes().all(|b| b.is_ascii_digit())
                && (x == "0" || !x.starts_with('0'))
        })
    };
    if parts.next().is_some() || !num_ok(ma) || !num_ok(mi) || !num_ok(pa) {
        out.push(format!("schema_version {version:?} is not a version 1.m.p"));
    } else if ma != Some("1") {
        out.push(format!(
            "schema_version {version} has an unsupported major version (this reader implements 1.{SCHEMA_MINOR})"
        ));
    } else {
        let minor: u64 = mi.and_then(|m| m.parse().ok()).unwrap_or(u64::MAX);
        if minor > u64::from(SCHEMA_MINOR) {
            out.push(format!(
                "schema_version {version} is newer than this reader (1.{SCHEMA_MINOR}); upgrade causaloptim2"
            ));
        } else if has_average && minor < 1 {
            out.push(format!(
                "schema_version {version}: bound kind \"average\" needs schema version 1.1 or later"
            ));
        }
    }
    out
}

impl<B: BoundNode + Serialize> BoundResult<B> {
    /// Serialize as pretty JSON (2-space indent, trailing newline).
    pub fn to_json_pretty(&self) -> String {
        let mut s = serde_json::to_string_pretty(self).expect("bound results serialize");
        s.push('\n');
        s
    }

    /// Validate and embed the full `.cobound` document `model` (including metadata/layout).
    /// Its canonical hash must already match the result's provenance; embedding never
    /// changes the provenance or reassigns bounds to a different model. On error the
    /// result is unchanged.
    pub fn embed_model(&mut self, model: Value) -> Result<(), crate::hash::HashError> {
        let hash = crate::hash::model_hash_value(&model)?;
        if hash != self.provenance.model_hash {
            return Err(crate::hash::HashError(format!(
                "embedded model hash {hash} differs from provenance.model_hash {}",
                self.provenance.model_hash
            )));
        }
        self.model = Some(model);
        self.schema_version = SCHEMA_VERSION_1_4.to_string();
        Ok(())
    }

    /// [`BoundResult::embed_model`] for a parsed `.cobound` document.
    pub fn embed_cobound(
        &mut self,
        doc: &co_model::CoboundFile,
    ) -> Result<(), crate::hash::HashError> {
        let model = serde_json::to_value(doc)
            .map_err(|e| crate::hash::HashError(format!("the model does not serialise: {e}")))?;
        self.embed_model(model)
    }

    /// The normative checks beyond the serde shape. Returns the problems (empty if valid).
    pub fn validate(&self) -> Vec<String> {
        let mut out = version_problems(
            &self.schema_version,
            self.lower.node_has_average() || self.upper.node_has_average(),
        );
        if self.schema_version.split('.').nth(1) == Some("0")
            && self
                .observables
                .0
                .iter()
                .any(|(_, o)| !o.intervention.is_empty())
        {
            out.push(format!(
                "schema_version {} has no interventional observables (`do` needs 1.1)",
                self.schema_version
            ));
        }
        out.extend(
            self.lower
                .node_problems("lower", BoundKind::Max, &self.observables),
        );
        out.extend(
            self.upper
                .node_problems("upper", BoundKind::Min, &self.observables),
        );

        // Parameter fields (schema 1.2, card X2), for either bound representation.
        // `node_problems` above already covers the leaf-kind, non-empty-terms and
        // zero-observable-coefficient checks for affine and averaged bounds alike.
        let is_v12 = self
            .schema_version
            .split('.')
            .nth(1)
            .and_then(|m| m.parse::<u32>().ok())
            .is_some_and(|m| m >= 2);
        let has_params = self.lower.node_has_parameters() || self.upper.node_has_parameters();
        let has_param_fields =
            has_params || !self.parameters.is_empty() || self.joint_domain.is_some();
        if !is_v12 && has_param_fields {
            out.push("parameter fields require schema 1.2".into());
        }
        // Mixing is unsupported: no producer emits it, `evaluate_any` takes no parameter
        // values and would silently ignore `joint_domain`, and a zero-weight stratum would
        // skip its (parameter-carrying) bound entirely. Reject instead of validating a
        // document that cannot be evaluated. Nested parameter terms are also reported
        // individually by `expr_problems` via `node_problems`.
        let has_average = self.lower.node_has_average() || self.upper.node_has_average();
        if has_average && has_param_fields {
            out.push(
                "parameter fields are not supported together with covariate-averaged bounds (average)"
                    .into(),
            );
        }
        if (!self.parameters.is_empty() || has_params) && self.joint_domain.is_none() {
            out.push("parameterized results require a joint domain".into());
        }
        for (name, range) in &self.parameters {
            if !valid_name(name) {
                out.push(format!("invalid parameter name {name:?}"));
            }
            if range.lower.0 > range.upper.0 {
                out.push(format!("invalid range for {name}"));
            }
        }
        self.lower
            .node_parameter_problems(&self.parameters, &mut out);
        self.upper
            .node_parameter_problems(&self.parameters, &mut out);
        if let Some(domain) = &self.joint_domain {
            for c in domain {
                for (name, k) in &c.parameter_coefficients {
                    if !self.parameters.contains_key(name) {
                        out.push(format!("undefined parameter {name}"));
                    }
                    if num_traits::Zero::is_zero(&k.0) {
                        out.push(format!("zero parameter coefficient {name}"));
                    }
                }
                for (s, k) in &c.coefficients {
                    if self.observables.get(s).is_none() {
                        out.push(format!("undefined joint observable {s}"));
                    }
                    if num_traits::Zero::is_zero(&k.0) {
                        out.push(format!("zero joint coefficient {s}"));
                    }
                }
            }
        }

        for (s, o) in &self.observables.0 {
            if o.event.is_empty() {
                out.push(format!("observable {s}: empty event"));
            }
            let mut seen = std::collections::BTreeSet::new();
            for n in o
                .event
                .keys()
                .chain(o.given.keys())
                .chain(o.intervention.keys())
            {
                if !valid_name(n) {
                    out.push(format!("observable {s}: invalid variable name {n:?}"));
                }
                if !seen.insert(n) {
                    out.push(format!(
                        "observable {s}: variable {n} appears in more than one of event, given and do"
                    ));
                }
            }
            if *s != o.symbol() {
                out.push(format!(
                    "observable key {s} is not the identifier form {} of its event/given",
                    o.symbol()
                ));
            }
            if let Some(d) = &o.display {
                if *d != o.display_form() {
                    out.push(format!(
                        "observable {s}: display {d:?} is not the display form {:?}",
                        o.display_form()
                    ));
                }
            }
        }
        let lower_syms = self.lower.node_symbols();
        let upper_syms = self.upper.node_symbols();
        let used = lower_syms.into_iter().chain(upper_syms).chain(
            self.observable_constraints
                .iter()
                .flat_map(|c| c.coefficients.keys().map(String::as_str)),
        );
        let mut missing: Vec<&str> = used.filter(|s| self.observables.get(s).is_none()).collect();
        missing.sort_unstable();
        missing.dedup();
        for s in missing {
            out.push(format!("symbol {s} is used but not defined in observables"));
        }
        for (i, c) in self.observable_constraints.iter().enumerate() {
            for (s, k) in &c.coefficients {
                if num_traits::Zero::is_zero(&k.0) {
                    out.push(format!(
                        "observable constraint {i}: zero coefficient for {s}"
                    ));
                }
            }
        }
        if !valid_model_hash(&self.provenance.model_hash) {
            out.push(format!(
                "provenance.model_hash {:?} is not sha256:<64 hex digits>",
                self.provenance.model_hash
            ));
        }
        // Embedded model (schema 1.4): its canonical hash must be the recorded model hash,
        // recomputed on every read/validate/verify path (`from_json_str`, `from_json_any`
        // and co-cert's verify entry points all go through `validate` or this same check).
        // Presentation changes (metadata, layout, labels, declaration order) do not change
        // the canonical hash and so still validate; any semantic change does.
        if let Some(model) = &self.model {
            let minor = self
                .schema_version
                .split('.')
                .nth(1)
                .and_then(|m| m.parse::<u32>().ok());
            if minor.is_none_or(|m| m < 4) {
                out.push("the embedded model requires schema 1.4".into());
            }
            match crate::hash::model_hash_value(model) {
                Ok(h) if h != self.provenance.model_hash => out.push(format!(
                    "embedded model hash {h} differs from provenance.model_hash {}",
                    self.provenance.model_hash
                )),
                Ok(_) => {}
                Err(e) => out.push(format!("embedded model: {e}")),
            }
        }
        if let Err(e) = crate::eval::normalized_groups(self) {
            out.push(e);
        }
        if let Some(ext) = &self.extensions {
            for k in ext.keys() {
                let ok = k.strip_prefix("x-").is_some_and(|r| {
                    !r.is_empty()
                        && r.bytes()
                            .next()
                            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                        && r.bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                });
                if !ok {
                    out.push(format!("extension key {k:?} is not x-<name>"));
                }
            }
        }
        if self.sharpness.reasons.is_empty() {
            out.push("sharpness.reasons is empty".into());
        }
        if let Some(r) = &self.relaxation {
            let minor = self
                .schema_version
                .split('.')
                .nth(1)
                .and_then(|m| m.parse::<u32>().ok());
            if minor.is_none_or(|m| m < 3) {
                out.push("relaxation requires schema 1.3".into());
            }
            r.problems(&self.sharpness, &mut out);
            if let Some(added) = self
                .model_used
                .as_ref()
                .and_then(|m| m.latent_sets_added.as_ref())
            {
                let key = |v: &[AddedLatent]| {
                    let mut k: Vec<(String, Vec<String>)> = v
                        .iter()
                        .map(|a| (a.side.clone(), a.members.clone()))
                        .collect();
                    k.sort();
                    k
                };
                if key(added) != key(&r.added_confounding) {
                    out.push(
                        "relaxation.added_confounding differs from model_used.latent_sets_added"
                            .into(),
                    );
                }
            }
        }
        out
    }
}

impl BoundResult {
    /// Parse and validate a bound-result document with affine bounds (kinds `max`/`min`).
    /// A document with covariate-averaged bounds is rejected with a pointer to
    /// [`AnyBoundResult::from_json_any`].
    pub fn from_json_str(text: &str) -> Result<BoundResult, ReadError> {
        let r: BoundResult = serde_json::from_str(text).map_err(|e| {
            let averaged = serde_json::from_str::<Value>(text).ok().is_some_and(|v| {
                ["lower", "upper"]
                    .iter()
                    .any(|k| v[*k]["kind"].as_str() == Some("average"))
            });
            ReadError {
                problems: vec![if averaged {
                    "this bound result has covariate-averaged bounds (kind \"average\", schema 1.1); read it with AnyBoundResult::from_json_any".to_string()
                } else {
                    e.to_string()
                }],
            }
        })?;
        let problems = r.validate();
        if problems.is_empty() {
            Ok(r)
        } else {
            Err(ReadError { problems })
        }
    }

    /// Normalize both bounds ([`Bound::normalize`]).
    pub fn normalize(&mut self) {
        self.lower.normalize();
        self.upper.normalize();
    }

    /// Term-set equality of both bounds after normalization (`same_bounds`, `spec/api.md` §3).
    pub fn same_bounds(&self, other: &BoundResult) -> bool {
        self.lower.same_as(&other.lower) && self.upper.same_as(&other.upper)
    }

    /// The same result with the bounds as [`BoundExpr::Affine`] (no other change).
    pub fn to_any(&self) -> AnyBoundResult {
        self.clone().into_any()
    }

    /// [`Self::to_any`] by value.
    pub fn into_any(self) -> AnyBoundResult {
        self.map_bounds(BoundExpr::Affine)
    }
}

impl<B> BoundResult<B> {
    /// The same result with both bounds mapped by `f`.
    pub fn map_bounds<C>(self, f: impl Fn(B) -> C) -> BoundResult<C> {
        BoundResult {
            schema: self.schema,
            schema_version: self.schema_version,
            query: self.query,
            query_expanded: self.query_expanded,
            constraints: self.constraints,
            lower: f(self.lower),
            upper: f(self.upper),
            observables: self.observables,
            observable_constraints: self.observable_constraints,
            // Preserve the schema 1.2 parameter fields through bound mapping
            // (`to_any`/`into_affine`); dropping them would silently de-parameterize.
            parameters: self.parameters,
            joint_domain: self.joint_domain,
            sharpness: self.sharpness,
            model_used: self.model_used,
            relaxation: self.relaxation,
            model: self.model,
            certificates: self.certificates,
            provenance: self.provenance,
            extensions: self.extensions,
        }
    }
}

impl AnyBoundResult {
    /// Parse and validate a bound-result document of any kind (schema 1.0–1.4).
    /// Documents mixing `average` bounds with parameter fields are rejected by
    /// [`BoundResult::validate`] (no runtime support for nested parameters).
    pub fn from_json_any(text: &str) -> Result<AnyBoundResult, ReadError> {
        let r: AnyBoundResult = serde_json::from_str(text).map_err(|e| ReadError {
            problems: vec![e.to_string()],
        })?;
        let problems = r.validate();
        if problems.is_empty() {
            Ok(r)
        } else {
            Err(ReadError { problems })
        }
    }

    /// True if either bound contains an `average` node.
    pub fn has_average(&self) -> bool {
        self.lower.has_average() || self.upper.has_average()
    }

    /// The affine result, if neither bound is averaged (otherwise `self` unchanged, boxed).
    pub fn into_affine(self) -> Result<BoundResult, Box<AnyBoundResult>> {
        if self.has_average() {
            return Err(Box::new(self));
        }
        Ok(self.map_bounds(|b| match b {
            BoundExpr::Affine(b) => b,
            BoundExpr::Average(_) => unreachable!("checked above"),
        }))
    }

    /// Normalize every affine bound.
    pub fn normalize_all(&mut self) {
        self.lower.normalize();
        self.upper.normalize();
    }
}
