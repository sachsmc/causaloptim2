//! `co-bounds`: the symbolic bounds of a `.cobound` model (card E5).
//!
//! * [`solve()`]: the pipeline model → co-lp → dual H-representations ([`dual`]) → vertex
//!   enumeration through a [`PolyBackend`] (cddlib via the `cdd` feature, `CddBackend`) →
//!   canonical bound terms → observable constraints ([`observable`]) → [`BoundResult`], with
//!   every intermediate in [`Solved`].
//! * [`ast`]: the bound result of `spec/bound-result.schema.json` (serde both ways, normative
//!   checks, canonical normalization, exact and `f64` evaluation). [`BoundResult`] holds affine
//!   bounds (schema 1.0); [`AnyBoundResult`] may also hold covariate-averaged bounds (bound
//!   kind `average`, schema 1.1, built by co-cov).
//! * [`normalize`]: canonical terms modulo the identities of the observable domain.
//! * [`eval`]: evaluation on data (probabilities, counts or individual rows) with active terms
//!   and the testable implications.
//! * [`hash`]: the canonical model JSON and the model hash of `spec/README.md` §4.
//! * [`matrices`] and [`text`]: the intermediates as JSON/CSV and the plain-text rendering.
//! * [`export`]: LaTeX, MathML, Markdown, text and JSON documents, and generated R, Python,
//!   JavaScript, Stan and Julia functions (card B1).
//!
//! ```
//! # #[cfg(feature = "cdd")] {
//! use co_bounds::{solve, CddBackend, SolveOptions};
//! let m = co_model::Model::from_json_str(r#"{
//!   "schema_version": "1.0.0",
//!   "variables": [{"name": "X", "levels": 2}, {"name": "Y", "levels": 2}],
//!   "edges": [{"from": "X", "to": "Y"}],
//!   "latent_sets": [{"members": ["X", "Y"]}],
//!   "query": "ATE(X -> Y)"
//! }"#).unwrap();
//! let s = solve(&m, &SolveOptions::default(), &CddBackend).unwrap();
//! assert_eq!(s.result.lower.terms.len(), 1);
//! # }
//! ```

pub mod ast;
pub mod backend;
pub mod dominance;
pub mod dual;
pub mod eval;
pub mod export;
pub mod hash;
pub mod matrices;
pub mod normalize;
pub mod num;
pub mod observable;
pub mod sample;
pub mod sensitivity;
pub mod solve;
pub mod text;

pub use ast::{
    AnyBoundResult, Average, Bound, BoundExpr, BoundKind, BoundResult, BoundValue, ExprValue,
    Observable, ObservableConstraint, ObservableDict, Rat, ReadError, Relation, Relaxation,
    Sharpness, SharpnessLabel, Stratum, StratumValue, Term, ValueDetail,
};
#[cfg(feature = "lrs")]
pub use backend::LrsBackend;
#[cfg(feature = "cdd")]
pub use backend::{AutoBackend, BackendChoice, CddBackend};
pub use backend::{BackendError, Generators, HMatrix, LpOutcome, PolyBackend, Redundancy};
pub use dual::{DualProblem, Side};
pub use eval::{evaluate, evaluate_parameter_grid, evaluate_with_parameters, EvalRow};
pub use hash::{canonical_model, canonical_model_value, model_hash, model_hash_value, HashError};
pub use normalize::Domain;
pub use solve::{codes, solve, DualSide, SolveError, SolveOptions, Solved, Timings};

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-bounds";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }
}
