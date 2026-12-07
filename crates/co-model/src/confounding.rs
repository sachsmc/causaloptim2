//! Drawn-vs-used confounding (Conditions 3–4) and the `model_used` summary.
//!
//! The engine imposes worst-case confounding within each side: one latent `U_L` that is a
//! parent of every left-side variable (Condition 3) and one latent `U_R` for the right side
//! (Condition 4). Relative to the drawn latent sets this can *add* confounding:
//!
//! * a side with at least two variables is **fully covered** iff one drawn latent set contains
//!   the whole side; only then does the merge add nothing;
//! * otherwise confounding is added. For the overlay, every pair of same-side variables that no
//!   drawn set covers is reported as an added pair; if every pair is covered but no single set
//!   covers the side (e.g. three pairwise arcs {X,M}, {M,Y}, {X,Y}), the whole side is reported
//!   as one added higher-order set.
//!
//! Added right-side confounding means Condition 4 is imposed beyond the drawn model, so the
//! bounds are valid but sharpness is not guaranteed (Corollary 2, proposal A4); added left-side
//! confounding does not affect sharpness.

use serde::Serialize;

use crate::diag::{codes, join_names, theorems, Diagnostic, Severity, Side};
use crate::model::{Model, VarId, VarSet};
use crate::sides::SideAssignment;

/// Confounding the merge adds on one side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddedConfounding {
    /// Which side.
    pub side: Side,
    /// The variables newly confounded (a pair, or the whole side for higher-order confounding).
    pub members: VarSet,
}

/// Comparison of the drawn latent sets with the merged per-side latents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfoundingDiff {
    /// Latent sets after the merge: the left side and the right side, each if it has at least
    /// two variables.
    pub latent_sets_used: Vec<(Side, VarSet)>,
    /// Indices of the drawn latent sets lying within the left side.
    pub drawn_left: Vec<usize>,
    /// Indices of the drawn latent sets lying within the right side.
    pub drawn_right: Vec<usize>,
    /// Indices of drawn latent sets spanning both sides (Condition 2 violations).
    pub drawn_spanning: Vec<usize>,
    /// Confounding imposed by the merge that the drawn model does not assert.
    pub added: Vec<AddedConfounding>,
    /// True if the merge adds confounding on the left side.
    pub left_added: bool,
    /// True if the merge adds confounding on the right side (Corollary 2 applies).
    pub right_added: bool,
}

/// Sharpness reason codes of spec/bound-result.schema.json relevant to the side structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SharpnessReason {
    /// Conditions 1–4 hold for the drawn model as is.
    ConditionsHold,
    /// The merge added right-side confounding: valid, sharpness not guaranteed (Corollary 2).
    RConfoundingAdded,
    /// The merge added left-side confounding only: does not affect sharpness.
    LConfoundingAdded,
}

impl ConfoundingDiff {
    /// Sharpness reasons implied by the side structure alone (query-level reasons such as
    /// `only_r_holds` are added by the engine).
    pub fn sharpness_reasons(&self) -> Vec<SharpnessReason> {
        let mut r = Vec::new();
        if self.right_added {
            r.push(SharpnessReason::RConfoundingAdded);
        }
        if self.left_added {
            r.push(SharpnessReason::LConfoundingAdded);
        }
        if r.is_empty() {
            r.push(SharpnessReason::ConditionsHold);
        }
        r
    }

    /// True if the side structure alone does not rule out sharpness (no added R confounding).
    pub fn sharp_possible(&self) -> bool {
        !self.right_added
    }

    /// Informational diagnostics (`M110`, `M111`) describing the added confounding.
    pub fn diagnostics(&self, model: &Model) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for (side, flag, code) in [
            (Side::Right, self.right_added, codes::R_CONFOUNDING_ADDED),
            (Side::Left, self.left_added, codes::L_CONFOUNDING_ADDED),
        ] {
            if !flag {
                continue;
            }
            let items: Vec<&AddedConfounding> =
                self.added.iter().filter(|a| a.side == side).collect();
            let described: Vec<String> = items
                .iter()
                .map(|a| format!("{{{}}}", model.names(&a.members).join(", ")))
                .collect();
            let side_set = &self
                .latent_sets_used
                .iter()
                .find(|(s, _)| *s == side)
                .expect("side has >= 2 vars")
                .1;
            let (side_word, cond, effect) = match side {
                Side::Right => (
                    "outcome",
                    "Condition 4",
                    "The bounds remain valid, but sharpness is not guaranteed (Corollary 2).",
                ),
                Side::Left => (
                    "conditioning",
                    "Condition 3",
                    "This does not affect the bounds or their sharpness: they are conditional on the conditioning \
                     side, and the missing confounding only implies testable constraints on its distribution, which \
                     the bounds do not use.",
                ),
            };
            let mut d = Diagnostic::new(
                code,
                Severity::Info,
                format!(
                    "{cond} merges all confounding on the {side_word} side into one latent common cause of {}. The \
                     drawn model asserts less: the engine adds confounding of {}. {effect}",
                    join_names(&model.names(side_set)),
                    join_names(&described)
                ),
            )
            .with_nodes(model.names(side_set))
            .with_theorem(match side {
                Side::Right => theorems::COROLLARY_2,
                Side::Left => theorems::CONDITIONS_3_4,
            });
            for a in items {
                if a.members.len() == 2 {
                    let v: Vec<String> = model.names(&a.members);
                    d = d.with_edge(v[0].clone(), v[1].clone());
                }
            }
            out.push(d);
        }
        out
    }
}

/// The `model_used` object of spec/bound-result.schema.json (without the sizes after pruning,
/// which the engine fills in).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModelUsed {
    /// The partition used.
    pub sides: SidesNames,
    /// Latent sets after the per-side merge.
    pub latent_sets_used: Vec<Vec<String>>,
    /// Confounding imposed by the merge that the drawn model did not assert.
    pub latent_sets_added: Vec<AddedNames>,
    /// |q| after constraint pruning and column merging (filled in by the engine, card E4).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub n_response_types: Option<u64>,
    /// |p|.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub n_observables: Option<u64>,
}

/// Side names, sorted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SidesNames {
    /// Conditioning side.
    pub left: Vec<String>,
    /// Outcome side.
    pub right: Vec<String>,
}

/// One added-confounding entry by names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AddedNames {
    /// Side.
    pub side: Side,
    /// Members, sorted.
    pub members: Vec<String>,
}

impl Model {
    /// Compare the drawn latent sets with the merged latents of Conditions 3–4 for a partition.
    pub fn confounding_diff(&self, left: &VarSet, right: &VarSet) -> ConfoundingDiff {
        let mut drawn_left = Vec::new();
        let mut drawn_right = Vec::new();
        let mut drawn_spanning = Vec::new();
        for (i, ls) in self.latent_sets().iter().enumerate() {
            if ls.members.is_subset(left) {
                drawn_left.push(i);
            } else if ls.members.is_subset(right) {
                drawn_right.push(i);
            } else {
                drawn_spanning.push(i);
            }
        }
        let mut used = Vec::new();
        let mut added = Vec::new();
        let mut flags = [false, false];
        for (k, (side, set, drawn)) in [
            (Side::Left, left, &drawn_left),
            (Side::Right, right, &drawn_right),
        ]
        .into_iter()
        .enumerate()
        {
            if set.len() < 2 {
                continue;
            }
            used.push((side, set.clone()));
            let covered = drawn
                .iter()
                .any(|&i| set.is_subset(&self.latent_sets()[i].members));
            if covered {
                continue;
            }
            flags[k] = true;
            let vars: Vec<VarId> = set.iter().copied().collect();
            let mut pairs = Vec::new();
            for (a_i, &a) in vars.iter().enumerate() {
                for &b in &vars[a_i + 1..] {
                    let pair_covered = drawn.iter().any(|&i| {
                        let m = &self.latent_sets()[i].members;
                        m.contains(&a) && m.contains(&b)
                    });
                    if !pair_covered {
                        pairs.push(AddedConfounding {
                            side,
                            members: VarSet::from([a, b]),
                        });
                    }
                }
            }
            if pairs.is_empty() {
                added.push(AddedConfounding {
                    side,
                    members: set.clone(),
                });
            } else {
                added.extend(pairs);
            }
        }
        ConfoundingDiff {
            latent_sets_used: used,
            drawn_left,
            drawn_right,
            drawn_spanning,
            added,
            left_added: flags[0],
            right_added: flags[1],
        }
    }

    /// The `model_used` summary for a side assignment (bound-result schema), with `n_observables`.
    pub fn model_used(&self, sa: &SideAssignment) -> ModelUsed {
        let diff = self.confounding_diff(&sa.left, &sa.right);
        let mut used: Vec<Vec<String>> = diff
            .latent_sets_used
            .iter()
            .map(|(_, s)| self.names(s))
            .collect();
        used.sort();
        let mut added: Vec<AddedNames> = diff
            .added
            .iter()
            .map(|a| AddedNames {
                side: a.side,
                members: self.names(&a.members),
            })
            .collect();
        added.sort_by(|a, b| (a.side, &a.members).cmp(&(b.side, &b.members)));
        ModelUsed {
            sides: SidesNames {
                left: sa.left_names(self),
                right: sa.right_names(self),
            },
            latent_sets_used: used,
            latent_sets_added: added,
            n_response_types: None,
            n_observables: self
                .size_estimate(&sa.right)
                .n_observables
                .and_then(|x| u64::try_from(x).ok()),
        }
    }
}
