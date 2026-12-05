//! Joint right-side response types (a mixed-radix product of the per-variable response
//! functions, filtered by joint response-type restrictions) and the compiled response-type
//! constraints.

use std::collections::BTreeSet;

use co_query::{RArg, RRhs, RTerm, Rel};

use crate::eval::{compile_term, Program};
use crate::graph::Dag;
use crate::response::VarFunctions;

/// Right-hand side of one instance of a response-type restriction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RtRhs {
    /// A compiled term.
    Term(Program),
    /// A level.
    Level(u32),
}

/// A compiled response-type restriction (`spec/query-language.md` §6.1): every instance of
/// the level quantifiers must satisfy `lhs REL rhs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RtConstraint {
    /// Index into the `.cobound` `constraints` (or `usize::MAX` for a monotone edge).
    pub index: usize,
    /// Instances: `(lhs, rel, rhs)`.
    pub instances: Vec<(Program, Rel, RtRhs)>,
    /// Variables whose response functions the restriction depends on.
    pub support: BTreeSet<usize>,
}

fn instantiate(t: &RTerm, binding: &[(usize, u32)]) -> RTerm {
    RTerm {
        var: t.var,
        args: t
            .args
            .iter()
            .map(|a| match a {
                RArg::Forall { var, bound, span } => RArg::Set {
                    var: *var,
                    level: binding
                        .iter()
                        .find(|(b, _)| *b == bound.0)
                        .map(|(_, l)| *l)
                        .expect("bound variable has a level"),
                    span: *span,
                },
                RArg::Nested(inner) => RArg::Nested(instantiate(inner, binding)),
                s @ RArg::Set { .. } => s.clone(),
            })
            .collect(),
        span: t.span,
    }
}

fn collect_bounds(t: &RTerm, dag: &Dag, out: &mut Vec<(usize, u32)>) {
    for a in &t.args {
        match a {
            RArg::Forall { var, bound, .. } => {
                let l = dag.levels[var.0];
                match out.iter_mut().find(|(b, _)| *b == bound.0) {
                    Some(e) => e.1 = e.1.min(l),
                    None => out.push((bound.0, l)),
                }
            }
            RArg::Nested(inner) => collect_bounds(inner, dag, out),
            RArg::Set { .. } => {}
        }
    }
}

impl RtConstraint {
    /// Compile `lhs REL rhs`, expanding the paired level quantifiers.
    pub fn compile(dag: &Dag, index: usize, lhs: &RTerm, rel: Rel, rhs: &RRhs) -> RtConstraint {
        let mut bounds = Vec::new();
        collect_bounds(lhs, dag, &mut bounds);
        if let RRhs::Term(t) = rhs {
            collect_bounds(t, dag, &mut bounds);
        }
        let mut instances = Vec::new();
        let mut support = BTreeSet::new();
        let mut cur = vec![0u32; bounds.len()];
        loop {
            let binding: Vec<(usize, u32)> =
                bounds.iter().zip(&cur).map(|((b, _), &l)| (*b, l)).collect();
            let lp = compile_term(dag, &instantiate(lhs, &binding));
            support.extend(lp.consulted());
            let rp = match rhs {
                RRhs::Term(t) => {
                    let p = compile_term(dag, &instantiate(t, &binding));
                    support.extend(p.consulted());
                    RtRhs::Term(p)
                }
                RRhs::Level { level } => RtRhs::Level(*level),
            };
            instances.push((lp, rel, rp));
            // next binding
            let mut i = 0;
            loop {
                if i == cur.len() {
                    return RtConstraint {
                        index,
                        instances,
                        support,
                    };
                }
                cur[i] += 1;
                if cur[i] < bounds[i].1 {
                    break;
                }
                cur[i] = 0;
                i += 1;
            }
        }
    }

    /// True if every instance holds under the assignment.
    pub fn holds(&self, funcs: &[VarFunctions], assign: &[u32], scratch: &mut Vec<u32>) -> bool {
        self.instances.iter().all(|(l, rel, r)| {
            let a = l.eval(funcs, assign, scratch);
            let b = match r {
                RtRhs::Term(p) => p.eval(funcs, assign, scratch),
                RtRhs::Level(v) => *v,
            };
            rel.holds(a, b)
        })
    }
}

/// The joint right-side response types: one function index per right-side variable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RightTypes {
    /// The right-side variables, ascending (declaration order).
    pub rvars: Vec<usize>,
    /// Flat table: type `t` uses function `types[t * rvars.len() + i]` of `rvars[i]`.
    types: Vec<u32>,
    /// Number of types.
    pub n_types: usize,
    /// Number of types before the joint restrictions (the product of the per-variable counts).
    pub n_product: u64,
}

/// Too many response types to enumerate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TooManyTypes {
    /// The size of the product, or `None` if it overflows.
    pub count: Option<u64>,
}

impl RightTypes {
    /// Enumerate the product of the per-variable functions of `rvars` (first variable varying
    /// fastest), keeping the types that satisfy every `joint` restriction. Left-side variables
    /// are assigned their first function (joint restrictions only involve right-side ones).
    pub fn enumerate(
        funcs: &[VarFunctions],
        rvars: Vec<usize>,
        joint: &[&RtConstraint],
        max_types: u64,
    ) -> Result<RightTypes, TooManyTypes> {
        let radices: Vec<usize> = rvars.iter().map(|&v| funcs[v].len()).collect();
        let mut count: Option<u64> = Some(1);
        for &r in &radices {
            count = count.and_then(|c| c.checked_mul(r as u64));
        }
        let n_product = match count {
            Some(c) if c <= max_types => c,
            other => return Err(TooManyTypes { count: other }),
        };
        let k = rvars.len();
        let mut types = Vec::with_capacity(n_product as usize * k);
        let mut assign = vec![0u32; funcs.len()];
        let mut scratch = Vec::new();
        let mut cur = vec![0u32; k];
        let mut n_types = 0usize;
        if n_product > 0 {
            loop {
                for (i, &v) in rvars.iter().enumerate() {
                    assign[v] = cur[i];
                }
                if joint
                    .iter()
                    .all(|c| c.holds(funcs, &assign, &mut scratch))
                {
                    types.extend_from_slice(&cur);
                    n_types += 1;
                }
                let mut i = 0;
                while i < k {
                    cur[i] += 1;
                    if (cur[i] as usize) < radices[i] {
                        break;
                    }
                    cur[i] = 0;
                    i += 1;
                }
                if i == k {
                    break;
                }
            }
        }
        Ok(RightTypes {
            rvars,
            types,
            n_types,
            n_product,
        })
    }

    /// The function indices of type `t`, one per right-side variable.
    #[inline]
    pub fn get(&self, t: usize) -> &[u32] {
        let k = self.rvars.len();
        &self.types[t * k..(t + 1) * k]
    }

    /// Write type `t` into an assignment vector (indexed by variable).
    #[inline]
    pub fn fill(&self, t: usize, assign: &mut [u32]) {
        for (i, &v) in self.rvars.iter().enumerate() {
            assign[v] = self.get(t)[i];
        }
    }
}
