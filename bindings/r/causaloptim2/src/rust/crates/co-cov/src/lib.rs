//! `co-cov`: covariate-conditional, averaged and optimal bounds, and their audits
//! (proposal §6, decision D5; Jonzon, Gabriel, Sjölander & Sachs 2025, arXiv:2502.03156;
//! card V1).
//!
//! * [`average`]: the conditional bounds `L_s` (the base bound with every observable
//!   conditioned on `S = s`, no new enumeration) and the symbolic covariate-averaged bound
//!   `L̄ = Σ_s p(S = s) · L_s(p(· | S = s))` for a discrete covariate, as a bound result with
//!   `average` nodes (bound-result schema 1.1).
//! * [`analysis`]: cm (the base bound), ca (the average) and co (the bound of the S-augmented
//!   model, only when that model is admissible in 2.0) side by side, compared at data, with
//!   the validity audit and the Prop. 2 sharpness audit over exact rational draws of `P_V`.
//! * [`hint`]: the graphical validity hint (planner's derivation; a hint, not a guarantee).
//! * [`sampler`]: exact rational sampling of `P_V` from a drawn model.
//! * [`joint`]: joint distributions of the observed variables.
//! * [`api`]: the JSON engine call `covariates`; [`report`]: JSON and text output.
//!
//! Theory (Lean, `CausalOptim/Covariates.lean`, namespace `CausalOptim.Covariates`, finite S):
//! Prop. 1 is `proposition1` (pointwise valid conditional bounds average to a valid bound);
//! Prop. 2 is `proposition2` (the average is sharp iff the conditional bounds are uniformly
//! sharp, given pointwise validity, `S` observed and finite).
//!
//! License: MIT (D2). Vertex enumeration and LPs go through [`co_bounds::PolyBackend`].

pub mod analysis;
pub mod api;
pub mod average;
pub mod hint;
pub mod joint;
pub mod report;
pub mod sampler;

use co_lp::Diagnostic;

pub use analysis::{
    compare_at, covariate_bounds, delete_covariate, CoStatus, Comparison, CovariateAnalysis,
    CovariateOptions, CovariateRequest, Interval, Role,
};
pub use average::{average_bounds, condition_bounds};
pub use hint::{validity_hint, Hint, HINT_LABEL};
pub use joint::Joint;
pub use sampler::{Rng, ScmSampler};

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-cov";

/// Diagnostic codes of this crate.
pub mod codes {
    /// `V501`: invalid input to the covariate analysis (covariate name, levels, models that do
    /// not fit together, data).
    pub const INPUT: &str = "V501";
    /// `V502`: the engine failed on the base model (the S-augmented model failing is not an
    /// error: co is then reported as unavailable).
    pub const ENGINE: &str = "V502";
}

/// An error of the covariate analysis.
#[derive(Clone, Debug)]
pub enum CovError {
    /// Invalid input (`V501`).
    Input(String),
    /// The engine failed (`V502`), with its diagnostics.
    Engine {
        /// What failed.
        message: String,
        /// The engine's diagnostics.
        diagnostics: Vec<Diagnostic>,
    },
}

impl CovError {
    /// An input error.
    pub fn input(msg: impl Into<String>) -> CovError {
        CovError::Input(msg.into())
    }

    /// The diagnostics: the error itself first, then the engine's.
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        match self {
            CovError::Input(m) => vec![Diagnostic::error(codes::INPUT, m.clone())],
            CovError::Engine {
                message,
                diagnostics,
            } => {
                let mut d = vec![Diagnostic::error(codes::ENGINE, message.clone())];
                d.extend(diagnostics.iter().cloned());
                d
            }
        }
    }
}

impl std::fmt::Display for CovError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CovError::Input(m) => write!(f, "{}: {m}", codes::INPUT),
            CovError::Engine {
                message,
                diagnostics,
            } => {
                write!(f, "{}: {message}", codes::ENGINE)?;
                for d in diagnostics {
                    write!(f, "; {}: {}", d.code, d.message)?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for CovError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }
}
