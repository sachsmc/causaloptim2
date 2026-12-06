//! Side assignment (proposal §3.3) and the checks of Conditions 1–2 (and 5) with explanations.
//!
//! Sachs et al. (2023), Proposition 2:
//! * **Condition 1.** Any edge between `W_L` and `W_R` is directed from `W_L` to `W_R`.
//!   Equivalently, the right side is closed under taking children (descendant-closed).
//! * **Condition 2.** No unmeasured variable has children on both sides. Equivalently, every
//!   drawn latent set lies within one side, i.e. the right side is a union of confounding
//!   districts.
//! * **Condition 5** (Proposition 3) requires the query's outcome variables to be on the right.
//!
//! The admissible right sides containing the outcomes `O` are therefore exactly the sets that
//! contain `O` and are closed under the relation "`v` forces `w`" (`w` is a child of `v`, or `w`
//! shares a latent set with `v`). The automatic right side is the closure of `O` under that
//! relation, i.e. the smallest descendant-closed union of districts containing `O`. Closed sets
//! are closed under intersection, so this minimum is unique; the property tests check it
//! against brute force. Enlarging the right side (when OnlyR fails, card E4) is the closure of
//! the enlarged seed, which is again admissible.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::Serialize;

use crate::diag::{codes, join_names, theorems, Diagnostic, FixAction, Severity, Side};
use crate::model::{Model, VarId, VarSet};

/// Where a side assignment came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SideOrigin {
    /// The smallest admissible right side containing the outcomes.
    Automatic,
    /// The `.cobound` `sides` override (or an explicit partition passed by the caller).
    Override,
    /// A right side enlarged beyond the minimal one (e.g. because OnlyR failed).
    Enlarged,
}

/// Why a variable is on the right side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RightReason {
    /// It is an outcome variable of the query (Condition 5).
    Outcome,
    /// The caller asked for it (enlargement).
    Requested,
    /// The `sides` override puts it there.
    Override,
    /// It is a child of a right-side variable (Condition 1).
    ChildOf {
        /// The right-side parent.
        parent: VarId,
    },
    /// It shares a latent set with a right-side variable (Condition 2).
    SharesLatent {
        /// The right-side variable it is confounded with.
        with: VarId,
        /// Index of the shared latent set.
        latent_set: usize,
    },
}

/// A partition of the variables into a conditioning side `left` and an outcome side `right`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideAssignment {
    /// Conditioning side `W_L`.
    pub left: VarSet,
    /// Outcome side `W_R`.
    pub right: VarSet,
    /// How the partition was obtained.
    pub origin: SideOrigin,
    /// The outcome variables the partition was computed for.
    pub outcomes: VarSet,
    /// For every right-side variable, the first reason it was put there.
    pub reasons: BTreeMap<VarId, RightReason>,
}

impl SideAssignment {
    /// Names of the left side, sorted.
    pub fn left_names(&self, model: &Model) -> Vec<String> {
        model.names(&self.left)
    }

    /// Names of the right side, sorted.
    pub fn right_names(&self, model: &Model) -> Vec<String> {
        model.names(&self.right)
    }

    /// The side of `v`.
    pub fn side_of(&self, v: VarId) -> Side {
        if self.right.contains(&v) {
            Side::Right
        } else {
            Side::Left
        }
    }

    /// Enlarge the right side by `extra` (and everything Conditions 1–2 then force). The result
    /// is always admissible; enlarging R is a valid relaxation (proposal §3.3).
    pub fn enlarge_right(&self, model: &Model, extra: &VarSet) -> SideAssignment {
        let mut seeds: Vec<(VarId, RightReason)> = self
            .right
            .iter()
            .map(|&v| {
                (
                    v,
                    self.reasons
                        .get(&v)
                        .copied()
                        .unwrap_or(RightReason::Override),
                )
            })
            .collect();
        seeds.extend(
            extra
                .iter()
                .filter(|v| !self.right.contains(v))
                .map(|&v| (v, RightReason::Requested)),
        );
        let (right, reasons) = model.closure_with_reasons(seeds);
        let origin = if right == self.right {
            self.origin
        } else {
            SideOrigin::Enlarged
        };
        SideAssignment {
            left: model.all_vars().difference(&right).copied().collect(),
            right,
            origin,
            outcomes: self.outcomes.clone(),
            reasons,
        }
    }

    /// A one-sentence explanation of why `v` is on its side, e.g.
    /// "X is on the outcome side because it shares latent set U with Y, which is a query outcome."
    pub fn explain(&self, model: &Model, v: VarId) -> String {
        let name = model.name(v);
        if !self.right.contains(&v) {
            return match self.origin {
                SideOrigin::Override => format!("{name} is on the conditioning side because the sides override puts it there."),
                _ => format!(
                    "{name} is on the conditioning side: it is not an outcome, not a descendant of one, and shares no \
                     latent set with the outcome side."
                ),
            };
        }
        let mut parts = Vec::new();
        let mut cur = v;
        let mut guard = 0;
        loop {
            guard += 1;
            let r = self
                .reasons
                .get(&cur)
                .copied()
                .unwrap_or(RightReason::Override);
            let cname = model.name(cur).to_string();
            match r {
                RightReason::Outcome => {
                    parts.push(format!("{cname} is a query outcome"));
                    break;
                }
                RightReason::Requested => {
                    parts.push(format!("{cname} was added to the outcome side on request"));
                    break;
                }
                RightReason::Override => {
                    parts.push(format!("the sides override puts {cname} there"));
                    break;
                }
                RightReason::ChildOf { parent } => {
                    parts.push(format!("{cname} is a child of {}", model.name(parent)));
                    cur = parent;
                }
                RightReason::SharesLatent { with, latent_set } => {
                    parts.push(format!(
                        "{cname} shares latent set {} with {}",
                        latent_label(model, latent_set),
                        model.name(with)
                    ));
                    cur = with;
                }
            }
            if guard > model.n_vars() + 1 {
                break;
            }
        }
        format!(
            "{name} is on the outcome side because {}.",
            parts.join(", and ")
        )
    }
}

/// Display label of a latent set: its name, or `#i`.
pub(crate) fn latent_label(model: &Model, i: usize) -> String {
    match &model.latent_sets()[i].name {
        Some(n) => n.clone(),
        None => format!(
            "#{i} ({})",
            model.names(&model.latent_sets()[i].members).join(", ")
        ),
    }
}

/// Error for brute-force enumeration on too many variables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManyVariables {
    /// Number of variables of the model.
    pub n: usize,
    /// Largest supported number.
    pub max: usize,
}

/// Largest model for which [`Model::admissible_right_sides_brute_force`] runs.
pub const BRUTE_FORCE_MAX_VARS: usize = 20;

impl Model {
    /// Smallest admissible right side containing `seed`: the closure of `seed` under "children"
    /// and "shares a latent set".
    pub fn right_closure(&self, seed: &VarSet) -> VarSet {
        self.closure_with_reasons(seed.iter().map(|&v| (v, RightReason::Requested)))
            .0
    }

    /// Closure with the first (breadth-first) reason for every added variable.
    pub(crate) fn closure_with_reasons<I>(&self, seeds: I) -> (VarSet, BTreeMap<VarId, RightReason>)
    where
        I: IntoIterator<Item = (VarId, RightReason)>,
    {
        let mut reasons = BTreeMap::new();
        let mut queue = VecDeque::new();
        for (v, r) in seeds {
            if let std::collections::btree_map::Entry::Vacant(e) = reasons.entry(v) {
                e.insert(r);
                queue.push_back(v);
            }
        }
        let latent_of: Vec<Vec<usize>> = (0..self.n_vars())
            .map(|v| {
                (0..self.latent_sets().len())
                    .filter(|&i| self.latent_sets()[i].members.contains(&v))
                    .collect()
            })
            .collect();
        while let Some(v) = queue.pop_front() {
            for &c in self.children(v) {
                if let std::collections::btree_map::Entry::Vacant(e) = reasons.entry(c) {
                    e.insert(RightReason::ChildOf { parent: v });
                    queue.push_back(c);
                }
            }
            for &i in &latent_of[v] {
                for &m in &self.latent_sets()[i].members {
                    if let std::collections::btree_map::Entry::Vacant(e) = reasons.entry(m) {
                        e.insert(RightReason::SharesLatent {
                            with: v,
                            latent_set: i,
                        });
                        queue.push_back(m);
                    }
                }
            }
        }
        (reasons.keys().copied().collect(), reasons)
    }

    /// Smallest set containing `seed` that can be moved to the left side: closed under parents
    /// and shared latent sets, restricted to `right`.
    fn left_move_closure(&self, seed: VarId, right: &VarSet) -> VarSet {
        let mut out = VarSet::from([seed]);
        let mut stack = vec![seed];
        while let Some(v) = stack.pop() {
            let mut next: Vec<VarId> = self.parents(v).iter().copied().collect();
            for ls in self.latent_sets() {
                if ls.members.contains(&v) {
                    next.extend(ls.members.iter().copied());
                }
            }
            for w in next {
                if right.contains(&w) && out.insert(w) {
                    stack.push(w);
                }
            }
        }
        out
    }

    /// The automatic side assignment for these outcome variables (proposal §3.3): the right side
    /// is the smallest descendant-closed union of districts containing them.
    pub fn auto_sides(&self, outcomes: &VarSet) -> SideAssignment {
        let (right, reasons) =
            self.closure_with_reasons(outcomes.iter().map(|&v| (v, RightReason::Outcome)));
        SideAssignment {
            left: self.all_vars().difference(&right).copied().collect(),
            right,
            origin: SideOrigin::Automatic,
            outcomes: outcomes.clone(),
            reasons,
        }
    }

    /// The side assignment the engine uses: the `sides` override if the document has one,
    /// otherwise [`Model::auto_sides`].
    pub fn sides(&self, outcomes: &VarSet) -> SideAssignment {
        match self.sides_override() {
            Some(o) => self.explicit_sides(&o.right, outcomes),
            None => self.auto_sides(outcomes),
        }
    }

    /// An explicit partition with the given right side (everything else left). It is not
    /// checked here; use [`Model::check_sides`].
    pub fn explicit_sides(&self, right: &VarSet, outcomes: &VarSet) -> SideAssignment {
        SideAssignment {
            left: self.all_vars().difference(right).copied().collect(),
            right: right.clone(),
            origin: SideOrigin::Override,
            outcomes: outcomes.clone(),
            reasons: right.iter().map(|&v| (v, RightReason::Override)).collect(),
        }
    }

    /// Conditions 1–2 for the partition `left`/`right`, and Condition 5 for `outcomes`. Every
    /// violation is an error diagnostic with the offending elements and suggested fixes.
    /// Returns an empty list when the partition is admissible.
    pub fn check_partition(
        &self,
        left: &VarSet,
        right: &VarSet,
        outcomes: &VarSet,
    ) -> Vec<Diagnostic> {
        let mut diags = Vec::new();
        let all = self.all_vars();
        let union: VarSet = left.union(right).copied().collect();
        if union != all || left.intersection(right).next().is_some() {
            diags.push(
                Diagnostic::error(
                    codes::SIDES_NOT_PARTITION,
                    "The left and right sides must partition the variables.",
                )
                .with_fix(
                    "Use the automatic side assignment.",
                    FixAction::UseAutomaticSides,
                ),
            );
            return diags;
        }
        let move_right_fix = |d: Diagnostic, vars: &VarSet| -> Diagnostic {
            let moved = self
                .right_closure(&right.union(vars).copied().collect())
                .difference(right)
                .copied()
                .collect::<VarSet>();
            let first = self.names(vars);
            let rest: Vec<String> = self.names(&moved.difference(vars).copied().collect());
            let desc = if rest.is_empty() {
                format!("Move {} to the outcome side.", join_names(&first))
            } else {
                format!(
                    "Move {} to the outcome side (Conditions 1–2 then also move {}).",
                    join_names(&first),
                    join_names(&rest)
                )
            };
            d.with_fix(
                desc,
                FixAction::MoveToRight {
                    variables: self.names(&moved),
                },
            )
        };
        let move_left_fix = |d: Diagnostic, v: VarId| -> Diagnostic {
            let set = self.left_move_closure(v, right);
            if set.iter().any(|w| outcomes.contains(w)) {
                return d;
            }
            let rest: Vec<String> = self.names(&set.iter().copied().filter(|&w| w != v).collect());
            let desc = if rest.is_empty() {
                format!("Move {} to the conditioning side.", self.name(v))
            } else {
                format!(
                    "Move {} to the conditioning side (together with {}).",
                    self.name(v),
                    join_names(&rest)
                )
            };
            d.with_fix(
                desc,
                FixAction::MoveToLeft {
                    variables: self.names(&set),
                },
            )
        };

        // Condition 5: outcomes on the right.
        let left_outcomes: VarSet = outcomes.intersection(left).copied().collect();
        if !left_outcomes.is_empty() {
            let names = self.names(&left_outcomes);
            let d = Diagnostic::error(
                codes::OUTCOME_ON_LEFT,
                format!(
                    "Query outcome{} {} {} on the conditioning side; the outcome variables of every term of the query \
                     must be on the outcome side (Condition 5).",
                    if names.len() > 1 { "s" } else { "" },
                    join_names(&names),
                    if names.len() > 1 { "are" } else { "is" }
                ),
            )
            .at("/sides")
            .with_nodes(names.clone())
            .with_theorem(theorems::PROPOSITION_3);
            let d = move_right_fix(d, &left_outcomes);
            diags.push(d.with_fix(
                "Remove the sides override and use the automatic assignment.",
                FixAction::UseAutomaticSides,
            ));
        }

        // Condition 1.
        for (i, &(a, b)) in self.edges().iter().enumerate() {
            if right.contains(&a) && left.contains(&b) {
                let (an, bn) = (self.name(a).to_string(), self.name(b).to_string());
                let d = Diagnostic::error(
                    codes::CONDITION_1,
                    format!(
                        "Edge {an} → {bn} goes from the outcome side to the conditioning side (Condition 1: every \
                         edge between the sides must point from the conditioning side to the outcome side)."
                    ),
                )
                .at(format!("/edges/{i}"))
                .with_nodes([an.clone(), bn.clone()])
                .with_edge(an.clone(), bn.clone())
                .with_theorem(theorems::CONDITION_1);
                let d = move_right_fix(d, &VarSet::from([b]));
                let d = d.with_fix(
                    format!("Delete edge {an} → {bn}."),
                    FixAction::DeleteEdge { from: an, to: bn },
                );
                diags.push(move_left_fix(d, a));
            }
        }

        // Condition 2.
        for (i, ls) in self.latent_sets().iter().enumerate() {
            let l: VarSet = ls.members.intersection(left).copied().collect();
            let r: VarSet = ls.members.intersection(right).copied().collect();
            if l.is_empty() || r.is_empty() {
                continue;
            }
            let (ln, rn) = (self.names(&l), self.names(&r));
            let d = Diagnostic::error(
                codes::CONDITION_2,
                format!(
                    "Latent set {} confounds {} on the conditioning side with {} on the outcome side (Condition 2: no \
                     unmeasured common cause may have children on both sides).",
                    latent_label(self, i),
                    join_names(&ln),
                    join_names(&rn)
                ),
            )
            .at(format!("/latent_sets/{i}"))
            .with_latent_set(i)
            .with_nodes(self.names(&ls.members))
            .with_theorem(theorems::CONDITION_2);
            let d = move_right_fix(d, &l);
            let d = d.with_fix(
                format!(
                    "Remove {} from latent set {} (assume no unmeasured confounding between {} and {}).",
                    join_names(&ln),
                    latent_label(self, i),
                    join_names(&ln),
                    join_names(&rn)
                ),
                FixAction::RemoveFromLatentSet { latent_set: i, variables: ln.clone() },
            );
            let d = match r.iter().next() {
                Some(&first) if r.len() == 1 => move_left_fix(d, first),
                _ => d,
            };
            diags.push(d);
        }
        diags
    }

    /// All diagnostics for a side assignment: Conditions 1, 2 and 5 (errors), then
    /// informational notes on the sides choice and, if the partition is admissible, on the
    /// confounding that Conditions 3–4 add (see [`Model::confounding_diff`]).
    pub fn check_sides(&self, sa: &SideAssignment) -> Vec<Diagnostic> {
        let mut diags = self.check_partition(&sa.left, &sa.right, &sa.outcomes);
        if sa.outcomes.is_empty() {
            diags.push(Diagnostic::new(
                codes::NO_OUTCOMES,
                Severity::Warning,
                "No query outcome variables are known, so the automatic side assignment is undetermined. Write a \
                 query (or mark an outcome variable) to get one.",
            ));
        }
        let auto = self.auto_sides(&sa.outcomes);
        match sa.origin {
            SideOrigin::Override if auto.right.is_subset(&sa.right) && auto.right != sa.right => {
                let extra: VarSet = sa.right.difference(&auto.right).copied().collect();
                let names = self.names(&extra);
                diags.push(
                    Diagnostic::new(
                        codes::OVERRIDE_LARGER_THAN_AUTO,
                        Severity::Info,
                        format!(
                            "The sides override puts {} on the outcome side; the automatic assignment would put {} on \
                             the conditioning side. A smaller outcome side can give tighter bounds.",
                            join_names(&names),
                            if names.len() > 1 { "them" } else { "it" }
                        ),
                    )
                    .at("/sides")
                    .with_nodes(names)
                    .with_fix("Remove the sides override and use the automatic assignment.", FixAction::UseAutomaticSides),
                );
            }
            SideOrigin::Enlarged => {
                let extra: VarSet = sa.right.difference(&auto.right).copied().collect();
                let names = self.names(&extra);
                diags.push(
                    Diagnostic::new(
                        codes::RIGHT_SIDE_ENLARGED,
                        Severity::Info,
                        format!(
                            "The outcome side was enlarged beyond the smallest admissible one by {}. Enlarging the \
                             outcome side is a valid relaxation; the bounds may be wider.",
                            join_names(&names)
                        ),
                    )
                    .with_nodes(names),
                );
            }
            _ => {}
        }
        if !diags.iter().any(Diagnostic::is_error) {
            diags.extend(self.confounding_diff(&sa.left, &sa.right).diagnostics(self));
        }
        diags
    }

    /// Admissible right sides (Conditions 1–2, with `outcomes` on the right) by brute force over
    /// all `2^n` subsets, using [`Model::check_partition`] as the oracle. A test utility, also
    /// usable to list alternatives for small models.
    pub fn admissible_right_sides_brute_force(
        &self,
        outcomes: &VarSet,
    ) -> Result<Vec<VarSet>, TooManyVariables> {
        let n = self.n_vars();
        if n > BRUTE_FORCE_MAX_VARS {
            return Err(TooManyVariables {
                n,
                max: BRUTE_FORCE_MAX_VARS,
            });
        }
        let omask: u32 = outcomes.iter().map(|&v| 1u32 << v).sum();
        let mut out = Vec::new();
        for mask in 0u32..(1u32 << n) {
            if mask & omask != omask {
                continue;
            }
            let right: VarSet = (0..n).filter(|&v| mask >> v & 1 == 1).collect();
            let left: VarSet = (0..n).filter(|&v| mask >> v & 1 == 0).collect();
            if self.check_partition(&left, &right, outcomes).is_empty() {
                out.push(right);
            }
        }
        Ok(out)
    }

    /// Admissible alternatives to the automatic right side, smallest first, at most `limit`
    /// (including the automatic one). Every admissible right side is a union of closures of
    /// single variables with the automatic one, which is how they are enumerated.
    pub fn alternative_right_sides(&self, outcomes: &VarSet, limit: usize) -> Vec<VarSet> {
        let base = self.right_closure(outcomes);
        let atoms: BTreeSet<VarSet> = (0..self.n_vars())
            .filter(|v| !base.contains(v))
            .map(|v| self.right_closure(&VarSet::from([v])))
            .collect();
        let mut seen: BTreeSet<VarSet> = BTreeSet::from([base.clone()]);
        let mut frontier = vec![base];
        let mut out = Vec::new();
        while !frontier.is_empty() && out.len() < limit {
            frontier.sort_by(|a, b| a.len().cmp(&b.len()).then(a.cmp(b)));
            let mut next = Vec::new();
            for s in frontier {
                if out.len() >= limit {
                    break;
                }
                for a in &atoms {
                    if a.is_subset(&s) {
                        continue;
                    }
                    let u: VarSet = s.union(a).copied().collect();
                    if seen.insert(u.clone()) {
                        next.push(u);
                    }
                }
                out.push(s);
            }
            frontier = next;
        }
        out.sort_by(|a, b| a.len().cmp(&b.len()).then(a.cmp(b)));
        out
    }
}

/// The ⊆-minimal sets of a family.
pub fn minimal_sets(family: &[VarSet]) -> Vec<VarSet> {
    family
        .iter()
        .filter(|s| !family.iter().any(|t| t != *s && t.is_subset(s)))
        .cloned()
        .collect()
}
