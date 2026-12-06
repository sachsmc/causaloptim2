//! The relaxation report (proposal §3.3 and Tier A4, card X3).
//!
//! When the drawn model asserts less confounding than Conditions 3–4 impose, the engine solves
//! the per-side merge: one latent common cause of every left-side variable and one of every
//! right-side variable. It may also enlarge the right side beyond the smallest admissible one
//! (when `OnlyR`, a response-type restriction or an observed table needs it). Causaloptim 1.x
//! did both silently. This module states what was relaxed and what that does to the guarantee.
//!
//! **Labelling rule** (JCGS Corollary 2, checked against the paper and the Lean proofs):
//!
//! * Sharpness depends on **Condition 4 (right side) only**. If the drawn right-side
//!   confounding already equals the merged one (one drawn latent set contains the whole right
//!   side, or the right side has one variable), Prop. 4 applies to the drawn model and the label
//!   is **"sharp (Prop. 4)"**. Otherwise the drawn model restricts the joint distribution of the
//!   right-side response functions beyond what the LP uses, the true feasible set is a subset of
//!   the LP's, and the label is **"valid; sharpness not guaranteed (Corollary 2)"**
//!   (Sachs et al. 2023, §5; Lean `CausalOptim.Bound.proposition4_valid` needs no Condition 3–4).
//! * Missing **left-side** confounding does not change the conditional bounds or their
//!   sharpness. Lean `CausalOptim.Bound.proposition4_tight` attains both bounds with the model
//!   built by `compatible_of_feasible`, whose left-side response-function distribution is
//!   uniform on the product of the left-side response-function spaces, i.e. the left-side
//!   response functions are independent; every drawn left-side structure allows that. The
//!   missing confounding only implies testable constraints on the distribution of the
//!   left-side variables, which the bounds do not use. It is reported as a note.
//! * Enlarging the right side is itself a valid relaxation (Corollary 2 for the enlarged
//!   partition). A variable the closure did not reach shares no drawn latent set with the old
//!   right side, so enlargement always adds right-side confounding and the label follows.
//!
//! The report does not implement Bellot (2026); it only describes the merge (decisions D12–14).

use serde::Serialize;

use crate::confounding::AddedNames;
use crate::diag::{join_names, Side};
use crate::model::{Model, VarSet};
use crate::sides::{SideAssignment, SideOrigin};

/// Display text of the label `sharp`.
pub const LABEL_SHARP_TEXT: &str = "sharp (Prop. 4)";
/// Display text of the label `valid_not_guaranteed_sharp`.
pub const LABEL_NOT_GUARANTEED_TEXT: &str = "valid; sharpness not guaranteed (Corollary 2)";

/// Lean theorem for a valid but possibly not attained bound (Corollary 2).
pub const THEOREM_VALID: &str = "CausalOptim.Bound.proposition4_valid";
/// Lean theorem for an attained bound (Prop. 4).
pub const THEOREM_TIGHT: &str = "CausalOptim.Bound.proposition4_tight";
/// Lean lemma behind the left-side note: the attaining model has a uniform (product)
/// left-side response-function distribution.
pub const THEOREM_LEFT_UNIFORM: &str = "CausalOptim.Bound.compatible_of_feasible";

/// The guarantee label (bound-result `sharpness.label` codes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RelaxationLabel {
    /// Prop. 4 applies to the drawn model.
    Sharp,
    /// The engine solved a relaxation of the right side (Corollary 2).
    ValidNotGuaranteedSharp,
}

impl RelaxationLabel {
    /// The display text, e.g. "valid; sharpness not guaranteed (Corollary 2)".
    pub fn text(self) -> &'static str {
        match self {
            RelaxationLabel::Sharp => LABEL_SHARP_TEXT,
            RelaxationLabel::ValidNotGuaranteedSharp => LABEL_NOT_GUARANTEED_TEXT,
        }
    }
}

/// The kind of an assumption of the drawn model that the merged model does not use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AssumptionKind {
    /// Two same-side variables have no unmeasured common cause (no drawn latent set contains
    /// both).
    NoCommonCause,
    /// Several drawn latent sets on one side are distinct, hence independent, latents.
    IndependentLatents,
}

/// One assumption of the drawn model that the merged model drops.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DroppedAssumption {
    /// The side it concerns.
    pub side: Side,
    /// What kind of assumption.
    pub kind: AssumptionKind,
    /// The variables involved (the pair, or the union of the latent sets), sorted.
    pub variables: Vec<String>,
    /// For `independent_latents`: the drawn latent sets (members sorted) that are merged.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub latent_sets: Vec<Vec<String>>,
    /// The assumption in words.
    pub statement: String,
}

/// One reason or note: code, message and the theorem it rests on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReportItem {
    /// Machine code.
    pub code: String,
    /// Explanation.
    pub message: String,
    /// Lean name or paper reference.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theorem: Option<String>,
}

/// What the engine relaxed relative to the drawn model, and the resulting guarantee.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RelaxationReport {
    /// The guarantee label; decided by the right side only.
    pub label: RelaxationLabel,
    /// The label as display text.
    pub summary: String,
    /// How the partition was obtained.
    pub side_origin: SideOrigin,
    /// The smallest admissible right side for the query outcomes, when the engine enlarged it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub automatic_right: Option<Vec<String>>,
    /// Variables the engine moved to the right side beyond the smallest admissible one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub enlarged_by: Vec<String>,
    /// Confounding imposed by the merge that the drawn model does not assert (as
    /// `model_used.latent_sets_added`).
    pub added_confounding: Vec<AddedNames>,
    /// Assumptions of the drawn model the merged model does not use.
    pub dropped_assumptions: Vec<DroppedAssumption>,
    /// Why the label is what it is.
    pub reasons: Vec<ReportItem>,
    /// Relaxations that do not affect the label (left-side confounding, enlargement).
    pub notes: Vec<ReportItem>,
}

impl RelaxationReport {
    /// True if the model used differs from the drawn model (confounding added on either side,
    /// or the right side enlarged).
    pub fn relaxed(&self) -> bool {
        !self.added_confounding.is_empty() || !self.enlarged_by.is_empty()
    }

    /// True if the label is `sharp`.
    pub fn is_sharp(&self) -> bool {
        self.label == RelaxationLabel::Sharp
    }
}

fn braces(names: &[String]) -> String {
    format!("{{{}}}", names.join(", "))
}

impl Model {
    /// The relaxation report for a side assignment (assumed admissible: Conditions 1, 2, 5).
    pub fn relaxation_report(&self, sa: &SideAssignment) -> RelaxationReport {
        let diff = self.confounding_diff(&sa.left, &sa.right);
        let mu = self.model_used(sa);
        let added = mu.latent_sets_added.clone();

        // ---- dropped assumptions, per side that is not covered by one drawn set ----
        let mut dropped = Vec::new();
        for (side, flag, drawn) in [
            (Side::Right, diff.right_added, &diff.drawn_right),
            (Side::Left, diff.left_added, &diff.drawn_left),
        ] {
            if !flag {
                continue;
            }
            for a in diff.added.iter().filter(|a| a.side == side) {
                if a.members.len() == 2 {
                    let v = self.names(&a.members);
                    dropped.push(DroppedAssumption {
                        side,
                        kind: AssumptionKind::NoCommonCause,
                        statement: format!("{} and {} have no unmeasured common cause", v[0], v[1]),
                        variables: v,
                        latent_sets: Vec::new(),
                    });
                }
            }
            let mut sets: Vec<Vec<String>> = drawn
                .iter()
                .map(|&i| self.names(&self.latent_sets()[i].members))
                .collect();
            sets.sort();
            sets.dedup();
            if sets.len() >= 2 {
                let union: VarSet = drawn
                    .iter()
                    .flat_map(|&i| self.latent_sets()[i].members.iter().copied())
                    .collect();
                let described: Vec<String> = sets.iter().map(|s| braces(s)).collect();
                dropped.push(DroppedAssumption {
                    side,
                    kind: AssumptionKind::IndependentLatents,
                    variables: self.names(&union),
                    statement: format!(
                        "the latent causes of {} are distinct, independent latents",
                        join_names(&described)
                    ),
                    latent_sets: sets,
                });
            }
        }

        // ---- enlargement ----
        let (automatic_right, enlarged_by) = if sa.origin == SideOrigin::Enlarged {
            let auto = self.auto_sides(&sa.outcomes);
            let extra: VarSet = sa.right.difference(&auto.right).copied().collect();
            (Some(self.names(&auto.right)), self.names(&extra))
        } else {
            (None, Vec::new())
        };

        let side_names = |side: Side| -> Vec<String> {
            match side {
                Side::Left => mu.sides.left.clone(),
                Side::Right => mu.sides.right.clone(),
            }
        };
        let added_on = |side: Side| -> String {
            let v: Vec<String> = added
                .iter()
                .filter(|a| a.side == side)
                .map(|a| braces(&a.members))
                .collect();
            join_names(&v)
        };

        // ---- label and reasons: Condition 4 (right side) decides ----
        let mut reasons = Vec::new();
        let label = if diff.right_added {
            let r = side_names(Side::Right);
            reasons.push(ReportItem {
                code: "r_confounding_added".into(),
                message: format!(
                    "Condition 4 merges all confounding on the outcome side into one latent common cause of {}, \
                     but the drawn model asserts less (added: {}). The drawn model therefore restricts the joint \
                     distribution of the outcome-side response functions beyond what the linear program uses, so its \
                     feasible set is contained in the program's: the bounds are valid for the drawn model, but their \
                     end points may be attained only by models it excludes (Corollary 2).",
                    join_names(&r),
                    added_on(Side::Right)
                ),
                theorem: Some(THEOREM_VALID.into()),
            });
            RelaxationLabel::ValidNotGuaranteedSharp
        } else {
            let r = side_names(Side::Right);
            reasons.push(ReportItem {
                code: "r_confounding_as_drawn".into(),
                message: if r.len() < 2 {
                    format!(
                        "The outcome side {} has one variable, so Condition 4 adds no confounding and Prop. 4 \
                         applies to the drawn model: the bounds are attained.",
                        braces(&r)
                    )
                } else {
                    format!(
                        "One drawn latent set already contains the whole outcome side {}, so Condition 4 adds no \
                         confounding and Prop. 4 applies to the drawn model: the bounds are attained.",
                        braces(&r)
                    )
                },
                theorem: Some(THEOREM_TIGHT.into()),
            });
            RelaxationLabel::Sharp
        };

        // ---- notes: relaxations that do not decide the label ----
        let mut notes = Vec::new();
        if diff.left_added {
            let l = side_names(Side::Left);
            notes.push(ReportItem {
                code: "l_confounding_added".into(),
                message: format!(
                    "Condition 3 merges all confounding on the conditioning side into one latent common cause of {}, \
                     but the drawn model asserts less (added: {}). This changes neither the bounds nor their \
                     sharpness: the bounds are conditional on {}, and Prop. 4 attains them with independent (uniformly \
                     distributed) conditioning-side response functions, which the drawn model allows. The missing \
                     confounding only implies testable constraints on the distribution of {}, which the bounds do not \
                     use.",
                    join_names(&l),
                    added_on(Side::Left),
                    join_names(&l),
                    join_names(&l)
                ),
                theorem: Some(THEOREM_LEFT_UNIFORM.into()),
            });
        }
        if !enlarged_by.is_empty() {
            notes.push(ReportItem {
                code: "right_side_enlarged".into(),
                message: format!(
                    "The smallest admissible outcome side for the query is {}; the engine enlarged it by {} (see the \
                     diagnostics for the cause). The bounds are computed for the partition left {}, right {}; Conditions \
                     1-2 hold for it, so they are valid for the drawn model (Corollary 2). The variables moved share no \
                     drawn latent set with the outcome side, so the enlargement adds outcome-side confounding, which the \
                     label reflects.",
                    braces(automatic_right.as_deref().unwrap_or(&[])),
                    join_names(&enlarged_by),
                    braces(&mu.sides.left),
                    braces(&mu.sides.right)
                ),
                theorem: Some(THEOREM_VALID.into()),
            });
        }

        RelaxationReport {
            label,
            summary: label.text().to_string(),
            side_origin: sa.origin,
            automatic_right,
            enlarged_by,
            added_confounding: added,
            dropped_assumptions: {
                dropped.sort_by(|a, b| {
                    (a.side, a.kind, &a.variables).cmp(&(b.side, b.kind, &b.variables))
                });
                dropped
            },
            reasons,
            notes,
        }
    }
}
