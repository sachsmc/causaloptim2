//! The construction stage end to end: parse and resolve the query and constraints, choose the
//! sides (relaxing them when `OnlyR` fails and the sides are automatic), enumerate and prune
//! the response types, decide `OnlyR`, and build `P`, α, `B`/`d` and the merged columns.

use std::collections::{BTreeMap, BTreeSet};

use co_model::{Model, ModelUsed, SideAssignment, SideOrigin, VarSet};
use co_query::{
    LinearForm, REvent, RProb, Rational, ResolvedConstraint, ResolvedQuery, Vocabulary,
};
use serde::Serialize;

use crate::diag::{codes, CompileError, Diagnostic, Severity};
use crate::eval::ProbProgram;
use crate::graph::{vocabulary, Dag};
use crate::matrices::{
    build_p, combine, configs, indicator, pooled_left_variables, Affine, ConstraintRow, Objective,
    ObjectiveTerm, Observable, RowRel,
};
use crate::merge::{ColumnMerge, LinearProblem};
use crate::onlyr::{check_only_r, OnlyRCheck};
use crate::pnf::{ineffective_args, pnf_form, pnf_prob};
use crate::response::{VarFunctions, VariableFunctions};
use crate::types::{RightTypes, RtConstraint};

/// Options of [`compile`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileOptions {
    /// Merge identical columns of `[P; B; α]` (the merged problem is [`Compiled::problem`]).
    pub merge_columns: bool,
    /// When the sides are automatic (no `sides` override) and a probability fails `OnlyR` or
    /// a constraint involves left-side response functions, enlarge the right side (a valid
    /// relaxation, proposal §3.3) instead of failing with `Q120` / `L201`.
    pub relax_sides: bool,
    /// Maximum number of right-side response types (product before joint restrictions).
    pub max_response_types: u64,
    /// Maximum number of event evaluations of one `OnlyR` enumeration.
    pub max_only_r_work: u64,
}

impl Default for CompileOptions {
    fn default() -> Self {
        CompileOptions {
            merge_columns: true,
            relax_sides: true,
            max_response_types: 1 << 22,
            max_only_r_work: 1 << 32,
        }
    }
}

/// The `OnlyR` result of one probability of the query or of a probability constraint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProbCheck {
    /// `/query` or `/constraints/<i>`.
    pub path: String,
    /// Index of the probability in its linear form (for constraints: left-hand side terms
    /// first, then right-hand side terms).
    pub term: usize,
    /// The probability as written (resolved, canonical).
    pub text: String,
    /// The probability in expanded form (parent-normal form).
    pub expanded: String,
    /// The decision.
    #[serde(flatten)]
    pub check: OnlyRCheck,
}

/// The result of the construction stage.
#[derive(Clone, Debug)]
pub struct Compiled {
    /// The DAG.
    pub dag: Dag,
    /// The vocabulary (variables in declaration order).
    pub vocab: Vocabulary,
    /// The partition used.
    pub sides: SideAssignment,
    /// The `model_used` object with `n_response_types` and `n_observables` filled in.
    pub model_used: ModelUsed,
    /// The query after shorthand expansion and path completion (parent-normal form).
    pub query_expanded: Option<String>,
    /// Each constraint in expanded form.
    pub constraints_expanded: Vec<String>,
    /// The remaining response functions of every variable (both sides).
    pub functions: Vec<VarFunctions>,
    /// The right-side response types (columns of the unmerged problem).
    pub types: RightTypes,
    /// The problem over all response types.
    pub full: LinearProblem,
    /// Column groups, if merging was requested.
    pub merge: Option<ColumnMerge>,
    /// The problem over the merged columns, if merging was requested.
    pub merged: Option<LinearProblem>,
    /// `OnlyR` per probability.
    pub only_r: Vec<ProbCheck>,
    /// Observables that are zero under the model (dropped from `P`).
    pub structural_zeros: Vec<Observable>,
    /// Sharpness reason codes (bound-result schema): the side-structure codes plus
    /// `only_r_holds` when a probability satisfies `OnlyR` but not the syntactic Conditions
    /// 5–6.
    pub sharpness_reasons: Vec<String>,
    /// The relaxation report (card X3): what the merge of Conditions 3–4 and any enlargement of
    /// the right side relaxed, and the resulting guarantee label.
    pub relaxation: co_model::RelaxationReport,
    /// Warnings and information.
    pub diagnostics: Vec<Diagnostic>,
}

impl Compiled {
    /// The problem handed to the solver: merged if merging was requested.
    pub fn problem(&self) -> &LinearProblem {
        self.merged.as_ref().unwrap_or(&self.full)
    }

    /// `is_right[v]`.
    pub fn is_right(&self) -> Vec<bool> {
        (0..self.dag.n())
            .map(|v| self.sides.right.contains(&v))
            .collect()
    }

    /// The 1.x `q` name of response type `t` (`q<i>_<j>…`, digits = 1.x function indices of
    /// the right-side variables in declaration order).
    pub fn name_1x(&self, t: usize) -> String {
        let is_right = self.is_right();
        let idx: Vec<String> = self
            .types
            .rvars
            .iter()
            .zip(self.types.get(t))
            .map(|(&v, &f)| {
                self.functions[v]
                    .index_1x(f as usize, &is_right)
                    .to_string()
            })
            .collect();
        format!("q{}", idx.join("_"))
    }

    /// The response-type table (D11): the remaining functions of every right-side variable and
    /// one row per (unmerged) response type.
    pub fn response_type_table(&self) -> ResponseTypeTable {
        let is_right = self.is_right();
        let variables = self
            .types
            .rvars
            .iter()
            .map(|&v| {
                let vf = &self.functions[v];
                VariableFunctions {
                    variable: self.dag.names[v].clone(),
                    parents: vf
                        .parents
                        .iter()
                        .map(|&p| self.dag.names[p].clone())
                        .collect(),
                    functions: (0..vf.len())
                        .map(|f| vf.function_desc(f, &self.dag, &is_right))
                        .collect(),
                }
            })
            .collect();
        let types = (0..self.types.n_types)
            .map(|t| TypeRow {
                name: self.full.column_names[t].clone(),
                name_1x: self.name_1x(t),
                functions: self.types.get(t).to_vec(),
                merged_column: self.merge.as_ref().map(|m| m.column_of[t]),
            })
            .collect();
        ResponseTypeTable { variables, types }
    }
}

/// The response-type table (`spec/api.md` §6 `response_types`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ResponseTypeTable {
    /// The right-side variables and their remaining response functions.
    pub variables: Vec<VariableFunctions>,
    /// One row per response type.
    pub types: Vec<TypeRow>,
}

/// One response type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TypeRow {
    /// Readable name.
    pub name: String,
    /// causaloptim 1.x name.
    pub name_1x: String,
    /// Function index (into [`VariableFunctions::functions`]) of each right-side variable.
    pub functions: Vec<u32>,
    /// The merged column holding this type, if merging was requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merged_column: Option<usize>,
}

fn event_text(p: &RProb, i: usize, vocab: &Vocabulary) -> String {
    p.to_ast(vocab).events[i].to_string()
}

fn prob_text(p: &RProb, vocab: &Vocabulary) -> String {
    p.to_ast(vocab).to_string()
}

fn form_outcomes(f: &LinearForm, out: &mut VarSet) {
    for t in &f.terms {
        for e in &t.prob.events {
            out.insert(match e {
                REvent::Counterfactual { term, .. } => term.var.0,
                REvent::Factual { var, .. } => var.0,
            });
        }
    }
}

fn names(dag: &Dag, s: impl IntoIterator<Item = usize>) -> Vec<String> {
    let mut v: Vec<String> = s.into_iter().map(|x| dag.names[x].clone()).collect();
    v.sort();
    v
}

/// `M103` (an outcome on the conditioning side) also fires for the outcomes of experimental
/// arms, which join the query outcomes in the side check. Name the arms whose observed
/// variables are on the conditioning side, so the message does not blame the query alone.
fn name_arm_outcomes(mut d: Diagnostic, arm_cells: &[ArmCell], dag: &Dag) -> Diagnostic {
    if d.code != co_model::diag::codes::OUTCOME_ON_LEFT {
        return d;
    }
    let mut owners: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for c in arm_cells {
        let mut vs = VarSet::new();
        form_outcomes(&c.query.form, &mut vs);
        for v in vs {
            if d.nodes.contains(&dag.names[v]) {
                owners
                    .entry(c.arm)
                    .or_default()
                    .insert(dag.names[v].clone());
            }
        }
    }
    if owners.is_empty() {
        return d;
    }
    let what: Vec<String> = owners
        .iter()
        .map(|(a, vs)| {
            format!(
                "/observation/arms/{a} observes {}",
                vs.iter().cloned().collect::<Vec<_>>().join(", ")
            )
        })
        .collect();
    if let Some(rest) = d.message.strip_prefix("Query outcome") {
        d.message = format!("Outcome{rest}");
    }
    d.message.push_str(&format!(
        " The outcomes of experimental arms count too: {}. An arm may only observe outcome-side variables.",
        what.join("; ")
    ));
    d
}

fn join_names(v: &[String]) -> String {
    match v.len() {
        0 => String::new(),
        1 => v[0].clone(),
        _ => format!("{} and {}", v[..v.len() - 1].join(", "), v[v.len() - 1]),
    }
}

/// One probability to check and evaluate: where it comes from and its compiled program.
struct ProbItem<'a> {
    path: String,
    term: usize,
    prob: &'a RProb,
    program: ProbProgram,
}

fn fail(mut diags: Vec<Diagnostic>) -> CompileError {
    diags.sort_by_key(|d| d.severity);
    CompileError { diagnostics: diags }
}

/// Readable name of a response type: one `V: …` part per right-side variable.
fn type_name(dag: &Dag, funcs: &[VarFunctions], types: &RightTypes, t: usize) -> String {
    types
        .rvars
        .iter()
        .zip(types.get(t))
        .map(|(&v, &f)| {
            let vf = &funcs[v];
            let f = f as usize;
            let body = match vf.label(f) {
                Some(l) => l.to_string(),
                None if vf.parents.is_empty() => vf.output(f, 0).to_string(),
                None => vf
                    .outputs(f)
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(""),
            };
            format!("{}:{body}", dag.names[v])
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// One cell `p{O(V = v) = o}` of an experimental arm.
struct ArmCell {
    /// Index of the arm in [`co_model::Observation::arms`].
    arm: usize,
    /// The observed levels `o`, by name.
    event: BTreeMap<String, u32>,
    /// The intervention `V = v`, by name.
    intervention: BTreeMap<String, u32>,
    /// The cell as a resolved probability.
    query: ResolvedQuery,
}

/// The cells of every experimental arm, parsed as probabilities `p{O1(V = v) = o1; …}` (path
/// completion and `OnlyR` then apply as to the query).
fn arm_cells(
    model: &Model,
    dag: &Dag,
    vocab: &Vocabulary,
    diags: &mut Vec<Diagnostic>,
) -> Vec<ArmCell> {
    let mut out = Vec::new();
    for (a, arm) in model.observation().arms.iter().enumerate() {
        let path = format!("/observation/arms/{a}");
        let obs: Vec<usize> = arm.observe.iter().copied().collect();
        let (n, _) = configs(&obs, dag);
        let args = arm
            .intervention
            .iter()
            .map(|(&v, &l)| format!("{} = {l}", dag.names[v]))
            .collect::<Vec<_>>()
            .join(", ");
        let intervention: BTreeMap<String, u32> = arm
            .intervention
            .iter()
            .map(|(&v, &l)| (dag.names[v].clone(), l))
            .collect();
        for c in 0..n {
            let mut x = c;
            let mut event = BTreeMap::new();
            let mut parts = Vec::with_capacity(obs.len());
            for &v in &obs {
                let lv = (x % dag.levels[v] as usize) as u32;
                x /= dag.levels[v] as usize;
                event.insert(dag.names[v].clone(), lv);
                parts.push(format!("{}({args}) = {lv}", dag.names[v]));
            }
            let src = format!("p{{{}}}", parts.join("; "));
            let an = co_query::analyze_query(&src, Some(vocab));
            diags.extend(
                an.diagnostics
                    .into_iter()
                    .map(|d| Diagnostic::from_query(d, &path)),
            );
            if let Some(query) = an.resolved {
                out.push(ArmCell {
                    arm: a,
                    event,
                    intervention: intervention.clone(),
                    query,
                });
            }
        }
    }
    out
}

/// Build the linear program of a model.
pub fn compile(model: &Model, opts: &CompileOptions) -> Result<Compiled, CompileError> {
    let dag = Dag::from_model(model);
    let vocab = vocabulary(model);
    let mut diags: Vec<Diagnostic> = Vec::new();

    // ---- 1. parse and resolve ---------------------------------------------------------
    let query: Option<ResolvedQuery> = match model.query() {
        Some(src) => {
            let a = co_query::analyze_query(src, Some(&vocab));
            diags.extend(
                a.diagnostics
                    .into_iter()
                    .map(|d| Diagnostic::from_query(d, "/query")),
            );
            a.resolved
        }
        None => None,
    };
    let mut constraints: Vec<(usize, ResolvedConstraint)> = Vec::new();
    for (i, src) in model.constraints().iter().enumerate() {
        let path = format!("/constraints/{i}");
        let a = co_query::analyze_constraint(src, Some(&vocab));
        diags.extend(
            a.diagnostics
                .into_iter()
                .map(|d| Diagnostic::from_query(d, &path)),
        );
        if let Some(c) = a.resolved {
            constraints.push((i, c));
        }
    }
    if diags.iter().any(Diagnostic::is_error) {
        return Err(fail(diags));
    }

    // ---- 1b. experimental arms: one probability per cell `p{O(V = v) = o}` ---------------
    let arm_cells = arm_cells(model, &dag, &vocab, &mut diags);
    if diags.iter().any(Diagnostic::is_error) {
        return Err(fail(diags));
    }

    // ---- 2. W107, expanded forms, programs (side-independent) -------------------------
    let mut w107 = Vec::new();
    let visit_form = |f: &LinearForm, path: &str, w107: &mut Vec<Diagnostic>| {
        for t in &f.terms {
            for e in &t.prob.events {
                if let REvent::Counterfactual { term, .. } = e {
                    let mut out = Vec::new();
                    ineffective_args(term, &dag, &mut out);
                    for ia in out {
                        w107.push(
                            Diagnostic::new(
                                codes::INEFFECTIVE_ARGUMENT,
                                Severity::Warning,
                                format!(
                                    "{} is not an ancestor of {}, so the argument has no effect; it is dropped.",
                                    dag.names[ia.var], dag.names[ia.outcome]
                                ),
                            )
                            .at(path)
                            .with_span(ia.span)
                            .with_nodes([dag.names[ia.var].clone()]),
                        );
                    }
                }
            }
        }
    };
    if let Some(q) = &query {
        visit_form(&q.form, "/query", &mut w107);
    }
    for (i, c) in &constraints {
        if let ResolvedConstraint::Probability { lhs, rhs, .. } = c {
            let path = format!("/constraints/{i}");
            visit_form(lhs, &path, &mut w107);
            visit_form(rhs, &path, &mut w107);
        }
    }
    // one cell per arm suffices: every cell of an arm has the same arguments
    let mut seen_arm = BTreeSet::new();
    for c in &arm_cells {
        if seen_arm.insert(c.arm) {
            visit_form(
                &c.query.form,
                &format!("/observation/arms/{}", c.arm),
                &mut w107,
            );
        }
    }
    diags.extend(w107);

    let query_expanded = query
        .as_ref()
        .map(|q| pnf_form(&q.form, &dag).print(&vocab));
    let mut constraints_expanded = Vec::new();
    for (_, c) in &constraints {
        constraints_expanded.push(match c {
            ResolvedConstraint::Probability { lhs, rel, rhs, .. } => format!(
                "{} {} {}",
                pnf_form(lhs, &dag).print(&vocab),
                rel.as_str(),
                pnf_form(rhs, &dag).print(&vocab)
            ),
            other => other.print(&vocab),
        });
    }

    let mut items: Vec<ProbItem> = Vec::new();
    if let Some(q) = &query {
        for (k, t) in q.form.terms.iter().enumerate() {
            items.push(ProbItem {
                path: "/query".into(),
                term: k,
                prob: &t.prob,
                program: ProbProgram::compile(&dag, &t.prob),
            });
        }
    }
    let mut prob_constraints = Vec::new();
    let mut rt_constraints = Vec::new();
    for (i, c) in &constraints {
        match c {
            ResolvedConstraint::Probability { lhs, rel, rhs, .. } => {
                let path = format!("/constraints/{i}");
                for (k, t) in lhs.terms.iter().chain(rhs.terms.iter()).enumerate() {
                    items.push(ProbItem {
                        path: path.clone(),
                        term: k,
                        prob: &t.prob,
                        program: ProbProgram::compile(&dag, &t.prob),
                    });
                }
                prob_constraints.push((*i, lhs, *rel, rhs));
            }
            ResolvedConstraint::ResponseType { lhs, rel, rhs, .. } => {
                rt_constraints.push(RtConstraint::compile(&dag, *i, lhs, *rel, rhs));
            }
        }
    }
    let n_before_arms = items.len();
    for (k, c) in arm_cells.iter().enumerate() {
        let prob = &c.query.form.terms[0].prob;
        items.push(ProbItem {
            path: format!("/observation/arms/{}", c.arm),
            term: k,
            prob,
            program: ProbProgram::compile(&dag, prob),
        });
    }

    // ---- 3. per-variable response functions (side-independent pruning) ---------------
    let mut funcs: Vec<VarFunctions> = Vec::with_capacity(dag.n());
    for v in 0..dag.n() {
        match VarFunctions::all(&dag, v) {
            Ok(vf) => funcs.push(vf),
            Err(e) => {
                diags.push(Diagnostic::error(
                    codes::TOO_LARGE,
                    format!(
                        "{} has {} response functions ({} levels, {} parent configurations); the limit is {}.",
                        dag.names[v],
                        e.count.map_or_else(|| "more than 2^64".to_string(), |c| c.to_string()),
                        dag.levels[v],
                        dag.parents[v].iter().map(|&p| dag.levels[p] as u64).product::<u64>(),
                        crate::response::MAX_FUNCTIONS_PER_VARIABLE
                    ),
                ).with_nodes([dag.names[v].clone()]));
                return Err(fail(diags));
            }
        }
    }
    for &(from, to) in model.monotone_edges() {
        funcs[to].retain_monotone_in(from);
    }
    {
        let mut scratch = Vec::new();
        let mut assign = vec![0u32; dag.n()];
        for c in rt_constraints.iter().filter(|c| c.support.len() == 1) {
            let v = *c.support.iter().next().expect("one variable");
            // only `v` is consulted, so the other entries of `assign` are irrelevant
            let keep: Vec<bool> = (0..funcs[v].len())
                .map(|f| {
                    assign[v] = f as u32;
                    c.holds(&funcs, &assign, &mut scratch)
                })
                .collect();
            let mut it = keep.into_iter();
            funcs[v].retain(|_, _| it.next().unwrap_or(false));
            assign[v] = 0;
        }
    }
    for (v, vf) in funcs.iter().enumerate() {
        if vf.is_empty() {
            diags.push(
                Diagnostic::error(
                    codes::EMPTY_MODEL,
                    format!(
                        "The response-type restrictions remove every response function of {}.",
                        dag.names[v]
                    ),
                )
                .with_nodes([dag.names[v].clone()]),
            );
            return Err(fail(diags));
        }
    }

    // ---- 4. sides, joint types, OnlyR (with relaxation) -------------------------------
    let mut outcomes = VarSet::new();
    if let Some(q) = &query {
        form_outcomes(&q.form, &mut outcomes);
    }
    for (_, lhs, _, rhs) in &prob_constraints {
        form_outcomes(lhs, &mut outcomes);
        form_outcomes(rhs, &mut outcomes);
    }
    for c in &arm_cells {
        form_outcomes(&c.query.form, &mut outcomes);
    }
    if outcomes.is_empty() {
        outcomes = model.role_outcomes();
    }
    if outcomes.is_empty() && model.sides_override().is_none() {
        diags.push(Diagnostic::error(
            codes::NO_QUERY,
            "The model has no query (and no outcome role or sides override), so there is nothing to bound.",
        ).at("/query"));
        return Err(fail(diags));
    }
    let relaxable = opts.relax_sides && model.sides_override().is_none();
    let mut sa = model.sides(&outcomes);
    let (types, checks) = loop {
        let side_diags: Vec<Diagnostic> = model
            .check_sides(&sa)
            .into_iter()
            .map(Diagnostic::from_model)
            .collect();
        if side_diags.iter().any(Diagnostic::is_error) {
            diags.extend(
                side_diags
                    .into_iter()
                    .map(|d| name_arm_outcomes(d, &arm_cells, &dag)),
            );
            return Err(fail(diags));
        }
        let is_right: Vec<bool> = (0..dag.n()).map(|v| sa.right.contains(&v)).collect();

        // joint restrictions
        let mut joint: Vec<&RtConstraint> = Vec::new();
        let mut extra = VarSet::new();
        let mut errors = Vec::new();
        for c in rt_constraints.iter().filter(|c| c.support.len() > 1) {
            let lefts: Vec<usize> = c
                .support
                .iter()
                .copied()
                .filter(|&v| !is_right[v])
                .collect();
            if lefts.is_empty() {
                joint.push(c);
            } else if relaxable {
                extra.extend(lefts);
            } else {
                let all_left = lefts.len() == c.support.len();
                let path = format!("/constraints/{}", c.index);
                errors.push(
                    Diagnostic::error(
                        if all_left {
                            codes::CONSTRAINT_COUPLES_LEFT
                        } else {
                            codes::CONSTRAINT_SPANS_SIDES
                        },
                        if all_left {
                            format!(
                                "This restriction couples the response functions of the conditioning-side variables {}; only single-variable restrictions are supported on the conditioning side.",
                                join_names(&names(&dag, c.support.iter().copied()))
                            )
                        } else {
                            format!(
                                "This restriction depends on the response functions of {} (conditioning side) and of outcome-side variables, so it would couple the two sides (Condition 2).",
                                join_names(&names(&dag, lefts.iter().copied()))
                            )
                        },
                    )
                    .at(path)
                    .with_nodes(names(&dag, c.support.iter().copied()))
                    .with_fix(format!(
                        "Move {} to the outcome side, or remove the sides override.",
                        join_names(&names(&dag, lefts.iter().copied()))
                    )),
                );
            }
        }
        if !errors.is_empty() {
            diags.extend(errors);
            return Err(fail(diags));
        }
        if !extra.is_empty() {
            let new = sa.enlarge_right(model, &extra);
            diags.push(Diagnostic::new(
                codes::RIGHT_SIDE_ENLARGED,
                Severity::Info,
                format!(
                    "A response-type restriction involves {}; the outcome side was enlarged to include {} (a valid relaxation).",
                    join_names(&names(&dag, extra.iter().copied())),
                    join_names(&names(&dag, new.right.difference(&sa.right).copied()))
                ),
            ).with_nodes(names(&dag, extra.iter().copied())));
            sa = new;
            continue;
        }

        // observed tables must not pool conditioning strata (proposal A2; Lean L1 scope)
        let left_now: Vec<usize> = (0..dag.n()).filter(|&v| !is_right[v]).collect();
        let mut pooled = VarSet::new();
        for t in &model.observation().tables {
            pooled.extend(pooled_left_variables(t, &left_now, &funcs));
        }
        if !pooled.is_empty() {
            let pn = names(&dag, pooled.iter().copied());
            if relaxable {
                let new = sa.enlarge_right(model, &pooled);
                diags.push(Diagnostic::new(
                    codes::RIGHT_SIDE_ENLARGED,
                    Severity::Info,
                    format!(
                        "An observed table omits the conditioning-side variable{} {}, which {} not a deterministic function of the other conditioning-side variables, so its cells would pool strata; the outcome side was enlarged to include {} (a valid relaxation).",
                        if pn.len() == 1 { "" } else { "s" },
                        join_names(&pn),
                        if pn.len() == 1 { "is" } else { "are" },
                        join_names(&names(&dag, new.right.difference(&sa.right).copied()))
                    ),
                ).at("/observation").with_nodes(pn));
                sa = new;
                continue;
            }
            diags.push(
                Diagnostic::error(
                    codes::TABLE_POOLS_STRATA,
                    format!(
                        "An observed table omits the conditioning-side variable{} {}, so each of its cells pools several conditioning strata with weights p{{W_L}} that are data, not a linear function of p(W_R | W_L); this is not supported (Lean L1 covers maps within a stratum only).",
                        if pn.len() == 1 { "" } else { "s" },
                        join_names(&pn)
                    ),
                )
                .at("/observation")
                .with_nodes(pn.clone())
                .with_fix(format!(
                    "Add {} to the table, move {} to the outcome side (or remove the sides override), or restrict {} to a deterministic function of the other conditioning-side variables.",
                    join_names(&pn),
                    join_names(&pn),
                    join_names(&pn)
                )),
            );
            return Err(fail(diags));
        }

        let rvars: Vec<usize> = sa.right.iter().copied().collect();
        let types = match RightTypes::enumerate(&funcs, rvars, &joint, opts.max_response_types) {
            Ok(t) => t,
            Err(e) => {
                diags.push(Diagnostic::error(
                    codes::TOO_LARGE,
                    format!(
                        "The outcome side has {} response types; the limit is {}.",
                        e.count
                            .map_or_else(|| "more than 2^64".to_string(), |c| c.to_string()),
                        opts.max_response_types
                    ),
                ));
                return Err(fail(diags));
            }
        };
        if types.n_types == 0 {
            diags.push(Diagnostic::error(
                codes::EMPTY_MODEL,
                "The response-type restrictions remove every outcome-side response type.",
            ));
            return Err(fail(diags));
        }

        let checks: Vec<OnlyRCheck> = items
            .iter()
            .map(|it| {
                check_only_r(
                    &it.program,
                    &dag,
                    &funcs,
                    &types,
                    &is_right,
                    opts.max_only_r_work,
                )
            })
            .collect();
        let failing: Vec<usize> = (0..items.len()).filter(|&i| !checks[i].holds).collect();
        if failing.is_empty() {
            break (types, checks);
        }
        if relaxable {
            let extra: VarSet = failing
                .iter()
                .flat_map(|&i| checks[i].left_consulted.iter().copied())
                .collect();
            let new = sa.enlarge_right(model, &extra);
            diags.push(Diagnostic::new(
                codes::RIGHT_SIDE_ENLARGED,
                Severity::Info,
                format!(
                    "{} depends on the response functions of {} (conditioning side), so OnlyR fails for the automatic partition; the outcome side was enlarged to include {} (a valid relaxation; sharpness is not guaranteed).",
                    prob_text(items[failing[0]].prob, &vocab),
                    join_names(&names(&dag, extra.iter().copied())),
                    join_names(&names(&dag, new.right.difference(&sa.right).copied()))
                ),
            ).at(items[failing[0]].path.clone()).with_nodes(names(&dag, extra.iter().copied())));
            sa = new;
            continue;
        }
        for &i in &failing {
            let it = &items[i];
            let c = &checks[i];
            if c.limit_exceeded {
                diags.push(
                    Diagnostic::error(
                        codes::ONLY_R_LIMIT,
                        format!(
                            "Deciding OnlyR for {} needs more than {} evaluations (it depends on the conditioning-side variables {}).",
                            prob_text(it.prob, &vocab),
                            opts.max_only_r_work,
                            join_names(&names(&dag, c.left_consulted.iter().copied()))
                        ),
                    )
                    .at(it.path.clone())
                    .with_span(it.prob.span),
                );
                continue;
            }
            let (e, vars) = c.witness.clone().expect("failing check has a witness");
            let ev = &it.prob.events[e];
            let span = match ev {
                REvent::Counterfactual { span, .. } | REvent::Factual { span, .. } => *span,
            };
            let vnames = names(&dag, vars.iter().copied());
            let mut d = Diagnostic::error(
                codes::NOT_ONLY_R,
                format!(
                    "{} is not determined by the outcome-side response functions (OnlyR fails for the partition left = {{{}}}, right = {{{}}}): the event `{}` depends on the response function{} of the conditioning-side variable{} {}.",
                    prob_text(it.prob, &vocab),
                    names(&dag, sa.left.iter().copied()).join(", "),
                    names(&dag, sa.right.iter().copied()).join(", "),
                    event_text(it.prob, e, &vocab),
                    if vnames.len() == 1 { "" } else { "s" },
                    if vnames.len() == 1 { "" } else { "s" },
                    join_names(&vnames)
                ),
            )
            .at(it.path.clone())
            .with_span(span)
            .with_nodes(vnames.clone());
            d = d.with_fix(if sa.origin == SideOrigin::Override {
                format!(
                    "Move {} to the outcome side (or remove the sides override so the engine can enlarge it), or change the query.",
                    join_names(&vnames)
                )
            } else {
                format!("Move {} to the outcome side, or change the query.", join_names(&vnames))
            });
            diags.push(d);
        }
        return Err(fail(diags));
    };

    // ---- 5. matrices ------------------------------------------------------------------
    let is_right: Vec<bool> = (0..dag.n()).map(|v| sa.right.contains(&v)).collect();
    let left: Vec<usize> = sa.left.iter().copied().collect();
    for t in &model.observation().tables {
        if !t.variables.iter().any(|v| is_right[*v]) {
            let tn = names(&dag, t.variables.iter().copied());
            diags.push(
                Diagnostic::new(
                    codes::TABLE_WITHOUT_OUTCOMES,
                    Severity::Info,
                    format!(
                        "The observed table of {} has no outcome-side variable; it only describes the conditioning side, carries no information about the bounds and is ignored.",
                        join_names(&tn)
                    ),
                )
                .at("/observation")
                .with_nodes(tn),
            );
        }
    }
    let (mut p, mut structural_zeros) = build_p(&dag, &funcs, &types, &left, model.observation());
    let indicators: Vec<Vec<bool>> = items
        .iter()
        .map(|it| indicator(&it.program, &funcs, &types))
        .collect();
    // experimental arms: rows α of their cells, with the intervention in the observable
    if !arm_cells.is_empty() {
        let mut new_rows = Vec::with_capacity(arm_cells.len());
        let mut hits: Vec<Vec<u32>> = vec![Vec::new(); types.n_types];
        for (k, c) in arm_cells.iter().enumerate() {
            new_rows.push(Observable::with_intervention(
                c.event.clone(),
                BTreeMap::new(),
                c.intervention.clone(),
            ));
            for (j, &b) in indicators[n_before_arms + k].iter().enumerate() {
                if b {
                    hits[j].push(k as u32);
                }
            }
        }
        structural_zeros.extend(p.append_rows(new_rows, hits));
    }
    if !structural_zeros.is_empty() {
        diags.push(Diagnostic::new(
            codes::STRUCTURAL_ZERO,
            Severity::Info,
            format!(
                "{} observable{} cannot occur under the model and {} dropped from P: {}.",
                structural_zeros.len(),
                if structural_zeros.len() == 1 { "" } else { "s" },
                if structural_zeros.len() == 1 {
                    "is"
                } else {
                    "are"
                },
                structural_zeros
                    .iter()
                    .map(|o| o.display.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }
    let n = types.n_types;
    let mut cursor = 0usize;
    let objective = query.as_ref().map(|q| {
        let k = q.form.terms.len();
        let ind = &indicators[cursor..cursor + k];
        cursor += k;
        let coeffs: Vec<Rational> = q.form.terms.iter().map(|t| t.coefficient.clone()).collect();
        Objective {
            terms: q
                .form
                .terms
                .iter()
                .zip(ind)
                .map(|(t, i)| ObjectiveTerm {
                    coefficient: t.coefficient.clone(),
                    text: prob_text(&pnf_prob(&t.prob, &dag), &vocab),
                    indicator: i.clone(),
                })
                .collect(),
            constant: q.form.constant.clone(),
            alpha: combine(&coeffs, ind, &q.form.constant, n),
        }
    });
    let mut constraint_rows = Vec::new();
    for (i, lhs, rel, rhs) in prob_constraints.iter() {
        let kl = lhs.terms.len();
        let kr = rhs.terms.len();
        let ind = &indicators[cursor..cursor + kl + kr];
        cursor += kl + kr;
        let mut coeffs: Vec<Rational> = lhs.terms.iter().map(|t| t.coefficient.clone()).collect();
        coeffs.extend(rhs.terms.iter().map(|t| -t.coefficient.clone()));
        let zero = Rational::zero();
        let mut b = combine(&coeffs, ind, &zero, n);
        // constants and parameters move to the right-hand side
        let mut constant = &rhs.constant + &(-lhs.constant.clone());
        let mut params: Vec<(String, Rational)> = Vec::new();
        for (sign, f) in [(1i64, *rhs), (-1i64, *lhs)] {
            for pt in &f.parameters {
                let c = &pt.coefficient * &Rational::from_int(sign);
                let name = vocab.param_name(pt.param).to_string();
                match params.iter_mut().find(|(n, _)| *n == name) {
                    Some(e) => e.1 = &e.1 + &c,
                    None => params.push((name, c)),
                }
            }
        }
        params.retain(|(_, c)| !c.is_zero());
        let row_rel = match rel {
            co_query::Rel::Eq => RowRel::Eq,
            co_query::Rel::Le | co_query::Rel::Lt => RowRel::Le,
            co_query::Rel::Ge | co_query::Rel::Gt => {
                b = b.into_iter().map(|x| -x).collect();
                constant = -constant;
                params = params.into_iter().map(|(n, c)| (n, -c)).collect();
                RowRel::Le
            }
        };
        constraint_rows.push(ConstraintRow {
            constraint: *i,
            text: constraints_expanded[*i].clone(),
            rel: row_rel,
            b,
            d: Affine {
                constant,
                parameters: params,
            },
        });
    }
    let column_names: Vec<String> = (0..n).map(|t| type_name(&dag, &funcs, &types, t)).collect();
    let full = LinearProblem {
        column_names,
        p,
        objective,
        constraint_rows,
    };
    let (merge, merged) = if opts.merge_columns {
        let m = full.merge_columns();
        let mp = full.merged(&m);
        (Some(m), Some(mp))
    } else {
        (None, None)
    };

    // ---- 6. reports -------------------------------------------------------------------
    let only_r: Vec<ProbCheck> = items
        .iter()
        .zip(checks)
        .map(|(it, check)| ProbCheck {
            path: it.path.clone(),
            term: it.term,
            text: prob_text(it.prob, &vocab),
            expanded: prob_text(&pnf_prob(it.prob, &dag), &vocab),
            check,
        })
        .collect();
    let diff = model.confounding_diff(&sa.left, &sa.right);
    let mut sharpness_reasons: Vec<String> = diff
        .sharpness_reasons()
        .iter()
        .map(|r| {
            serde_json::to_value(r)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default()
        })
        .collect();
    if only_r.iter().any(|c| c.check.holds && !c.check.syntactic) {
        sharpness_reasons.push("only_r_holds".to_string());
    }
    if !model.observation().is_joint() {
        sharpness_reasons.push("regime_linear_map".to_string());
    }
    let side_info: Vec<Diagnostic> = model
        .check_sides(&sa)
        .into_iter()
        .map(Diagnostic::from_model)
        .collect();
    diags.extend(side_info);
    let mut model_used = model.model_used(&sa);
    let relaxation = model.relaxation_report(&sa);
    let problem = merged.as_ref().unwrap_or(&full);
    model_used.n_response_types = Some(problem.n_cols() as u64);
    model_used.n_observables = Some(problem.p.n_rows() as u64);
    let _ = is_right;
    diags.sort_by_key(|d| d.severity);

    Ok(Compiled {
        dag,
        vocab,
        sides: sa,
        model_used,
        query_expanded,
        constraints_expanded,
        functions: funcs,
        types,
        full,
        merge,
        merged,
        only_r,
        structural_zeros,
        sharpness_reasons,
        relaxation,
        diagnostics: diags,
    })
}

/// The outcome variables of a resolved linear form (counterfactual outcomes and factual
/// variables), as used for the side assignment.
pub fn outcomes_of(f: &LinearForm) -> BTreeSet<usize> {
    let mut s = VarSet::new();
    form_outcomes(f, &mut s);
    s
}
