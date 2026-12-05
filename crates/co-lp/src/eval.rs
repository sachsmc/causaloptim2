//! Evaluation of counterfactual and factual events (Sachs et al. 2023 §4; Lean
//! `Query.hEval` / `evalR`) under the path-completion rule of `spec/query-language.md` §5.
//!
//! An event is compiled once into a straight-line [`Program`] and then evaluated for many
//! response-function assignments. Compilation follows Rule P literally:
//!
//! ```text
//! eval(T, r)   = r_V( h(P; T) for P in pa(V) )                      -- T has outcome V
//! h(U; C)      = w                  if (U = w) is a set argument of C
//!              = eval(T_U, r)       if T_U = U(...) is a nested argument of C
//!              = r_U( h(P; C) for P in pa(U) )   otherwise
//! ```
//!
//! The value of `U` inside context `C` depends only on `(U, C)`, so the nodes are memoised on
//! that pair: the program is linear in (number of nested terms × number of variables). This is
//! exactly `hEval A_T r V []` for the interventional matrix `A_T` the rule defines (§5.2), so the
//! **same** compiled program is used by the `OnlyR` check, by α, by the constraint rows and by
//! the response-type restrictions: the admissibility check and the construction of α cannot
//! disagree about path completion (the 1.x defect of §5.5).

use std::collections::{BTreeSet, HashMap};

use co_query::{RArg, REvent, RProb, RTerm, Span};

use crate::graph::Dag;
use crate::response::VarFunctions;

/// One node of a compiled program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    /// A forced value: the variable is set by the intervention on this path.
    Forced {
        /// The variable.
        var: usize,
        /// Its forced level.
        level: u32,
    },
    /// The variable's response function applied to its parents' node values (parents in
    /// [`Dag::parents`] order).
    Apply {
        /// The variable.
        var: usize,
        /// Node indices of the parent values.
        inputs: Vec<u32>,
    },
}

/// A compiled term or factual variable: nodes in evaluation order, the last is the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    /// Nodes; every input index is smaller than the node's own index.
    pub nodes: Vec<Node>,
}

impl Program {
    /// Evaluate under the assignment `assign[v]` = index of `v`'s response function in
    /// `funcs[v]`. `scratch` is reused between calls.
    #[inline]
    pub fn eval(&self, funcs: &[VarFunctions], assign: &[u32], scratch: &mut Vec<u32>) -> u32 {
        scratch.clear();
        for node in &self.nodes {
            let v = match node {
                Node::Forced { level, .. } => *level,
                Node::Apply { var, inputs } => {
                    let vf = &funcs[*var];
                    let mut k = 0usize;
                    for (i, &inp) in inputs.iter().enumerate() {
                        k += scratch[inp as usize] as usize * vf.strides[i];
                    }
                    vf.output(assign[*var] as usize, k)
                }
            };
            scratch.push(v);
        }
        *scratch.last().expect("non-empty program")
    }

    /// Variables whose response function the program consults (the `Apply` nodes).
    pub fn consulted(&self) -> BTreeSet<usize> {
        self.nodes
            .iter()
            .filter_map(|n| match n {
                Node::Apply { var, .. } => Some(*var),
                Node::Forced { .. } => None,
            })
            .collect()
    }

    /// Variables that are forced somewhere in the program (rows of `A` that are not `∅`).
    pub fn forced(&self) -> BTreeSet<usize> {
        self.nodes
            .iter()
            .filter_map(|n| match n {
                Node::Forced { var, .. } => Some(*var),
                Node::Apply { .. } => None,
            })
            .collect()
    }
}

struct Compiler<'a> {
    dag: &'a Dag,
    nodes: Vec<Node>,
    memo: HashMap<(usize, usize), u32>,
    n_ctx: usize,
}

impl Compiler<'_> {
    fn push(&mut self, n: Node) -> u32 {
        self.nodes.push(n);
        (self.nodes.len() - 1) as u32
    }

    /// `eval(T)`: a fresh context for `T`, then the outcome's response function.
    fn term(&mut self, t: &RTerm) -> u32 {
        let c = self.n_ctx;
        self.n_ctx += 1;
        self.apply(t.var.0, t, c)
    }

    fn apply(&mut self, u: usize, ctx: &RTerm, c: usize) -> u32 {
        let inputs: Vec<u32> = self.dag.parents[u]
            .clone()
            .into_iter()
            .map(|p| self.h(p, ctx, c))
            .collect();
        self.push(Node::Apply { var: u, inputs })
    }

    fn h(&mut self, u: usize, ctx: &RTerm, c: usize) -> u32 {
        if let Some(&n) = self.memo.get(&(c, u)) {
            return n;
        }
        let arg = ctx.args.iter().find(|a| a.var().0 == u);
        let n = match arg {
            Some(RArg::Set { level, .. }) => self.push(Node::Forced {
                var: u,
                level: *level,
            }),
            Some(RArg::Nested(t)) => self.term(t),
            Some(RArg::Forall { .. }) => {
                panic!("level quantifiers must be instantiated before compilation")
            }
            None => self.apply(u, ctx, c),
        };
        self.memo.insert((c, u), n);
        n
    }
}

/// Compile a counterfactual term under Rule P.
pub fn compile_term(dag: &Dag, t: &RTerm) -> Program {
    let mut c = Compiler {
        dag,
        nodes: Vec::new(),
        memo: HashMap::new(),
        n_ctx: 0,
    };
    c.term(t);
    Program { nodes: c.nodes }
}

/// Compile the factual value of `v` (`evalR`: no intervention anywhere).
pub fn compile_factual(dag: &Dag, v: usize) -> Program {
    compile_term(
        dag,
        &RTerm {
            var: co_query::VarId(v),
            args: Vec::new(),
            span: Span::DUMMY,
        },
    )
}

/// A compiled event `V(…) = v` or `V = v`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventProgram {
    /// The outcome variable.
    pub var: usize,
    /// True for a factual event.
    pub factual: bool,
    /// The compiled value.
    pub program: Program,
    /// The required level.
    pub level: u32,
}

impl EventProgram {
    /// Compile one resolved event.
    pub fn compile(dag: &Dag, e: &REvent) -> EventProgram {
        match e {
            REvent::Counterfactual { term, level, .. } => EventProgram {
                var: term.var.0,
                factual: false,
                program: compile_term(dag, term),
                level: *level,
            },
            REvent::Factual { var, level, .. } => EventProgram {
                var: var.0,
                factual: true,
                program: compile_factual(dag, var.0),
                level: *level,
            },
        }
    }

    /// True if the event holds under the assignment.
    #[inline]
    pub fn holds(&self, funcs: &[VarFunctions], assign: &[u32], scratch: &mut Vec<u32>) -> bool {
        self.program.eval(funcs, assign, scratch) == self.level
    }
}

/// A compiled `p{…}`: the conjunction of its events (Lean `AtomicQuery.event`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbProgram {
    /// The events.
    pub events: Vec<EventProgram>,
}

impl ProbProgram {
    /// Compile a resolved probability.
    pub fn compile(dag: &Dag, p: &RProb) -> ProbProgram {
        ProbProgram {
            events: p
                .events
                .iter()
                .map(|e| EventProgram::compile(dag, e))
                .collect(),
        }
    }

    /// True if every event holds.
    #[inline]
    pub fn holds(&self, funcs: &[VarFunctions], assign: &[u32], scratch: &mut Vec<u32>) -> bool {
        self.events.iter().all(|e| e.holds(funcs, assign, scratch))
    }

    /// Union of the variables consulted by the events.
    pub fn consulted(&self) -> BTreeSet<usize> {
        self.events
            .iter()
            .flat_map(|e| e.program.consulted())
            .collect()
    }
}
