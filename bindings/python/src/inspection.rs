//! Preflight inspection using the same model, query and LP primitives as the solver.
use co_lp::compile::outcomes_of;
use co_lp::eval::ProbProgram;
use co_lp::pnf::{ineffective_args, interventional_matrix, pnf_form, pnf_prob};
use co_lp::{compile, vocabulary, CompileOptions, Dag, Diagnostic};
use co_model::{file::SidesSpec, Model, SideAssignment, VarSet};
use co_query::{LinearForm, REvent, RProb, ResolvedConstraint, Vocabulary};
use serde_json::{json, Value};

use super::{diag_values, parse_model, Reply};

fn resolved_query(
    model: &Model,
    vocab: &Vocabulary,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<LinearForm> {
    let a = co_query::analyze_query(model.query()?, Some(vocab));
    diagnostics.extend(
        a.diagnostics
            .into_iter()
            .map(|d| Diagnostic::from_query(d, "/query")),
    );
    a.resolved.map(|q| q.form)
}

fn warn_ineffective(prob: &RProb, dag: &Dag, path: &str, diagnostics: &mut Vec<Diagnostic>) {
    for e in &prob.events {
        if let REvent::Counterfactual { term, .. } = e {
            let mut dropped = Vec::new();
            ineffective_args(term, dag, &mut dropped);
            diagnostics.extend(dropped.into_iter().map(|a| {
                Diagnostic::new(co_lp::codes::INEFFECTIVE_ARGUMENT, co_query::Severity::Warning,
                    format!("{} is not an ancestor of {}, so the argument has no effect; it is dropped.",
                            dag.names[a.var], dag.names[a.outcome]))
                    .at(path)
                    .with_span(a.span)
            }));
        }
    }
}

pub(super) fn query_paths(req: &Value) -> Reply {
    let model = parse_model(&req["model"])?;
    let vocab = vocabulary(&model);
    let mut diagnostics = Vec::new();
    let form = resolved_query(&model, &vocab, &mut diagnostics);
    if diagnostics.iter().any(Diagnostic::is_error) {
        return Err(diag_values(diagnostics));
    }
    let Some(form) = form else {
        return Ok((
            json!({"expanded": null, "paths": []}),
            diag_values(diagnostics),
        ));
    };
    let dag = Dag::from_model(&model);
    let expanded = pnf_form(&form, &dag);
    let mut paths = Vec::new();
    if req["paths"].as_bool().unwrap_or(false) {
        for (i, t) in expanded.terms.iter().enumerate() {
            for (j, e) in t.prob.events.iter().enumerate() {
                if let REvent::Counterfactual { term, .. } = e {
                    for ((var, route), level) in interventional_matrix(term, &dag) {
                        let path = std::iter::once(var)
                            .chain(route)
                            .map(|v| model.name(v))
                            .collect::<Vec<_>>()
                            .join(" -> ");
                        paths.push(
                            json!({"term": i + 1, "event": j + 1, "variable": model.name(var),
                            "path": path, "level": level}),
                        );
                    }
                }
            }
        }
    }
    for t in &form.terms {
        warn_ineffective(&t.prob, &dag, "/query", &mut diagnostics);
    }
    Ok((
        json!({"expanded": expanded.print(&vocab), "paths": paths}),
        diag_values(diagnostics),
    ))
}

struct InspectTerm {
    path: String,
    term: usize,
    prob: RProb,
    program: ProbProgram,
}

impl InspectTerm {
    fn touches_left(&self, sa: &SideAssignment) -> bool {
        self.program.consulted().iter().any(|v| sa.left.contains(v))
    }

    fn syntactic(&self, sa: &SideAssignment, dag: &Dag) -> bool {
        self.program
            .events
            .iter()
            .all(|e| sa.right.contains(&e.var))
            && (sa.left.is_empty()
                || (!self.touches_left(sa)
                    && self.program.events.iter().all(|e| {
                        !e.factual
                            && e.program.forced().iter().all(|&v| {
                                sa.right.contains(&v)
                                    || dag.children[v].iter().all(|c| sa.right.contains(c))
                            })
                    })))
    }

    fn report(
        &self,
        dag: &Dag,
        vocab: &Vocabulary,
        sa: &SideAssignment,
        only_r_decided: bool,
        diagnostics: &[Diagnostic],
    ) -> Value {
        let text = self.prob.to_ast(vocab).to_string();
        // In the compiler's OnlyR failure exit all terms were checked. Its diagnostics
        // carry the failed event span (or the whole term for L206) and the resolved text.
        let only_r_failure = |d: &Diagnostic| {
            d.code == co_lp::codes::NOT_ONLY_R || d.code == co_lp::codes::ONLY_R_LIMIT
        };
        let failure = diagnostics.iter().find(|d| {
            only_r_failure(d)
                && d.path.as_deref() == Some(&self.path)
                && (d.message.starts_with(&format!("{text} is not determined"))
                    || d.message
                        .starts_with(&format!("Deciding OnlyR for {text} needs")))
                && d.span
                    .is_some_and(|s| self.prob.span.start <= s.start && s.end <= self.prob.span.end)
        });
        let holds = if let Some(d) = failure {
            if d.code == co_lp::codes::ONLY_R_LIMIT {
                None
            } else {
                Some(false)
            }
        } else if only_r_decided || !self.touches_left(sa) {
            Some(true)
        } else {
            None
        };
        json!({"path": self.path, "term": self.term, "text": text,
            "expanded": pnf_prob(&self.prob, dag).to_ast(vocab).to_string(),
            "holds": holds, "syntactic": self.syntactic(sa, dag)})
    }
}

fn needs_compiler(
    model: &Model,
    sa: &SideAssignment,
    terms: &[InspectTerm],
    rt_constraints: bool,
) -> bool {
    !sa.left.is_empty()
        && (rt_constraints
            || terms.iter().any(|t| t.touches_left(sa))
            || !model.observation().arms.is_empty()
            || model
                .observation()
                .tables
                .iter()
                .any(|t| !sa.left.is_subset(&t.variables)))
}

fn side_json(model: &Model, sa: &SideAssignment) -> Value {
    json!({"left": sa.left_names(model), "right": sa.right_names(model)})
}

pub(super) fn check(req: &Value) -> Reply {
    let model = parse_model(&req["model"])?;
    let dag = Dag::from_model(&model);
    let vocab = vocabulary(&model);
    let exact = req["exact"].as_bool().unwrap_or(false);
    let with_alternatives = req["alternatives"].as_bool().unwrap_or(false);
    let mut diagnostics = Vec::new();
    let mut outcomes = VarSet::new();
    let mut terms = Vec::new();
    let mut add_form = |path: &str, offset: usize, form: LinearForm| {
        outcomes.extend(outcomes_of(&form));
        if exact || with_alternatives {
            terms.extend(
                form.terms
                    .into_iter()
                    .enumerate()
                    .map(|(i, t)| InspectTerm {
                        path: path.into(),
                        term: offset + i,
                        program: ProbProgram::compile(&dag, &t.prob),
                        prob: t.prob,
                    }),
            );
        }
    };
    if let Some(form) = resolved_query(&model, &vocab, &mut diagnostics) {
        add_form("/query", 0, form);
    }
    let mut rt_constraints = false;
    for (i, src) in model.constraints().iter().enumerate() {
        let a = co_query::analyze_constraint(src, Some(&vocab));
        let path = format!("/constraints/{i}");
        diagnostics.extend(
            a.diagnostics
                .into_iter()
                .map(|d| Diagnostic::from_query(d, &path)),
        );
        match a.resolved {
            Some(ResolvedConstraint::Probability { lhs, rhs, .. }) => {
                let offset = lhs.terms.len();
                add_form(&path, 0, lhs);
                add_form(&path, offset, rhs);
            }
            Some(ResolvedConstraint::ResponseType { .. }) => rt_constraints = true,
            None => (),
        }
    }
    for arm in &model.observation().arms {
        outcomes.extend(&arm.observe);
    }
    if outcomes.is_empty() {
        outcomes = model.role_outcomes();
    }
    let mut sa = model.sides(&outcomes);
    let valid_expressions = !diagnostics.iter().any(Diagnostic::is_error);
    for t in &terms {
        warn_ineffective(&t.prob, &dag, &t.path, &mut diagnostics);
    }
    diagnostics.extend(
        model
            .check_sides(&sa)
            .into_iter()
            .map(Diagnostic::from_model),
    );
    let mut decisions = None;
    let mut only_r_decided = false;
    let opts = CompileOptions {
        merge_columns: false,
        ..CompileOptions::default()
    };
    // Most queries can be checked without constructing a single response type. Delegate
    // the ambiguous cases, and only those, to the exact compiler (no vertex enumeration).
    if exact
        && !outcomes.is_empty()
        && !diagnostics.iter().any(Diagnostic::is_error)
        && needs_compiler(&model, &sa, &terms, rt_constraints)
    {
        match compile(&model, &opts) {
            Ok(c) => {
                sa = c.sides;
                decisions = Some(json!(c.only_r));
                diagnostics = c.diagnostics;
            }
            Err(e) => {
                only_r_decided = e.diagnostics.iter().filter(|d| d.is_error()).all(|d| {
                    d.code == co_lp::codes::NOT_ONLY_R || d.code == co_lp::codes::ONLY_R_LIMIT
                });
                diagnostics = e.diagnostics;
            }
        }
    }
    let checked_partition = decisions.is_some().then_some(sa.right.clone());
    let decisions = decisions.unwrap_or_else(|| {
        Value::Array(
            terms
                .iter()
                .map(|t| t.report(&dag, &vocab, &sa, only_r_decided, &diagnostics))
                .collect(),
        )
    });
    let mut alternatives = Vec::new();
    if with_alternatives && valid_expressions && !outcomes.is_empty() {
        let candidates = model.alternative_right_sides(&outcomes, 64);
        let auto = model.auto_sides(&outcomes);
        for right in candidates {
            let candidate = auto.enlarge_right(&model, &right);
            if checked_partition.as_ref() != Some(&right)
                && needs_compiler(&model, &candidate, &terms, rt_constraints)
            {
                let mut doc = model.document().clone();
                doc.sides = Some(SidesSpec {
                    left: candidate.left_names(&model),
                    right: candidate.right_names(&model),
                });
                let fixed = Model::from_cobound(doc).map_err(super::model_diag_values)?;
                if let Err(e) = compile(&fixed, &opts) {
                    // No exact conclusion for a candidate that exceeded a construction limit.
                    if e.diagnostics.iter().any(|d| {
                        d.code == co_lp::codes::TOO_LARGE || d.code == co_lp::codes::ONLY_R_LIMIT
                    }) {
                        diagnostics.push(Diagnostic::new("X106", co_query::Severity::Info,
                            format!("Could not check the admissibility of the right side {{{}}} within the construction limits.",
                                candidate.right_names(&model).join(", "))));
                    }
                    continue;
                }
            }
            alternatives.push((model.size_estimate(&right), side_json(&model, &candidate)));
        }
        alternatives
            .sort_by(|(a, _), (b, _)| a.log10_response_types.total_cmp(&b.log10_response_types));
    }
    let mut diagnostics = diag_values(diagnostics);
    diagnostics.dedup();
    Ok((
        json!({"sides": side_json(&model, &sa), "side_origin": sa.origin,
            "size": model.size_estimate(&sa.right), "only_r": decisions, "diagnostics": diagnostics,
            "alternatives": alternatives.into_iter().map(|(size, mut sides)| {
                sides["size"] = json!(size);
                sides
            }).collect::<Vec<_>>()
        }),
        vec![],
    ))
}
