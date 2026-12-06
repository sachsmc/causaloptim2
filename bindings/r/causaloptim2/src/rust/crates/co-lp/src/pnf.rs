//! Parent-normal form (the expanded query, `spec/query-language.md` §5.3), the interventional
//! matrix of a term (§5.2, Lean `Query.Intervention`), and warning W107.

use std::collections::BTreeMap;

use co_query::{LinearForm, RArg, REvent, RLinTerm, RProb, RTerm, Span, VarId};

use crate::graph::Dag;

fn sort_args(args: &mut [RArg], dag: &Dag) {
    args.sort_by(|a, b| dag.names[a.var().0].cmp(&dag.names[b.var().0]));
}

/// `relevant(C, P)`: the arguments of `ctx` whose variable has a directed path to `target`
/// whose interior avoids every argument variable of `ctx`.
fn relevant(ctx: &RTerm, target: usize, dag: &Dag) -> Vec<RArg> {
    let mut blocked = vec![false; dag.n()];
    for a in &ctx.args {
        blocked[a.var().0] = true;
    }
    ctx.args
        .iter()
        .filter(|a| dag.path_avoiding(a.var().0, target, &blocked))
        .cloned()
        .collect()
}

/// `PNF(C)`: every argument of every term becomes a parent of that term's outcome, in ASCII
/// order of names. A result without arguments means the variable keeps its natural value
/// (`eval` is preserved; `tools/complete.py` is the reference).
pub fn pnf_term(t: &RTerm, dag: &Dag) -> RTerm {
    let v = t.var.0;
    let mut parents = dag.parents[v].clone();
    parents.sort_by(|&a, &b| dag.names[a].cmp(&dag.names[b]));
    let mut args = Vec::new();
    for p in parents {
        match t.args.iter().find(|a| a.var().0 == p) {
            Some(RArg::Nested(inner)) => args.push(RArg::Nested(pnf_term(inner, dag))),
            Some(a) => args.push(a.clone()),
            None => {
                let rel = relevant(t, p, dag);
                if !rel.is_empty() {
                    let span = rel
                        .iter()
                        .map(RArg::span)
                        .reduce(Span::join)
                        .unwrap_or(t.span);
                    let mut rel = rel;
                    sort_args(&mut rel, dag);
                    let sub = RTerm {
                        var: VarId(p),
                        args: rel,
                        span,
                    };
                    args.push(RArg::Nested(pnf_term(&sub, dag)));
                }
            }
        }
    }
    sort_args(&mut args, dag);
    RTerm {
        var: t.var,
        args,
        span: t.span,
    }
}

/// PNF of every event; a counterfactual whose PNF has no arguments becomes factual.
pub fn pnf_prob(p: &RProb, dag: &Dag) -> RProb {
    let mut events: Vec<REvent> = Vec::new();
    for e in &p.events {
        let ne = match e {
            REvent::Counterfactual { term, level, span } => {
                let t = pnf_term(term, dag);
                if t.args.is_empty() {
                    REvent::Factual {
                        var: t.var,
                        level: *level,
                        span: *span,
                    }
                } else {
                    REvent::Counterfactual {
                        term: t,
                        level: *level,
                        span: *span,
                    }
                }
            }
            f @ REvent::Factual { .. } => f.clone(),
        };
        if !events.contains(&ne) {
            events.push(ne);
        }
    }
    RProb {
        events,
        span: p.span,
    }
}

/// PNF of every probability of a linear form (coefficients, parameters and constant kept).
pub fn pnf_form(f: &LinearForm, dag: &Dag) -> LinearForm {
    LinearForm {
        terms: f
            .terms
            .iter()
            .map(|t| RLinTerm {
                coefficient: t.coefficient.clone(),
                prob: pnf_prob(&t.prob, dag),
            })
            .collect(),
        parameters: f.parameters.clone(),
        constant: f.constant.clone(),
    }
}

/// An argument that is not an ancestor of its term's outcome (W107).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IneffectiveArg {
    /// The argument variable.
    pub var: usize,
    /// The term's outcome.
    pub outcome: usize,
    /// Span of the argument.
    pub span: Span,
}

/// All arguments, at any nesting depth, whose variable is not an ancestor of the outcome of
/// the term they are written in.
pub fn ineffective_args(t: &RTerm, dag: &Dag, out: &mut Vec<IneffectiveArg>) {
    let anc = dag.ancestors_of(t.var.0);
    for a in &t.args {
        let v = a.var().0;
        if !anc[v] {
            out.push(IneffectiveArg {
                var: v,
                outcome: t.var.0,
                span: a.span(),
            });
        }
        if let RArg::Nested(inner) = a {
            ineffective_args(inner, dag, out);
        }
    }
}

/// The interventional matrix `A_T` of a term (§5.2): every forced entry
/// `(variable, path, level)`, where `path` lists the nodes from the variable's child down to
/// the outcome (Lean `Query.Intervention`). Entries that are never reached are omitted.
pub fn interventional_matrix(t: &RTerm, dag: &Dag) -> BTreeMap<(usize, Vec<usize>), u32> {
    let mut a = BTreeMap::new();
    fn walk(
        u: usize,
        path: &[usize],
        ctx: &RTerm,
        dag: &Dag,
        out: &mut BTreeMap<(usize, Vec<usize>), u32>,
    ) {
        for &p in &dag.parents[u] {
            let mut p2 = Vec::with_capacity(path.len() + 1);
            p2.push(u);
            p2.extend_from_slice(path);
            match ctx.args.iter().find(|x| x.var().0 == p) {
                Some(RArg::Set { level, .. }) => {
                    out.insert((p, p2), *level);
                }
                Some(RArg::Nested(inner)) => walk(p, &p2, inner, dag, out),
                Some(RArg::Forall { .. }) => {
                    panic!("level quantifiers must be instantiated first")
                }
                None => walk(p, &p2, ctx, dag, out),
            }
        }
    }
    walk(t.var.0, &[], t, dag, &mut a);
    a
}
