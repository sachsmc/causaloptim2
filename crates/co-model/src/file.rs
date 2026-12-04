//! Raw `.cobound` document types (spec/cobound.schema.json, schema version 1.0.0).
//!
//! These mirror the JSON exactly and are what serde reads and writes. Unknown fields are
//! rejected except inside `metadata`, `layout` and `extensions`, which are preserved verbatim.
//! Semantic validation (names, acyclicity, partitions, ...) happens in [`crate::Model`].

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A whole `.cobound` document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoboundFile {
    /// Optional pointer to the schema, for editors.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// Format version, `1.m.p`.
    pub schema_version: String,
    /// Free-form descriptive information (not part of the model hash).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    /// Observed categorical variables.
    pub variables: Vec<VariableSpec>,
    /// Directed edges between observed variables.
    pub edges: Vec<EdgeSpec>,
    /// Latent confounding as explicit latent sets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub latent_sets: Vec<LatentSetSpec>,
    /// Optional override of the automatic side assignment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sides: Option<SidesSpec>,
    /// Monotone (non-decreasing) edges.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub monotone_edges: Vec<MonotoneEdgeSpec>,
    /// Observation regime (default `{"regime": "joint"}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation: Option<ObservationSpec>,
    /// Constraint strings (grammar start symbol `constraint`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<String>,
    /// The query string (grammar start symbol `query`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Named sensitivity parameters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<ParameterSpec>,
    /// UI state (never affects results).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Map<String, Value>>,
    /// Namespaced experimental data (`x-*` keys).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extensions: Option<Map<String, Value>>,
}

/// Role hint of a variable (UI only).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Proposed exposure of the default query.
    Exposure,
    /// Proposed outcome of the default query.
    Outcome,
}

/// One observed variable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariableSpec {
    /// Name (`[A-Za-z][A-Za-z0-9]*`, not reserved).
    pub name: String,
    /// Number of categories; validated to be at least 2 (read as a signed integer so that
    /// `0`, `1` or negative values give a structured diagnostic instead of a parse error).
    pub levels: i64,
    /// Display labels, one per level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<String>>,
    /// Free text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// UI role hint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
}

/// A directed edge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeSpec {
    /// Tail.
    pub from: String,
    /// Head.
    pub to: String,
}

/// A monotone edge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MonotoneEdgeSpec {
    /// Tail.
    pub from: String,
    /// Head.
    pub to: String,
    /// Only `"increasing"` in schema 1.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<MonotoneDirection>,
}

/// Direction of a monotone edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MonotoneDirection {
    /// Non-decreasing.
    Increasing,
}

/// A latent set: the observed children of one unmeasured common cause.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LatentSetSpec {
    /// Members (at least two, distinct).
    pub members: Vec<String>,
    /// Display name, e.g. `U1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Free text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Explicit side assignment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SidesSpec {
    /// Conditioning side `W_L`.
    pub left: Vec<String>,
    /// Outcome side `W_R`.
    pub right: Vec<String>,
}

/// Observation regime object. Regime-specific fields are kept in `fields` and checked by
/// [`crate::Model`] (`joint` has none; `selection` has `condition`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObservationSpec {
    /// Regime name.
    pub regime: String,
    /// Free text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Remaining regime-specific fields.
    #[serde(flatten)]
    pub fields: Map<String, Value>,
}

/// A named sensitivity parameter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterSpec {
    /// Name.
    pub name: String,
    /// Lower bound, reduced rational string.
    pub lower: String,
    /// Upper bound, reduced rational string.
    pub upper: String,
    /// Default value, reduced rational string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// Free text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}
