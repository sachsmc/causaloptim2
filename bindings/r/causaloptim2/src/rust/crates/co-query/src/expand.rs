//! Shorthand expansion (`spec/query-language.md` §4.3). Model-independent: each shorthand
//! is replaced by a parenthesised `lin_expr`, so coefficients distribute.

use crate::ast::*;
use crate::Rational;

impl Shorthand {
    /// The value of an option, or its default (`ref`: NDE `control`, NIE `treat`).
    pub fn option_value(&self, name: OptionName) -> u32 {
        if let Some(l) = self.option(name) {
            return l.value;
        }
        match name {
            OptionName::Treat | OptionName::Level => 1,
            OptionName::Control | OptionName::Level0 => 0,
            OptionName::Ref => match self.kind {
                ShorthandKind::Nie => self.option_value(OptionName::Treat),
                _ => self.option_value(OptionName::Control),
            },
        }
    }

    /// The exact expansion of §4.3 (without the surrounding parentheses). Synthesised nodes
    /// carry the shorthand's span; variable names keep the spans where they were written.
    ///
    /// | Shorthand | Expansion |
    /// |---|---|
    /// | `ATE(X -> Y)` | `p{Y(X = t) = y} - p{Y(X = c) = y}` |
    /// | `CDE(X -> Y \| M1 = m1, …)` | `p{Y(X = t, M1 = m1, …) = y} - p{Y(X = c, M1 = m1, …) = y}` |
    /// | `NDE(X -> Y via M1, …)` | `p{Y(X = t, M1(X = r), …) = y} - p{Y(X = c, M1(X = r), …) = y}` |
    /// | `NIE(X -> Y via M1, …)` | `p{Y(X = r, M1(X = t), …) = y} - p{Y(X = r, M1(X = c), …) = y}` |
    /// | `PNS(X -> Y)` | `p{Y(X = t) = y; Y(X = c) = y0}` |
    pub fn expand(&self) -> LinExpr {
        let sp = self.span;
        let t = self.option_value(OptionName::Treat);
        let c = self.option_value(OptionName::Control);
        let y = self.option_value(OptionName::Level);
        let level = |value| Level { value, span: sp };
        let set = |var: &Name, v| {
            CfArg::Set(SetArg {
                var: var.clone(),
                level: level(v),
                span: sp,
            })
        };
        let x = &self.treatment;
        let nested = |m: &Name, v| {
            CfArg::Nested(CfTerm {
                var: m.clone(),
                args: vec![set(x, v)],
                span: sp,
            })
        };
        let event = |args: Vec<CfArg>, v| Event::Counterfactual {
            term: CfTerm {
                var: self.outcome.clone(),
                args,
                span: sp,
            },
            level: level(v),
            span: sp,
        };
        let term = |sign, events: Vec<Event>| Term {
            sign,
            body: TermBody::Product {
                coefficient: Rational::one(),
                coefficient_span: None,
                factor: Factor::Prob(Prob { events, span: sp }),
            },
            span: sp,
        };
        let contrast = |a: Vec<CfArg>, b: Vec<CfArg>| {
            vec![
                term(Sign::Plus, vec![event(a, y)]),
                term(Sign::Minus, vec![event(b, y)]),
            ]
        };
        let terms = match self.kind {
            ShorthandKind::Ate => contrast(vec![set(x, t)], vec![set(x, c)]),
            ShorthandKind::Cde => {
                let with = |v| {
                    let mut a = vec![set(x, v)];
                    a.extend(self.fixed.iter().map(|m| set(&m.var, m.level.value)));
                    a
                };
                contrast(with(t), with(c))
            }
            ShorthandKind::Nde => {
                let r = self.option_value(OptionName::Ref);
                let with = |v| {
                    let mut a = vec![set(x, v)];
                    a.extend(self.mediators.iter().map(|m| nested(m, r)));
                    a
                };
                contrast(with(t), with(c))
            }
            ShorthandKind::Nie => {
                let r = self.option_value(OptionName::Ref);
                let with = |v| {
                    let mut a = vec![set(x, r)];
                    a.extend(self.mediators.iter().map(|m| nested(m, v)));
                    a
                };
                contrast(with(t), with(c))
            }
            ShorthandKind::Pns => {
                let y0 = self.option_value(OptionName::Level0);
                vec![term(
                    Sign::Plus,
                    vec![event(vec![set(x, t)], y), event(vec![set(x, c)], y0)],
                )]
            }
        };
        LinExpr { terms, span: sp }
    }
}

impl LinExpr {
    /// The expression with every shorthand replaced by its parenthesised expansion.
    pub fn expand_shorthands(&self) -> LinExpr {
        let terms = self
            .terms
            .iter()
            .map(|t| {
                let body = match &t.body {
                    TermBody::Product {
                        coefficient,
                        coefficient_span,
                        factor,
                    } => TermBody::Product {
                        coefficient: coefficient.clone(),
                        coefficient_span: *coefficient_span,
                        factor: match factor {
                            Factor::Shorthand(s) => Factor::Group(Group {
                                expr: s.expand(),
                                span: s.span,
                            }),
                            Factor::Group(g) => Factor::Group(Group {
                                expr: g.expr.expand_shorthands(),
                                span: g.span,
                            }),
                            f => f.clone(),
                        },
                    },
                    b => b.clone(),
                };
                Term {
                    sign: t.sign,
                    body,
                    span: t.span,
                }
            })
            .collect();
        LinExpr {
            terms,
            span: self.span,
        }
    }
}

impl Query {
    /// The query with every shorthand expanded (§4.3). Printing it gives the expanded
    /// form before path completion.
    pub fn expand_shorthands(&self) -> Query {
        Query {
            expr: self.expr.expand_shorthands(),
        }
    }
}

impl Constraint {
    /// The constraint with every shorthand expanded (only probability constraints contain
    /// shorthands).
    pub fn expand_shorthands(&self) -> Constraint {
        match self {
            Constraint::Probability(p) => Constraint::Probability(ProbConstraint {
                lhs: p.lhs.expand_shorthands(),
                rel: p.rel.clone(),
                rhs: p.rhs.expand_shorthands(),
                span: p.span,
            }),
            c => c.clone(),
        }
    }
}
