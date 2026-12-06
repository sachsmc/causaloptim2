//! Serializable JSON boundary DTOs for spec/api.md §12.
//!
//! These are wire representations, not the core's validated domain models. Semantic
//! validation remains in co-model/co-bounds. Regenerate the TS file with
//! `cargo run -p co-engine --bin generate-types` (or `-- --check`).
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use ts_rs::TS;

type Map<T> = BTreeMap<String, T>;

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct Unknown(#[ts(type = "unknown")] pub Value);

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct Variable {
    pub name: String,
    #[ts(type = "number")]
    pub levels: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<VariableRole>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum VariableRole {
    Exposure,
    Outcome,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct Edge {
    pub from: String,
    pub to: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct MonotoneEdge {
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<MonotoneDirection>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum MonotoneDirection {
    Increasing,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct LatentSet {
    pub members: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct Parameter {
    pub name: String,
    pub lower: String,
    pub upper: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct Observation {
    pub regime: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, number>")]
    pub condition: Option<Map<i64>>,
    #[serde(flatten)]
    pub extra: Map<Unknown>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct Metadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub citation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doi: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authors: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keywords: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<String>,
    #[serde(flatten)]
    pub extra: Map<Unknown>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct Layout {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, Point>")]
    pub nodes: Option<Map<Point>>,
    #[serde(flatten)]
    pub extra: Map<Unknown>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct Sides {
    pub left: Vec<String>,
    pub right: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct Cobound {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub schema_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,
    pub variables: Vec<Variable>,
    pub edges: Vec<Edge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latent_sets: Option<Vec<LatentSet>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sides: Option<Sides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monotone_edges: Option<Vec<MonotoneEdge>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation: Option<Observation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constraints: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters: Option<Vec<Parameter>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Layout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, unknown>")]
    pub extensions: Option<Map<Value>>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct LinearForm {
    pub constant: String,
    #[ts(type = "Record<string, string>")]
    pub coefficients: Map<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct Term {
    pub constant: String,
    #[ts(type = "Record<string, string>")]
    pub coefficients: Map<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, unknown>")]
    pub active: Option<Map<Value>>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum BoundKind {
    Max,
    Min,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct AffineExtremum {
    pub kind: BoundKind,
    pub terms: Vec<Term>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct ObservableInfo {
    #[ts(type = "Record<string, number>")]
    pub event: Map<i64>,
    #[ts(type = "Record<string, number>")]
    pub given: Map<i64>,
    #[serde(rename = "do", default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, number>")]
    pub intervention: Option<Map<i64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub enum Relation {
    #[serde(rename = ">=")]
    Ge,
    #[serde(rename = "==")]
    Eq,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct ObservableConstraint {
    pub relation: Relation,
    pub constant: String,
    #[ts(type = "Record<string, string>")]
    pub coefficients: Map<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct SharpnessReason {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theorem: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "unknown")]
    pub details: Option<Value>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct Sharpness {
    pub label: String,
    pub reasons: Vec<SharpnessReason>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct AddedLatent {
    pub side: Side,
    pub members: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct ModelUsed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sides: Option<Sides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latent_sets_used: Option<Vec<Vec<String>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latent_sets_added: Option<Vec<AddedLatent>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number")]
    pub n_response_types: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number")]
    pub n_observables: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct Provenance {
    pub engine: String,
    pub engine_version: String,
    pub model_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, unknown>")]
    pub options: Option<Map<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct BoundResult {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub schema_version: String,
    pub query: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_expanded: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constraints: Option<Vec<String>>,
    pub lower: AffineExtremum,
    pub upper: AffineExtremum,
    #[ts(type = "Record<string, ObservableInfo>")]
    pub observables: Map<ObservableInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observable_constraints: Option<Vec<ObservableConstraint>>,
    pub sharpness: Sharpness,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_used: Option<ModelUsed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "unknown")]
    pub certificates: Option<Value>,
    pub provenance: Provenance,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, unknown>")]
    pub extensions: Option<Map<Value>>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct CompileOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperarc: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_columns: Option<bool>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    Auto,
    Cddlib,
    Lrslib,
    Native,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct SolveOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<Backend>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prune: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperarc: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificates: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number")]
    pub timeout_ms: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ExplainStep {
    ResponseTypes,
    PMatrix,
    Alpha,
    Lp,
    DualVertices,
    TermMap,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Latex,
    Mathml,
    Markdown,
    Text,
    Json,
    R,
    Python,
    Js,
    Stan,
    Julia,
    CddIne,
    Lrs,
    Mps,
    Lp,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum NumberOrString {
    Number(f64),
    String(String),
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct Probabilities(#[ts(type = "Record<string, NumberOrString>")] pub Map<NumberOrString>);
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum ProbabilityInput {
    Single(Probabilities),
    Multiple(Vec<Probabilities>),
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct DataRows {
    pub variables: Vec<String>,
    pub rows: Vec<Vec<f64>>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum EvaluateInput {
    Probabilities { probabilities: ProbabilityInput },
    Counts { counts: DataRows },
    Rows { rows: DataRows },
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct Alternative {
    pub left: Vec<String>,
    pub right: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number")]
    pub n_response_types: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct Sizes {
    #[ts(type = "number")]
    pub n_response_types: u64,
    #[ts(type = "number")]
    pub n_observables: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct OnlyR {
    pub term: String,
    pub holds: bool,
    #[serde(flatten)]
    pub extra: Map<Unknown>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct SharpnessPreview {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasons: Option<Vec<SharpnessReason>>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct CompileResult {
    pub model_hash: String,
    pub query_expanded: Option<String>,
    pub constraints_canonical: Vec<String>,
    pub sides: Sides,
    pub alternatives: Vec<Alternative>,
    pub model_used: ModelUsed,
    pub sizes: Sizes,
    pub only_r: Vec<OnlyR>,
    pub sharpness_preview: Option<SharpnessPreview>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct EvaluateRow {
    pub lower: NumberOrString,
    pub upper: NumberOrString,
    #[ts(type = "number")]
    pub lower_term: u64,
    #[ts(type = "number")]
    pub upper_term: u64,
    pub valid: bool,
    #[ts(type = "number[]")]
    pub violations: Vec<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct EvaluateResult {
    pub rows: Vec<EvaluateRow>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct ExportResult {
    pub text: String,
    pub mime: String,
    pub filename: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct ResponseTypes {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<NumberOrString>>,
    pub labels: Vec<Option<String>>,
    #[serde(flatten)]
    pub extra: Map<Unknown>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct PMatrix {
    pub row_names: Vec<String>,
    pub col_names: Vec<String>,
    #[ts(type = "Array<[number, number, string]>")]
    pub entries: Vec<(u64, u64, String)>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum BoundSide {
    Lower,
    Upper,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct TermMapEntry {
    #[ts(type = "number")]
    pub vertex: u64,
    pub bound: BoundSide,
    #[ts(type = "number")]
    pub term: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct Citation {
    pub step: String,
    pub proposition: String,
    pub theorem: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct ExplainData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_types: Option<ResponseTypes>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p_matrix: Option<PMatrix>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, unknown>")]
    pub alpha: Option<Map<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, unknown>")]
    pub lp: Option<Map<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, unknown>")]
    pub dual_vertices: Option<Map<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term_map: Option<Vec<TermMapEntry>>,
    pub citations: Vec<Citation>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct Span {
    #[ts(type = "number")]
    pub start: u64,
    #[ts(type = "number")]
    pub end: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct Diagnostic {
    pub code: String,
    pub severity: Severity,
    pub message: String,
    pub span: Option<Span>,
    pub path: Option<String>,
    pub fix: Option<String>,
    pub theorem: Option<String>,
    #[serde(flatten)]
    pub extra: Map<Unknown>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct CheckResult {
    pub diagnostics: Vec<Diagnostic>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct ParseResult {
    pub canonical: Option<String>,
    #[ts(type = "unknown")]
    pub ast: Value,
    pub diagnostics: Vec<Diagnostic>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct SchemaVersions {
    pub cobound: String,
    pub bound_result: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub enum ApiVersion {
    #[serde(rename = "1")]
    V1,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct VersionResult {
    pub engine_version: String,
    pub schema_versions: SchemaVersions,
    pub backends: Vec<String>,
    pub api_version: ApiVersion,
}
