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

/// The schema version this crate writes.
pub const SCHEMA_VERSION: &str = "1.0.0";

/// Bound-result schema 1.1.0: adds the optional `do` (intervention) of an observable, for the
/// experimental arms of Tier A2. Writers emit 1.1.0 only when an observable has a `do` part, so
/// every result expressible in 1.0 stays 1.0.
pub const SCHEMA_VERSION_1_1: &str = "1.1.0";

/// The newest bound-result minor version this reader implements.
pub const SUPPORTED_MINOR: u32 = 2;
/// Bound-result version with parameter coefficients and a joint domain.
pub const SCHEMA_VERSION_1_2: &str = "1.2.0";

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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundResult {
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
    /// Lower bound (kind `max`).
    pub lower: Bound,
    /// Upper bound (kind `min`).
    pub upper: Bound,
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

impl BoundResult {
    /// Parse and validate a bound-result document.
    pub fn from_json_str(text: &str) -> Result<BoundResult, ReadError> {
        let r: BoundResult = serde_json::from_str(text).map_err(|e| ReadError {
            problems: vec![e.to_string()],
        })?;
        let problems = r.validate();
        if problems.is_empty() {
            Ok(r)
        } else {
            Err(ReadError { problems })
        }
    }

    /// Serialize as pretty JSON (2-space indent, trailing newline).
    pub fn to_json_pretty(&self) -> String {
        let mut s = serde_json::to_string_pretty(self).expect("bound results serialize");
        s.push('\n');
        s
    }

    /// The normative checks beyond the serde shape. Returns the problems (empty if valid).
    pub fn validate(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut parts = self.schema_version.split('.');
        let (ma, mi, pa) = (parts.next(), parts.next(), parts.next());
        let num_ok = |p: Option<&str>| {
            p.is_some_and(|x| {
                !x.is_empty()
                    && x.bytes().all(|b| b.is_ascii_digit())
                    && (x == "0" || !x.starts_with('0'))
            })
        };
        if parts.next().is_some() || !num_ok(ma) || !num_ok(mi) || !num_ok(pa) {
            out.push(format!(
                "schema_version {:?} is not a version 1.m.p",
                self.schema_version
            ));
        } else if ma != Some("1") {
            out.push(format!(
                "schema_version {} has an unsupported major version (this reader implements 1.{SUPPORTED_MINOR})",
                self.schema_version
            ));
        } else if mi
            .and_then(|m| m.parse::<u32>().ok())
            .is_none_or(|m| m > SUPPORTED_MINOR)
        {
            out.push(format!(
                "schema_version {} is newer than this reader (1.{SUPPORTED_MINOR}); upgrade causaloptim2",
                self.schema_version
            ));
        } else if mi == Some("0")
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
        let is_v12 = mi
            .and_then(|m| m.parse::<u32>().ok())
            .is_some_and(|m| m >= 2);
        let has_params = self
            .lower
            .terms
            .iter()
            .chain(&self.upper.terms)
            .any(|t| !t.parameter_coefficients.is_empty());
        if !is_v12 && (has_params || !self.parameters.is_empty() || self.joint_domain.is_some()) {
            out.push("parameter fields require schema 1.2".into());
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
        let check_params = |map: &BTreeMap<String, Rat>, out: &mut Vec<String>| {
            for (name, c) in map {
                if !self.parameters.contains_key(name) {
                    out.push(format!("undefined parameter {name}"));
                }
                if num_traits::Zero::is_zero(&c.0) {
                    out.push(format!("zero parameter coefficient {name}"));
                }
            }
        };
        for t in self.lower.terms.iter().chain(&self.upper.terms) {
            check_params(&t.parameter_coefficients, &mut out);
        }
        if let Some(domain) = &self.joint_domain {
            for c in domain {
                check_params(&c.parameter_coefficients, &mut out);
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
        if self.lower.kind != BoundKind::Max {
            out.push("lower bound must have kind \"max\"".into());
        }
        if self.upper.kind != BoundKind::Min {
            out.push("upper bound must have kind \"min\"".into());
        }
        for (name, b) in [("lower", &self.lower), ("upper", &self.upper)] {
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
        let used = self.lower.symbols().chain(self.upper.symbols()).chain(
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
        out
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
}
