//! Property tests:
//! * `parse(print(ast)) == ast` (spans aside) on generated queries and constraints;
//! * the parser, checker, resolver and diagnostic renderers never panic, on arbitrary
//!   strings, on token soups, and on mutations of valid strings; diagnostics spans are
//!   in bounds and on character boundaries;
//! * whenever a string parses, printing is idempotent.

use co_query::*;
use proptest::prelude::*;

fn strip_spans(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(m) => {
            m.retain(|k, _| k != "span" && !k.ends_with("_span"));
            m.values_mut().for_each(strip_spans);
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(strip_spans),
        _ => {}
    }
}

fn shape<T: serde::Serialize>(x: &T) -> serde_json::Value {
    let mut v = serde_json::to_value(x).unwrap();
    strip_spans(&mut v);
    v
}

const D: Span = Span::DUMMY;

// ---- generators -----------------------------------------------------------------------

/// Non-reserved identifiers, including ones that start like keywords.
fn name() -> impl Strategy<Value = Name> {
    prop_oneof![
        prop::sample::select(vec![
            "X", "Y", "Z", "M", "M1", "W2", "pX", "p1", "viaB", "ATEs", "level", "treat", "ref",
            "x1y2", "Px",
        ])
        .prop_map(String::from),
        "[A-Za-z][A-Za-z0-9]{0,6}".prop_filter("not reserved", |s| !ast::is_reserved(s)),
    ]
    .prop_map(|name| Name { name, span: D })
}

fn level() -> impl Strategy<Value = Level> {
    prop_oneof![4 => 0u32..5, 1 => any::<u32>()].prop_map(|value| Level { value, span: D })
}

fn rational() -> impl Strategy<Value = Rational> {
    prop_oneof![
        3 => (0i64..20, 1i64..8).prop_map(|(n, d)| Rational::new(n, d)),
        1 => (0i64..i64::MAX, 1i64..i64::MAX).prop_map(|(n, d)| Rational::new(n, d)),
        1 => "[0-9]{1,40}(\\.[0-9]{1,30})?".prop_map(|s| Rational::parse_number(&s).unwrap()),
    ]
}

fn set_arg() -> impl Strategy<Value = SetArg> {
    (name(), level()).prop_map(|(var, level)| SetArg {
        var,
        level,
        span: D,
    })
}

fn cf_term(forall: bool) -> BoxedStrategy<CfTerm> {
    let leaf_arg: BoxedStrategy<CfArg> = if forall {
        prop_oneof![
            3 => set_arg().prop_map(CfArg::Set),
            1 => (name(), name()).prop_map(|(var, bound)| CfArg::Forall { var, bound, span: D }),
        ]
        .boxed()
    } else {
        set_arg().prop_map(CfArg::Set).boxed()
    };
    let leaf = (name(), prop::collection::vec(leaf_arg.clone(), 1..4))
        .prop_map(|(var, args)| CfTerm { var, args, span: D });
    leaf.prop_recursive(3, 12, 3, move |inner| {
        let arg = prop_oneof![2 => leaf_arg.clone(), 1 => inner.prop_map(CfArg::Nested)];
        (name(), prop::collection::vec(arg, 1..4)).prop_map(|(var, args)| CfTerm {
            var,
            args,
            span: D,
        })
    })
    .boxed()
}

fn event() -> impl Strategy<Value = Event> {
    prop_oneof![
        3 => (cf_term(false), level()).prop_map(|(term, level)| Event::Counterfactual { term, level, span: D }),
        1 => (name(), level()).prop_map(|(var, level)| Event::Factual { var, level, span: D }),
    ]
}

fn prob() -> impl Strategy<Value = Prob> {
    prop::collection::vec(event(), 1..4).prop_map(|events| Prob { events, span: D })
}

fn shorthand() -> impl Strategy<Value = Shorthand> {
    let kind = prop::sample::select(vec![
        ShorthandKind::Ate,
        ShorthandKind::Cde,
        ShorthandKind::Nde,
        ShorthandKind::Nie,
        ShorthandKind::Pns,
    ]);
    let opt =
        (prop::sample::select(OptionName::ALL.to_vec()), level()).prop_map(|(name, value)| {
            ShOption {
                name,
                name_span: D,
                value,
                span: D,
            }
        });
    (
        kind,
        name(),
        name(),
        prop::collection::vec(set_arg(), 1..3),
        prop::collection::vec(name(), 1..3),
        prop::collection::vec(opt, 0..3),
    )
        .prop_map(
            |(kind, treatment, outcome, fixed, mediators, options)| Shorthand {
                kind,
                treatment,
                outcome,
                fixed: if kind == ShorthandKind::Cde {
                    fixed
                } else {
                    vec![]
                },
                mediators: if matches!(kind, ShorthandKind::Nde | ShorthandKind::Nie) {
                    mediators
                } else {
                    vec![]
                },
                options,
                span: D,
            },
        )
}

fn sign() -> impl Strategy<Value = Sign> {
    prop_oneof![Just(Sign::Plus), Just(Sign::Minus)]
}

fn lin_expr() -> BoxedStrategy<LinExpr> {
    fn terms(factor: BoxedStrategy<Factor>) -> BoxedStrategy<LinExpr> {
        let body = prop_oneof![
            1 => rational().prop_map(|value| TermBody::Constant { value, span: D }),
            4 => (rational(), factor)
                .prop_map(|(coefficient, factor)| TermBody::Product { coefficient, coefficient_span: None, factor }),
        ];
        let term = (sign(), body).prop_map(|(sign, body)| Term {
            sign,
            body,
            span: D,
        });
        prop::collection::vec(term, 1..4)
            .prop_map(|terms| LinExpr { terms, span: D })
            .boxed()
    }
    let leaf_factor = prop_oneof![
        4 => prob().prop_map(Factor::Prob),
        2 => shorthand().prop_map(Factor::Shorthand),
        1 => name().prop_map(Factor::Parameter),
    ]
    .boxed();
    let leaf_factor2 = leaf_factor.clone();
    terms(leaf_factor)
        .prop_recursive(3, 24, 4, move |inner| {
            let f = prop_oneof![
                3 => leaf_factor2.clone(),
                1 => inner.prop_map(|expr| Factor::Group(Group { expr, span: D })),
            ]
            .boxed();
            terms(f)
        })
        .boxed()
}

fn rel() -> impl Strategy<Value = RelOp> {
    prop::sample::select(vec![Rel::Ge, Rel::Le, Rel::Eq, Rel::Gt, Rel::Lt])
        .prop_map(|rel| RelOp { rel, span: D })
}

fn constraint() -> impl Strategy<Value = Constraint> {
    let rt = (
        cf_term(true),
        rel(),
        prop_oneof![
            cf_term(true).prop_map(RtRhs::Term),
            level().prop_map(RtRhs::Level)
        ],
    )
        .prop_map(|(lhs, rel, rhs)| {
            Constraint::ResponseType(RtConstraint {
                lhs,
                rel,
                rhs,
                span: D,
            })
        });
    let pc = (lin_expr(), rel(), lin_expr()).prop_map(|(lhs, rel, rhs)| {
        Constraint::Probability(ProbConstraint {
            lhs,
            rel,
            rhs,
            span: D,
        })
    });
    prop_oneof![rt, pc]
}

/// Strings built from grammar tokens, so that random inputs reach deep parser states.
fn token_soup() -> impl Strategy<Value = String> {
    let tok = prop::sample::select(vec![
        "p",
        "{",
        "}",
        "(",
        ")",
        "X",
        "Y",
        "M",
        "=",
        "==",
        "0",
        "1",
        "2",
        "0.5",
        "1/2",
        "1/0",
        ";",
        ",",
        "+",
        "-",
        "*",
        "->",
        "|",
        "via",
        "ATE",
        "CDE",
        "NDE",
        "NIE",
        "PNS",
        "treat",
        "level0",
        "ref",
        ">=",
        "<",
        "≤",
        " ",
        "delta",
        "_",
        "!",
        "\n",
        "99999999999",
    ]);
    prop::collection::vec(tok, 0..40).prop_map(|v| v.concat())
}

fn vocab() -> Vocabulary {
    Vocabulary::new([("X", 2), ("Y", 3), ("M", 2), ("Z", 2)]).with_parameters(["delta"])
}

fn check_diagnostics(src: &str, diags: &[Diagnostic]) {
    for d in diags {
        if let Some(s) = d.span {
            assert!(s.start <= s.end && s.end <= src.len(), "{d:?} for {src:?}");
            assert!(
                src.is_char_boundary(s.start) && src.is_char_boundary(s.end),
                "{d:?} for {src:?}"
            );
        }
        if let Some(Suggestion { edit: Some(e), .. }) = &d.suggestion {
            assert!(
                e.span.start <= e.span.end && e.span.end <= src.len(),
                "{d:?} for {src:?}"
            );
        }
        assert_eq!(d.severity, d.code.severity());
        let _ = d.render(src);
        let _ = d.to_api_json(src, Some("/query"));
    }
}

fn exercise(src: &str) {
    let v = vocab();
    for vocab in [None, Some(&v)] {
        let a = analyze_query(src, vocab);
        check_diagnostics(src, &a.diagnostics);
        if let Some(c) = &a.canonical {
            assert_eq!(canonicalize_query(c).as_ref(), Ok(c), "{src:?}");
        }
        if let Some(r) = &a.resolved {
            let printed = r.print(&v);
            assert!(
                analyze_query(&printed, Some(&v)).resolved.is_some(),
                "{printed:?}"
            );
        }
        let a = analyze_constraint(src, vocab);
        check_diagnostics(src, &a.diagnostics);
        if let Some(c) = &a.canonical {
            assert_eq!(canonicalize_constraint(c).as_ref(), Ok(c), "{src:?}");
        }
        if let Some(r) = &a.resolved {
            let printed = r.print(&v);
            assert!(
                analyze_constraint(&printed, Some(&v)).resolved.is_some(),
                "{printed:?}"
            );
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, .. ProptestConfig::default() })]

    #[test]
    fn query_round_trip(expr in lin_expr()) {
        let q = Query { expr };
        let text = q.to_string();
        let back = parse_query(&text).unwrap_or_else(|d| panic!("{text:?}: {d:?}"));
        prop_assert_eq!(shape(&back), shape(&q), "{}", text);
        prop_assert_eq!(back.to_string(), text);
    }

    #[test]
    fn constraint_round_trip(c in constraint()) {
        let text = c.to_string();
        let back = parse_constraint(&text).unwrap_or_else(|d| panic!("{text:?}: {d:?}"));
        prop_assert_eq!(shape(&back), shape(&c), "{}", text);
        prop_assert_eq!(back.to_string(), text);
    }

    #[test]
    fn never_panics_on_arbitrary_strings(s in any::<String>()) {
        exercise(&s);
    }

    #[test]
    fn never_panics_on_token_soup(s in token_soup()) {
        exercise(&s);
    }

    #[test]
    fn never_panics_on_mutations(
        base in prop::sample::select(vec![
            "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}",
            "p{Y(M(X = 0), X = 1) = 1; M = 1} - 1/2*(p{Y = 1} + 0.5)",
            "NDE(X -> Y via M; ref = 1) + CDE(X -> Y | M = 0)",
            "X(Z = 1) >= X(Z = 0)",
            "Y(X = 1, M = M) ≥ Y(X = 0, M = M)",
            "p{X(Z = 1) = 0; X(Z = 0) = 1} <= delta",
        ]),
        edits in prop::collection::vec((any::<prop::sample::Index>(), any::<char>(), 0u8..3), 1..4),
    ) {
        let mut s: Vec<char> = base.chars().collect();
        for (idx, c, op) in edits {
            let i = idx.index(s.len() + 1);
            match op {
                0 if i < s.len() => { s.remove(i); }
                1 if i < s.len() => s[i] = c,
                _ => s.insert(i, c),
            }
        }
        exercise(&s.into_iter().collect::<String>());
    }
}

#[test]
fn deep_nesting_is_a_diagnostic_not_a_stack_overflow() {
    for n in [10, 100, 10_000] {
        let q = format!("{}p{{Y = 1}}{}", "(".repeat(n), ")".repeat(n));
        let r = parse_query(&q);
        if n > MAX_DEPTH {
            assert_eq!(r.unwrap_err()[0].code, Code::LimitExceeded);
        } else {
            assert!(r.is_ok());
        }
        let t = format!("p{{{}X = 1{} = 1}}", "Y(".repeat(n), ")".repeat(n));
        let r = parse_query(&t);
        if n > MAX_DEPTH {
            assert_eq!(r.unwrap_err()[0].code, Code::LimitExceeded);
        }
        exercise(&q);
        exercise(&t);
    }
}
