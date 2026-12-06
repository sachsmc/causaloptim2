//! The graphical validity hint for a covariate placed in the DAG (proposal §6.5).
//!
//! **This is the planner's derivation, not a proven criterion: a hint, not a guarantee.** It
//! gives sufficient conditions under which the base model (sides `L_b`, `R_b`, with the
//! per-side worst-case confounding of Conditions 3–4) still holds conditional on `S = s`, so
//! that the conditional bounds `L_s` are pointwise valid (Definition 3 of Jonzon et al. 2025)
//! and their average is valid by Proposition 1:
//!
//! * **H0 (no new structure among the base variables).** In the augmented DAG, every base
//!   variable's parents other than `S` are parents in the base DAG, and every latent set,
//!   with `S` removed, lies within one base side. Given `S = s`, an edge out of `S` is a
//!   constant input, so the base response functions are unchanged.
//! * **H1 (`S` is not post-treatment).** `S` is not a descendant of a base right-side
//!   variable; conditioning on such an `S` selects on the outcome side.
//! * **H2 (`S` opens no path between the two sides' exogenous variables).** With one node per
//!   latent set and one independent error per variable, the left-side exogenous nodes (errors
//!   of `L_b`, latent sets touching `L_b`) are d-separated from the right-side ones given `S`.
//!   This is `U_L ⫫ U_R | S` of the proposal; together with H0 it gives
//!   `L_b ⫫ (right response types) | S`, the independence the base bound relies on.
//!
//! The validity audit samples the augmented model and checks `L_s ≤ θ_s ≤ U_s` exactly; it
//! is the evidence the engine reports, and this hint is shown next to it.

use std::collections::{BTreeSet, VecDeque};

use co_model::Model;
use serde_json::{json, Value};

/// One condition of the hint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HintCheck {
    /// `h0_structure`, `h1_not_post_treatment` or `h2_dseparation`.
    pub code: &'static str,
    /// Whether it holds.
    pub holds: bool,
    /// Explanation (what holds, or the offending edge, set or path).
    pub message: String,
}

/// The graphical validity hint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    /// True if every condition holds.
    pub holds: bool,
    /// The conditions.
    pub checks: Vec<HintCheck>,
}

/// The label every report of the hint carries.
pub const HINT_LABEL: &str =
    "hint, not a guarantee (planner's derivation, proposal §6.5; unproved)";

impl Hint {
    /// JSON form, with the label.
    pub fn to_json(&self) -> Value {
        json!({
            "label": HINT_LABEL,
            "holds": self.holds,
            "checks": self.checks.iter().map(|c| json!({
                "code": c.code, "holds": c.holds, "message": c.message,
            })).collect::<Vec<_>>(),
        })
    }
}

/// A DAG with explicit latent and error nodes, for d-separation.
struct Graph {
    names: Vec<String>,
    parents: Vec<Vec<usize>>,
    children: Vec<Vec<usize>>,
}

impl Graph {
    fn add(&mut self, name: String) -> usize {
        self.names.push(name);
        self.parents.push(Vec::new());
        self.children.push(Vec::new());
        self.names.len() - 1
    }

    fn edge(&mut self, a: usize, b: usize) {
        self.parents[b].push(a);
        self.children[a].push(b);
    }

    /// A node of `ys` reachable from `xs` by an active trail given `z` (Bayes ball), with the
    /// trail, or `None` if `xs` and `ys` are d-separated given `z`.
    fn active_trail(
        &self,
        xs: &BTreeSet<usize>,
        ys: &BTreeSet<usize>,
        z: &BTreeSet<usize>,
    ) -> Option<Vec<usize>> {
        let n = self.names.len();
        // ancestors of z (z included)
        let mut anc = vec![false; n];
        let mut stack: Vec<usize> = z.iter().copied().collect();
        while let Some(v) = stack.pop() {
            if !anc[v] {
                anc[v] = true;
                stack.extend(self.parents[v].iter().copied());
            }
        }
        // states: (node, arrived from child = up)
        let idx = |v: usize, up: bool| 2 * v + usize::from(up);
        let mut prev: Vec<Option<usize>> = vec![None; 2 * n];
        let mut seen = vec![false; 2 * n];
        let mut queue = VecDeque::new();
        for &x in xs {
            seen[idx(x, true)] = true;
            queue.push_back((x, true));
        }
        while let Some((v, up)) = queue.pop_front() {
            let here = idx(v, up);
            if ys.contains(&v) && !z.contains(&v) {
                let mut trail = vec![v];
                let mut s = here;
                while let Some(p) = prev[s] {
                    trail.push(p / 2);
                    s = p;
                }
                trail.reverse();
                trail.dedup();
                return Some(trail);
            }
            let mut push = |w: usize, wup: bool, queue: &mut VecDeque<(usize, bool)>| {
                let k = idx(w, wup);
                if !seen[k] {
                    seen[k] = true;
                    prev[k] = Some(here);
                    queue.push_back((w, wup));
                }
            };
            if up {
                if !z.contains(&v) {
                    for &p in &self.parents[v] {
                        push(p, true, &mut queue);
                    }
                    for &c in &self.children[v] {
                        push(c, false, &mut queue);
                    }
                }
            } else {
                if !z.contains(&v) {
                    for &c in &self.children[v] {
                        push(c, false, &mut queue);
                    }
                }
                if anc[v] {
                    for &p in &self.parents[v] {
                        push(p, true, &mut queue);
                    }
                }
            }
        }
        None
    }
}

/// The hint for covariate `s` in the augmented model `aug`, given the base model `base` and
/// its side assignment (`left`, `right`: base variable names).
pub fn validity_hint(
    aug: &Model,
    base: &Model,
    covariate: &str,
    left: &[String],
    right: &[String],
) -> Hint {
    let mut checks = Vec::new();
    let aid = |n: &str| aug.id(n);
    let s = aid(covariate);
    let name_of = |v: usize| aug.name(v).to_string();
    let left_set: BTreeSet<&str> = left.iter().map(String::as_str).collect();
    let right_set: BTreeSet<&str> = right.iter().map(String::as_str).collect();

    // H0: parents and latent sets
    let mut h0 = Vec::new();
    for v in base.variables() {
        let (Some(av), Some(bv)) = (aid(&v.name), base.id(&v.name)) else {
            continue;
        };
        let base_pa: BTreeSet<String> = base
            .parents(bv)
            .iter()
            .map(|&p| base.name(p).to_string())
            .collect();
        for &p in aug.parents(av) {
            if Some(p) == s {
                continue;
            }
            if !base_pa.contains(aug.name(p)) {
                h0.push(format!(
                    "edge {} -> {} is in the augmented DAG but not in the base DAG",
                    aug.name(p),
                    v.name
                ));
            }
        }
    }
    for ls in aug.latent_sets() {
        let members: Vec<String> = ls
            .members
            .iter()
            .filter(|&&m| Some(m) != s)
            .map(|&m| name_of(m))
            .collect();
        if members.len() < 2 {
            continue;
        }
        let in_left = members.iter().all(|m| left_set.contains(m.as_str()));
        let in_right = members.iter().all(|m| right_set.contains(m.as_str()));
        if !in_left && !in_right {
            h0.push(format!(
                "latent set {{{}}} (without {covariate}) spans both base sides",
                members.join(", ")
            ));
        }
    }
    checks.push(HintCheck {
        code: "h0_structure",
        holds: h0.is_empty(),
        message: if h0.is_empty() {
            format!(
                "Apart from edges out of {covariate}, the augmented DAG adds no edge among the base variables, and no latent set spans both base sides."
            )
        } else {
            h0.join("; ")
        },
    });

    // H1: S not a descendant of the base right side
    let right_ids: co_model::VarSet = right.iter().filter_map(|n| aid(n)).collect();
    let desc = aug.descendants(&right_ids);
    let post = s.is_some_and(|s| desc.contains(&s) && !right_ids.contains(&s));
    checks.push(HintCheck {
        code: "h1_not_post_treatment",
        holds: !post,
        message: if post {
            format!(
                "{covariate} is a descendant of the base right side {{{}}}: conditioning on it selects on the outcome side",
                right.join(", ")
            )
        } else {
            format!(
                "{covariate} is not a descendant of the base right side {{{}}}.",
                right.join(", ")
            )
        },
    });

    // H2: d-separation of the two sides' exogenous nodes given S
    let n = aug.n_vars();
    let mut g = Graph {
        names: Vec::new(),
        parents: Vec::new(),
        children: Vec::new(),
    };
    for v in 0..n {
        g.add(name_of(v));
    }
    for &(a, b) in aug.edges() {
        g.edge(a, b);
    }
    let mut exo_l = BTreeSet::new();
    let mut exo_r = BTreeSet::new();
    for v in 0..n {
        let e = g.add(format!("e_{}", name_of(v)));
        g.edge(e, v);
        if left_set.contains(name_of(v).as_str()) {
            exo_l.insert(e);
        }
        if right_set.contains(name_of(v).as_str()) {
            exo_r.insert(e);
        }
    }
    for (i, ls) in aug.latent_sets().iter().enumerate() {
        let label = ls.name.clone().unwrap_or_else(|| format!("U{}", i + 1));
        let u = g.add(label);
        for &m in &ls.members {
            g.edge(u, m);
        }
        let touches_l = ls
            .members
            .iter()
            .any(|&m| left_set.contains(name_of(m).as_str()));
        let touches_r = ls
            .members
            .iter()
            .any(|&m| right_set.contains(name_of(m).as_str()));
        if touches_l {
            exo_l.insert(u);
        }
        if touches_r {
            exo_r.insert(u);
        }
    }
    let both: Vec<String> = exo_l
        .intersection(&exo_r)
        .map(|&u| g.names[u].clone())
        .collect();
    let z: BTreeSet<usize> = s.into_iter().collect();
    let (h2, msg) = if !both.is_empty() {
        (
            false,
            format!("latent node(s) {} touch both base sides", both.join(", ")),
        )
    } else if let Some(trail) = g.active_trail(&exo_l, &exo_r, &z) {
        (
            false,
            format!(
                "given {covariate}, the trail {} connects the left- and right-side exogenous variables",
                trail
                    .iter()
                    .map(|&v| g.names[v].clone())
                    .collect::<Vec<_>>()
                    .join(" - ")
            ),
        )
    } else {
        (
            true,
            format!(
                "Given {covariate}, the exogenous variables of the base left side are d-separated from those of the base right side (U_L ⫫ U_R | {covariate})."
            ),
        )
    };
    checks.push(HintCheck {
        code: "h2_dseparation",
        holds: h2,
        message: msg,
    });
    Hint {
        holds: checks.iter().all(|c| c.holds),
        checks,
    }
}
