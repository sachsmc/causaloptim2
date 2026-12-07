//! `co-model`: DAG with latent confounding (stored as explicit latent sets), automatic side
//! assignment, and the Conditions 1-4 checker with structured explanations and suggested fixes.
//!
//! * [`Model`]: a validated `.cobound` model ([`Model::from_json_str`], [`Model::from_path`]);
//!   validation problems are [`Diagnostic`]s with codes `M0xx` ([`diag::codes`]).
//! * Side assignment ([`Model::auto_sides`], [`Model::sides`], [`SideAssignment::enlarge_right`]):
//!   the smallest descendant-closed union of confounding districts containing the outcomes
//!   (proposal §3.3).
//! * Condition checks ([`Model::check_partition`], [`Model::check_sides`]): Conditions 1, 2 and 5
//!   as errors `M101`–`M103` with offending nodes/edges/latent sets and fixes.
//! * Drawn vs used confounding ([`Model::confounding_diff`], [`Model::model_used`]): what the
//!   per-side merge of Conditions 3–4 adds (`M110`, `M111`; Corollary 2).
//! * Model size ([`Model::size_estimate`]): |q| before pruning and |p|.
//! * Brute force ([`Model::admissible_right_sides_brute_force`], [`minimal_sets`]): all admissible
//!   right sides of a small model, the oracle of the property tests.
//!
//! Query and constraint strings are carried but not parsed here (co-query, card E1); the side
//! assignment takes the query's outcome variables as input.

pub mod confounding;
pub mod diag;
pub mod file;
pub mod model;
pub mod observation;
pub mod relaxation;
pub mod sides;
pub mod size;

pub use confounding::{AddedConfounding, ConfoundingDiff, ModelUsed, SharpnessReason};
pub use diag::{Diagnostic, EdgeRef, Fix, FixAction, LoadError, Severity, Side};
pub use file::CoboundFile;
pub use model::{LatentSet, Model, Parameter, SidesOverride, VarId, VarSet, Variable};
pub use observation::{Assignment, ExperimentalArm, Observation, ObservedTable, Regime};
pub use relaxation::{
    AssumptionKind, DroppedAssumption, RelaxationLabel, RelaxationReport, ReportItem,
};
pub use sides::{minimal_sets, RightReason, SideAssignment, SideOrigin, TooManyVariables};
pub use size::{Complexity, SizeEstimate, VariableSize};

use serde::Serialize;

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-model";

/// Everything the graph editor needs about the sides of a model, in one serializable object
/// (used by the `compile`/`check` API calls).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SidesReport {
    /// How the partition was chosen.
    pub origin: SideOrigin,
    /// The partition, the merged latents and the added confounding.
    pub model_used: ModelUsed,
    /// Size estimate for the meter.
    pub size: SizeEstimate,
    /// Side-structure sharpness reasons (`conditions_hold`, `r_confounding_added`, ...).
    pub sharpness_reasons: Vec<SharpnessReason>,
    /// The relaxation report (card X3): added confounding, dropped assumptions, the label.
    pub relaxation: RelaxationReport,
    /// Per-variable explanation of its side, by name.
    pub explanations: Vec<(String, String)>,
    /// Condition diagnostics (errors first).
    pub diagnostics: Vec<Diagnostic>,
}

impl Model {
    /// The side assignment for `outcomes` (override or automatic) with all checks, the
    /// drawn-vs-used diff, the size estimate and per-variable explanations.
    pub fn sides_report(&self, outcomes: &VarSet) -> SidesReport {
        self.report_for(&self.sides(outcomes))
    }

    /// [`Model::sides_report`] for a given assignment (e.g. after enlargement).
    pub fn report_for(&self, sa: &SideAssignment) -> SidesReport {
        let mut diagnostics = self.check_sides(sa);
        diagnostics.sort_by_key(|d| d.severity);
        let diff = self.confounding_diff(&sa.left, &sa.right);
        let mut explanations: Vec<(String, String)> = (0..self.n_vars())
            .map(|v| (self.name(v).to_string(), sa.explain(self, v)))
            .collect();
        explanations.sort();
        SidesReport {
            origin: sa.origin,
            model_used: self.model_used(sa),
            size: self.size_estimate(&sa.right),
            sharpness_reasons: diff.sharpness_reasons(),
            relaxation: self.relaxation_report(sa),
            explanations,
            diagnostics,
        }
    }
}

#[cfg(test)]
mod tests;
