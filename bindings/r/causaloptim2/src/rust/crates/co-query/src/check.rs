//! Model-independent well-formedness checks (`spec/query-language.md` §3): Q005, Q104,
//! Q105, W106, Q108, Q110, Q111, W112. They need no model, so the editor can show them
//! while the graph is still incomplete.

use crate::ast::*;
use crate::{sort_diagnostics, Code, Diagnostic, Span};

/// Well-formedness diagnostics of a parsed query, sorted by position.
pub fn check_query(q: &Query) -> Vec<Diagnostic> {
    let mut c = Checker {
        diags: Vec::new(),
        in_query: true,
    };
    c.lin_expr(&q.expr);
    sort_diagnostics(&mut c.diags);
    c.diags
}

/// Well-formedness diagnostics of a parsed constraint, sorted by position.
pub fn check_constraint(con: &Constraint) -> Vec<Diagnostic> {
    let mut c = Checker {
        diags: Vec::new(),
        in_query: false,
    };
    match con {
        Constraint::ResponseType(rt) => {
            c.term(&rt.lhs);
            if let RtRhs::Term(t) = &rt.rhs {
                c.term(t);
            }
        }
        Constraint::Probability(pc) => {
            c.lin_expr(&pc.lhs);
            c.lin_expr(&pc.rhs);
            if pc.rel.rel.is_strict() {
                let weak = if pc.rel.rel == Rel::Gt { ">=" } else { "<=" };
                c.diags.push(
                    Diagnostic::new(
                        Code::StrictRelation,
                        pc.rel.span,
                        format!(
                            "strict relation `{}` in a probability constraint",
                            pc.rel.rel
                        ),
                    )
                    .with_fix(
                        format!(
                            "use `{weak}`: the feasible set of a linear program must be closed"
                        ),
                        pc.rel.span,
                        weak,
                    ),
                );
            }
        }
    }
    sort_diagnostics(&mut c.diags);
    c.diags
}

/// Span that deletes argument `i` of a list together with one separating comma.
pub(crate) fn deletion_span(spans: &[Span], i: usize) -> Option<Span> {
    if i > 0 {
        Some(Span::new(spans[i - 1].end, spans[i].end))
    } else if spans.len() > 1 {
        Some(Span::new(spans[0].start, spans[1].start))
    } else {
        None
    }
}

struct Checker {
    diags: Vec<Diagnostic>,
    in_query: bool,
}

impl Checker {
    fn name(&mut self, n: &Name, role: &str) {
        if is_reserved(&n.name) {
            self.diags.push(
                Diagnostic::new(
                    Code::ReservedName,
                    n.span,
                    format!(
                        "`{}` is a reserved word and cannot be used as a {role} name",
                        n.name
                    ),
                )
                .with_hint(format!(
                    "reserved words are {}; rename the {role}",
                    RESERVED.join(", ")
                )),
            );
        }
    }

    fn lin_expr(&mut self, e: &LinExpr) {
        for t in &e.terms {
            if let TermBody::Product { factor, .. } = &t.body {
                self.factor(factor);
            }
        }
    }

    fn factor(&mut self, f: &Factor) {
        match f {
            Factor::Prob(p) => self.prob(p),
            Factor::Shorthand(s) => self.shorthand(s),
            Factor::Group(g) => self.lin_expr(&g.expr),
            Factor::Parameter(n) => {
                self.name(n, "parameter");
                if self.in_query {
                    self.diags.push(
                        Diagnostic::new(
                            Code::ParameterInQuery,
                            n.span,
                            format!("the parameter `{}` cannot appear in a query", n.name),
                        )
                        .with_hint("parameters may only appear in probability constraints (`lin_expr REL lin_expr`)"),
                    );
                }
            }
        }
    }

    fn prob(&mut self, p: &Prob) {
        let mut seen: Vec<(String, &Event)> = Vec::new();
        for e in &p.events {
            match e {
                Event::Counterfactual { term, .. } => self.term(term),
                Event::Factual { var, .. } => self.name(var, "variable"),
            }
            let head = match e {
                Event::Counterfactual { term, .. } => term.to_string(),
                Event::Factual { var, .. } => var.name.clone(),
            };
            match seen.iter().find(|(h, _)| *h == head) {
                Some((_, prev)) if prev.level().value != e.level().value => {
                    self.diags.push(
                        Diagnostic::new(
                            Code::ContradictoryEvents,
                            e.span(),
                            format!(
                                "`{prev}` and `{e}` cannot both hold, so this probability is 0"
                            ),
                        )
                        .with_hint("check the levels; events in `p{...}` are joined by \"and\""),
                    );
                }
                Some(_) => {}
                None => seen.push((head, e)),
            }
        }
    }

    fn term(&mut self, t: &CfTerm) {
        self.name(&t.var, "variable");
        let spans: Vec<Span> = t.args.iter().map(|a| a.span()).collect();
        for (i, a) in t.args.iter().enumerate() {
            match a {
                CfArg::Set(s) => self.name(&s.var, "variable"),
                CfArg::Nested(n) => self.term(n),
                CfArg::Forall { var, bound, .. } => {
                    self.name(var, "variable");
                    self.name(bound, "variable");
                }
            }
            if a.var().name == t.var.name {
                let mut d = Diagnostic::new(
                    Code::OwnOutcome,
                    a.span(),
                    format!(
                        "the argument `{a}` names the outcome `{}` of its own term",
                        t.var.name
                    ),
                );
                d = match deletion_span(&spans, i) {
                    Some(sp) => d.with_fix("remove the argument", sp, ""),
                    None => {
                        d.with_hint("a variable cannot be intervened on in its own counterfactual")
                    }
                };
                self.diags.push(d);
            }
            if let Some(prev) = t.args[..i].iter().find(|b| b.var().name == a.var().name) {
                let (pa, aa) = (prev.to_string(), a.to_string());
                let d = if pa == aa {
                    let d = Diagnostic::new(
                        Code::DuplicateArgument,
                        a.span(),
                        format!(
                            "duplicate argument `{aa}` in `{}(...)` is merged",
                            t.var.name
                        ),
                    );
                    match deletion_span(&spans, i) {
                        Some(sp) => d.with_fix("remove the duplicate", sp, ""),
                        None => d,
                    }
                } else {
                    Diagnostic::new(
                        Code::ConflictingArguments,
                        a.span(),
                        format!(
                            "conflicting arguments `{pa}` and `{aa}` for `{}` in `{}(...)`",
                            a.var().name,
                            t.var.name
                        ),
                    )
                    .with_hint("keep only one of them")
                };
                self.diags.push(d);
            }
        }
    }

    fn shorthand(&mut self, s: &Shorthand) {
        let kw = s.kind.keyword();
        self.name(&s.treatment, "variable");
        self.name(&s.outcome, "variable");
        if s.treatment.name == s.outcome.name {
            self.diags.push(Diagnostic::new(
                Code::ShorthandMisuse,
                s.treatment.span.join(s.outcome.span),
                format!(
                    "{kw}: the treatment and the outcome are both `{}`",
                    s.outcome.name
                ),
            ));
        }
        let mediators: Vec<&Name> = s
            .fixed
            .iter()
            .map(|a| &a.var)
            .chain(s.mediators.iter())
            .collect();
        for (i, m) in mediators.iter().enumerate() {
            self.name(m, "variable");
            let role = if m.name == s.treatment.name {
                Some("treatment")
            } else if m.name == s.outcome.name {
                Some("outcome")
            } else {
                None
            };
            if let Some(role) = role {
                self.diags.push(Diagnostic::new(
                    Code::ShorthandMisuse,
                    m.span,
                    format!("{kw}: the mediator `{}` is also the {role}", m.name),
                ));
            } else if mediators[..i].iter().any(|p| p.name == m.name) {
                self.diags.push(Diagnostic::new(
                    Code::ShorthandMisuse,
                    m.span,
                    format!("{kw}: the mediator `{}` is listed twice", m.name),
                ));
            }
        }
        for (i, o) in s.options.iter().enumerate() {
            let name = o.name.keyword();
            if !s.kind.allows(o.name) {
                let allowed: Vec<&str> = OptionName::ALL
                    .iter()
                    .filter(|x| s.kind.allows(**x))
                    .map(|x| x.keyword())
                    .collect();
                self.diags.push(
                    Diagnostic::new(
                        Code::ShorthandMisuse,
                        o.span,
                        format!("the option `{name}` is not allowed in {kw}"),
                    )
                    .with_hint(format!("{kw} accepts {}", allowed.join(", "))),
                );
            } else if s.options[..i].iter().any(|p| p.name == o.name) {
                self.diags.push(Diagnostic::new(
                    Code::ShorthandMisuse,
                    o.span,
                    format!("{kw}: the option `{name}` is given twice"),
                ));
            }
        }
    }
}
