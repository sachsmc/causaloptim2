//! `co-cert`: validity and sharpness certificates for causal bounds (card C1; a port of
//! `R/certification.R` from causaloptim 1.1.0, extended to inequality constraints). Lean export
//! of certificates is out of scope (decision D6).
//!
//! The bounds LP of a model is `min / max αᵀq` subject to `q ≥ 0`, `1ᵀq = 1`, `P q = p`,
//! `B_≤ q ≤ d_≤`, `B_= q = d_=` ([`BoundsLp`]). Its bound terms are dual vectors
//! `y = [y₀, y_P, y_B]` (coordinates of [`co_bounds::DualProblem`]); the term of `y` is
//! `y₀ + d·y_B + p·y_P`.
//!
//! * **Validity** (per term, independent of `p`): a dual-feasible `y` whose term is the
//!   published term ([`validity_certificate`], [`verify_validity`]). Weak duality (Lean
//!   `CausalOptim.Bound.dual_certificate_le_lowerBound` and `upperBound_le_dual_certificate`,
//!   with `u = −y_B` and Lean's rows `B q ≥ d`) makes the term a valid bound for every `p` and
//!   every `d`. 1.x rejected inequality constraints here; they only add the sign conditions
//!   `y_≤ ≤ 0` (lower) / `y_≤ ≥ 0` (upper).
//! * **Sharpness** (per term, at a point `p`): a primal `q` with `q ≥ 0`, `1ᵀq = 1`, `P q = p`,
//!   `B q (≤|=) d` and `αᵀq = term(p)` ([`term_witness`], [`verify_witness`]). With validity,
//!   this proves `term(p)` is the exact LP optimum at `p`. Witnesses come from the LP
//!   restricted to the face where the term is attained (1.x `cell_certificate_at_p`).
//! * **Vertex certificates** ([`cell`]: [`prepare_certificates`], [`cell_certificate`],
//!   [`cell_certificate_at_p`], [`verify`]): the 1.x API on the dual vertices, with symbolic
//!   tight-basis witnesses `q_B(p) = E_B⁻¹ rhs(p)`.
//! * **Cross-check** ([`mint_at`]): the exact primal LP at one `p` (1.x `mint_at`), returning
//!   the optimum with its own primal and dual certificates.
//! * **Bound results** ([`certify`], [`certify_at`], [`attach_certificates`],
//!   [`verify_bound_result`]): the `certificates` member of `spec/bound-result.schema.json`.
//!
//! Every check is exact rational arithmetic with no LP; LPs (through
//! [`co_bounds::PolyBackend::lp`]) are used only to *find* certificates, and everything found
//! is verified before it is returned.
//!
//! ```
//! use co_bounds::{solve, CddBackend, SolveOptions};
//! let model = co_model::Model::from_json_str(r#"{
//!   "schema_version": "1.0.0",
//!   "variables": [{"name": "Z", "levels": 2}, {"name": "X", "levels": 2}, {"name": "Y", "levels": 2}],
//!   "edges": [{"from": "Z", "to": "X"}, {"from": "X", "to": "Y"}],
//!   "latent_sets": [{"members": ["X", "Y"]}],
//!   "constraints": ["p{Y(X = 1) = 1; Y(X = 0) = 0} <= 1/10"],
//!   "query": "ATE(X -> Y)"
//! }"#).unwrap();
//! let mut s = solve(&model, &SolveOptions::default(), &CddBackend).unwrap();
//! co_cert::attach_certificates(&mut s, &CddBackend).unwrap();       // result.certificates
//! let lp = co_cert::lp_of_result(&model, &s.result).unwrap();       // the LP, from the model
//! let report = co_cert::verify_bound_result(&s.result, &lp).unwrap(); // exact re-check
//! assert_eq!(report.terms, s.result.lower.terms.len() + s.result.upper.terms.len());
//! ```

pub mod cell;
pub mod certificates;
pub mod linalg;
pub mod lp;
pub mod term;

pub use cell::{
    active_vertex, cell_certificate, cell_certificate_at_p, certified_bound, prepare_certificates,
    verify, CellCertificate, CertContext, Checks, EqRow, Witness, MAX_COMBINATIONS,
};
pub use certificates::{
    attach_certificates, certify, certify_at, lp_of_result, verify_bound_result, Certificates,
    CertifyOptions, TermValidity, TermWitness, VerifyReport,
};
pub use lp::{mint_at, BoundsLp, Mint, Row};
pub use term::{
    attainment_row, term_witness, validity_certificate, verify_validity, verify_witness,
};

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-cert";

/// Why a certificate could not be produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CertError {
    /// The problem is outside what certificates support (no query, symbolic parameters).
    Unsupported(String),
    /// Malformed input (dimensions, unknown symbols, missing vertex).
    Input(String),
    /// The term is not a valid bound term: no dual-feasible vector has it.
    NotValid(String),
    /// No sharpness witness exists at the given point.
    NoWitness(String),
    /// No tight basis exists for a symbolic witness.
    NoTightBasis(String),
    /// The primal LP is infeasible at the given point.
    Infeasible(String),
    /// The backend failed, or returned something that did not verify.
    Backend(String),
}

impl std::fmt::Display for CertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CertError::Unsupported(m) => write!(f, "unsupported: {m}"),
            CertError::Input(m) => write!(f, "invalid input: {m}"),
            CertError::NotValid(m) => write!(f, "not a valid term: {m}"),
            CertError::NoWitness(m) => write!(f, "no witness: {m}"),
            CertError::NoTightBasis(m) => write!(f, "no tight basis: {m}"),
            CertError::Infeasible(m) => write!(f, "infeasible: {m}"),
            CertError::Backend(m) => write!(f, "backend: {m}"),
        }
    }
}

impl std::error::Error for CertError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }
}
