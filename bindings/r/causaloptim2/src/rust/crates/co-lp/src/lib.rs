//! `co-lp`: construction of the linear program for causal bounds (card E4).
//!
//! * [`response`]: per-variable response functions as integer codes (pruned by monotone edges
//!   and single-variable response-type restrictions); [`types`]: the joint right-side response
//!   types as a mixed-radix product, filtered by joint restrictions.
//! * [`eval`]: factual evaluation (`evalR`) and path-dependent interventional evaluation that
//!   mirrors Lean `Query.hEval`, compiled under the path-completion rule (Rule P,
//!   `spec/query-language.md` §5). [`pnf`]: the expanded form (parent-normal form), the
//!   interventional matrix of a term, and warning W107.
//! * [`onlyr`]: the exact `OnlyR` decision by enumeration (extension A1), replacing the
//!   syntactic Conditions 5–6; failures name the event that depends on the left side.
//! * [`matrices`]: `P` (and `P*`, `Λ`) per Algorithm 1 with rows keyed by observable symbols
//!   and columns by response types; α for linear combinations of atomic queries; the rows
//!   `B q (rel) d` of linear constraints on counterfactual probabilities.
//! * [`merge`]: merging of identical columns of `[P; B; α]`, with the map back to types.
//! * [`compile()`]: everything above for a [`co_model::Model`], with automatic relaxation of
//!   the sides when `OnlyR` fails; [`Compiled`] exposes every intermediate (D11).
//!
//! ```
//! use co_lp::{compile, CompileOptions};
//! let m = co_model::Model::from_json_str(r#"{
//!   "schema_version": "1.0.0",
//!   "variables": [{"name": "Z", "levels": 2}, {"name": "X", "levels": 2}, {"name": "Y", "levels": 2}],
//!   "edges": [{"from": "Z", "to": "X"}, {"from": "X", "to": "Y"}],
//!   "latent_sets": [{"members": ["X", "Y"]}],
//!   "query": "ATE(X -> Y)"
//! }"#).unwrap();
//! let c = compile(&m, &CompileOptions::default()).unwrap();
//! assert_eq!(c.full.n_cols(), 16);          // 4 response functions of X times 4 of Y
//! assert_eq!(c.full.p.n_rows(), 8);         // p[X=x,Y=y|Z=z]
//! assert_eq!(c.query_expanded.as_deref(), Some("p{Y(X = 1) = 1} - p{Y(X = 0) = 1}"));
//! ```

pub mod compile;
pub mod diag;
pub mod eval;
pub mod graph;
pub mod hyperarc;
pub mod matrices;
pub mod merge;
pub mod onlyr;
pub mod pnf;
pub mod response;
pub mod types;

pub use compile::{compile, CompileOptions, Compiled, ProbCheck, ResponseTypeTable, TypeRow};
pub use diag::{codes, CompileError, Diagnostic};
pub use graph::{vocabulary, Dag};
pub use hyperarc::{HyperarcEncoding, HyperarcLimitExceeded};
pub use matrices::{Affine, ConstraintRow, Objective, ObjectiveTerm, Observable, PMatrix, RowRel};
pub use merge::{ColumnMerge, LinearProblem};
pub use onlyr::OnlyRCheck;
pub use response::VarFunctions;
pub use types::RightTypes;

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-lp";

#[cfg(test)]
mod tests;
