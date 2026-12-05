//! Exact `OnlyR` decision by enumeration (extension A1, proposal §5; Lean `Query.OnlyR`).
//!
//! `OnlyR` says the event of an atomic query is determined by the right-side response
//! functions: `restrictR r = restrictR r' → (event r ↔ event r')`. The compiled program of each
//! event consults a statically known set of variables, so the event can only depend on the
//! left-side response functions it consults. Let `K` be those left-side variables:
//!
//! * `K = ∅`: `OnlyR` holds (this covers the paper's syntactic Conditions 5–6);
//! * otherwise, for every right-side type `γ`, the event is evaluated for every combination of
//!   response functions of the variables in `K`; `OnlyR` holds iff the value never changes.
//!
//! The enumeration ranges over the response functions remaining after the response-type
//! restrictions, i.e. over the support of the model; outside the support the query's
//! probability is not affected.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::eval::ProbProgram;
use crate::graph::Dag;
use crate::response::VarFunctions;
use crate::types::RightTypes;

/// Result of the `OnlyR` check of one probability.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OnlyRCheck {
    /// `OnlyR` holds.
    pub holds: bool,
    /// The paper's syntactic Conditions 5–6 hold (outcomes on the right; with a non-empty left
    /// side: no factual events, no left-side response function consulted, and no forced
    /// left-side variable with a left-side child).
    pub syntactic: bool,
    /// Left-side variables whose response functions the events consult.
    pub left_consulted: BTreeSet<usize>,
    /// If `OnlyR` fails: an event (index into the probability's events) whose value changes
    /// with the left-side response functions, and the left-side variables it consults.
    pub witness: Option<(usize, BTreeSet<usize>)>,
    /// The enumeration was not run because it would exceed the work limit (`holds` is then
    /// `false`).
    pub limit_exceeded: bool,
}

/// Decide `OnlyR` for one compiled probability.
pub fn check_only_r(
    prog: &ProbProgram,
    dag: &Dag,
    funcs: &[VarFunctions],
    types: &RightTypes,
    is_right: &[bool],
    max_work: u64,
) -> OnlyRCheck {
    let left_nonempty = is_right.iter().any(|r| !r);
    let consulted = prog.consulted();
    let k: Vec<usize> = consulted
        .iter()
        .copied()
        .filter(|&v| !is_right[v])
        .collect();
    let left_consulted: BTreeSet<usize> = k.iter().copied().collect();
    let outcomes_right = prog.events.iter().all(|e| is_right[e.var]);
    let syntactic = outcomes_right
        && (!left_nonempty
            || (prog.events.iter().all(|e| !e.factual)
                && k.is_empty()
                && prog.events.iter().all(|e| {
                    e.program
                        .forced()
                        .iter()
                        .all(|&f| is_right[f] || dag.children[f].iter().all(|&c| is_right[c]))
                })));
    if k.is_empty() {
        return OnlyRCheck {
            holds: true,
            syntactic,
            left_consulted,
            witness: None,
            limit_exceeded: false,
        };
    }
    let radices: Vec<usize> = k.iter().map(|&v| funcs[v].len()).collect();
    let mut work: Option<u64> = Some(types.n_types as u64 * prog.events.len().max(1) as u64);
    for &r in &radices {
        work = work.and_then(|w| w.checked_mul(r as u64));
    }
    if work.is_none_or(|w| w > max_work) {
        return OnlyRCheck {
            holds: false,
            syntactic,
            left_consulted,
            witness: None,
            limit_exceeded: true,
        };
    }
    let mut assign = vec![0u32; funcs.len()];
    let mut scratch = Vec::new();
    let n_ev = prog.events.len();
    let mut first = vec![false; n_ev];
    let mut now = vec![false; n_ev];
    for t in 0..types.n_types {
        types.fill(t, &mut assign);
        let mut cur = vec![0u32; k.len()];
        let mut first_done = false;
        loop {
            for (i, &v) in k.iter().enumerate() {
                assign[v] = cur[i];
            }
            for (e, ev) in prog.events.iter().enumerate() {
                now[e] = ev.holds(funcs, &assign, &mut scratch);
            }
            if !first_done {
                first.copy_from_slice(&now);
                first_done = true;
            } else if first.iter().all(|&b| b) != now.iter().all(|&b| b) {
                let e = (0..n_ev)
                    .find(|&e| first[e] != now[e])
                    .expect("the conjunction changed, so some event did");
                let vars: BTreeSet<usize> = prog.events[e]
                    .program
                    .consulted()
                    .into_iter()
                    .filter(|&v| !is_right[v])
                    .collect();
                return OnlyRCheck {
                    holds: false,
                    syntactic,
                    left_consulted,
                    witness: Some((e, vars)),
                    limit_exceeded: false,
                };
            }
            let mut i = 0;
            while i < cur.len() {
                cur[i] += 1;
                if (cur[i] as usize) < radices[i] {
                    break;
                }
                cur[i] = 0;
                i += 1;
            }
            if i == cur.len() {
                break;
            }
        }
    }
    OnlyRCheck {
        holds: true,
        syntactic,
        left_consulted,
        witness: None,
        limit_exceeded: false,
    }
}
