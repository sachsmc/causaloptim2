use super::*;

fn vocab() -> Vocabulary {
    Vocabulary::new([
        ("Z", 2),
        ("X", 3),
        ("M", 2),
        ("Y", 2),
        ("W1", 2),
        ("W2", 2),
        ("W3", 2),
    ])
    .with_parameters(["delta", "eps"])
}

fn canon_q(s: &str) -> String {
    canonicalize_query(s).unwrap_or_else(|d| panic!("{s:?}: {d:?}"))
}

fn canon_c(s: &str) -> String {
    canonicalize_constraint(s).unwrap_or_else(|d| panic!("{s:?}: {d:?}"))
}

fn codes<T, R>(a: &Analysis<T, R>) -> Vec<&'static str> {
    a.diagnostics.iter().map(|d| d.code.as_str()).collect()
}

#[test]
fn crate_name_matches_package() {
    assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
}

#[test]
fn canonical_printing() {
    assert_eq!(
        canon_q("p{Y(X=1)=1}-p{Y(X=0)=1}"),
        "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}"
    );
    assert_eq!(canon_q(" + 1*p{Y = 01}"), "p{Y = 1}");
    assert_eq!(
        canon_q("-0.50 p{Y=1} + 2/4*(p{Y=1} - .25)"),
        "-1/2*p{Y = 1} + 1/2*(p{Y = 1} - 1/4)"
    );
    assert_eq!(
        canon_q("ATE(X->Y;treat=2,level=0)"),
        "ATE(X -> Y; treat = 2, level = 0)"
    );
    assert_eq!(canon_q("CDE(X->Y|M=0,W1=1)"), "CDE(X -> Y | M = 0, W1 = 1)");
    assert_eq!(
        canon_q("NDE(X->Y via M,W1;ref=1)"),
        "NDE(X -> Y via M, W1; ref = 1)"
    );
    assert_eq!(
        canon_q("p{W3(W2(W1=0),W1=1)=1;W2(W1=1)=1}"),
        "p{W3(W2(W1 = 0), W1 = 1) = 1; W2(W1 = 1) = 1}"
    );
    assert_eq!(canon_c("X(Z=1)>=X(Z=0)"), "X(Z = 1) >= X(Z = 0)");
    assert_eq!(
        canon_c("Y(X=1,M=M)≥Y(X=0,M=M)"),
        "Y(X = 1, M = M) >= Y(X = 0, M = M)"
    );
    assert_eq!(canon_c("X(Z = 1) = 1"), "X(Z = 1) == 1");
    assert_eq!(
        canon_c("p{X(Z=1)=0;X(Z=0)=1}≤delta"),
        "p{X(Z = 1) = 0; X(Z = 0) = 1} <= delta"
    );
    assert_eq!(canon_c("ATE(X -> Y) >= 0"), "ATE(X -> Y) >= 0");
    // keyword rule: `pX` is a variable name, not `p` followed by X
    assert_eq!(canon_c("pX(Z=1) >= pX(Z=0)"), "pX(Z = 1) >= pX(Z = 0)");
    // IDENT is not maximal in the grammar: `Yvia M` is `Y via M` (as in spec/tools/ebnf.py)
    assert_eq!(canon_q("NDE(X->Yvia M)"), "NDE(X -> Y via M)");
    assert_eq!(canon_q("NIE(X->Yviavia M)"), "NIE(X -> Yvia via M)");
}

#[test]
fn ast_shape_and_spans() {
    let src = "2*p{Y(X = 1) = 1}";
    let q = parse_query(src).unwrap();
    let t = &q.expr.terms[0];
    let TermBody::Product {
        coefficient,
        coefficient_span,
        factor: Factor::Prob(p),
    } = &t.body
    else {
        panic!("{t:?}")
    };
    assert_eq!(*coefficient, Rational::from_int(2));
    assert_eq!(coefficient_span.unwrap().slice(src), "2");
    assert_eq!(p.span.slice(src), "p{Y(X = 1) = 1}");
    let Event::Counterfactual { term, level, .. } = &p.events[0] else {
        panic!()
    };
    assert_eq!(term.span.slice(src), "Y(X = 1)");
    assert_eq!(level.span.slice(src), "1");
    assert_eq!(term.args[0].span().slice(src), "X = 1");
    // JSON
    let j = serde_json::to_value(&q).unwrap();
    assert_eq!(j["expr"]["terms"][0]["body"]["type"], "product");
    assert_eq!(j["expr"]["terms"][0]["body"]["coefficient"], "2");
    let back: Query = serde_json::from_value(j).unwrap();
    assert_eq!(back, q);
}

#[test]
fn constraint_dispatch() {
    assert!(matches!(
        parse_constraint("X(Z=1) >= X(Z=0)").unwrap(),
        Constraint::ResponseType(_)
    ));
    assert!(matches!(
        parse_constraint("p{Y=1} <= 1/2").unwrap(),
        Constraint::Probability(_)
    ));
    assert!(matches!(
        parse_constraint("NDE(X -> Y via M) >= 0").unwrap(),
        Constraint::Probability(_)
    ));
    // a variable named like a shorthand keyword is parsed (and then rejected as reserved)
    let a = analyze_constraint("ATE(X = 1) >= 0", None);
    assert!(matches!(a.ast, Some(Constraint::ResponseType(_))));
    assert_eq!(codes(&a), ["Q005"]);
}

#[test]
fn rejects_what_the_grammar_rejects() {
    for s in [
        "",
        "p{}",
        "p{Y(X = 1)}",
        "p{Y(X = 1) = 1",
        "p{Y(X = 1) = 1} -",
        "p{Y(X = 1) = 1} p{Y = 1}",
        "p{Y(X = -1) = 1}",
        "p{Y(X = 1.5) = 1}",
        "p{Y(X = M) = 1}",
        "p{Y() = 1}",
        "p{Y(X == 1) = 1}",
        "2*3",
        "p{Y=1} * p{X=1}",
        "1 / 2 p{Y=1}",
        "Y(X=1)",
        "NDE(X -> via M)",
        "ATE(X - > Y)",
        "ATE(X -> Y; foo = 1)",
        "CDE(X -> Y via M)",
        "p{Y=1} >= 0",
    ] {
        assert!(parse_query(s).is_err(), "query should be rejected: {s:?}");
    }
    for s in [
        "X(Z=1) != X(Z=0)",
        "X(Z=1) >= ",
        "X(Z=1) >= Y",
        "X(Z=1) >= X(Z=0) >= 1",
        "X(Z=1) - X(Z=0) >= 0",
        "p{Y=1}",
    ] {
        assert!(
            parse_constraint(s).is_err(),
            "constraint should be rejected: {s:?}"
        );
    }
}

#[test]
fn syntax_codes() {
    let first = |s: &str| parse_query(s).unwrap_err()[0].code.as_str();
    assert_eq!(first("p{Y_1 = 1}"), "Q001");
    assert_eq!(first("p{Y(X = 1) = 1"), "Q002");
    assert_eq!(first("p{Y(X = 1} = 1)"), "Q002");
    assert_eq!(first("p{Y(X = 1) = 1}}"), "Q002");
    assert_eq!(first("p{Y(X = 1) = 1} p{Y = 1}"), "Q003");
    assert_eq!(first("p{Y(X = 1) = 1} +"), "Q004");
    assert_eq!(first("p{Y = 99999999999}"), "Q006");
    assert_eq!(
        first(&format!("{}p{{Y = 1}}{}", "(".repeat(100), ")".repeat(100))),
        "Q006"
    );
    assert_eq!(first("1/0*p{Y = 1}"), "Q103");
    let d = &parse_query("p{Y(X = 1) = 1} -").unwrap_err()[0];
    assert_eq!(d.span, Some(Span::new(16, 17)));
}

#[test]
fn well_formedness_codes() {
    let q = |s: &str| codes(&analyze_query(s, None)).join(",");
    let c = |s: &str| codes(&analyze_constraint(s, None)).join(",");
    assert_eq!(q("p{Y(Y = 1) = 1}"), "Q104");
    assert_eq!(q("p{Y(M(X = 1, X = 0)) = 1}"), "Q105");
    assert_eq!(q("p{Y(M(X = 1, X = 1)) = 1}"), "W106");
    assert_eq!(q("p{Y = 1; Y = 0}"), "W112");
    assert_eq!(q("p{Y(X = 1) = 1; Y(X = 1) = 0}"), "W112");
    assert_eq!(q("p{Y(X = 1) = 1; Y(X = 0) = 0}"), "");
    assert_eq!(q("p{Y = 1} - delta"), "Q108");
    assert_eq!(q("p{p = 1}"), "Q005");
    assert_eq!(q("ATE(X -> X)"), "Q111");
    assert_eq!(q("NDE(X -> Y via Y)"), "Q111");
    assert_eq!(q("NDE(X -> Y via M, M)"), "Q111");
    assert_eq!(q("ATE(X -> Y; ref = 1)"), "Q111");
    assert_eq!(q("PNS(X -> Y; level0 = 1, level0 = 0)"), "Q111");
    assert_eq!(q("CDE(X -> Y | X = 1)"), "Q111");
    assert_eq!(c("p{Y = 1} < delta"), "Q110");
    assert_eq!(c("X(Z = 1) > X(Z = 0)"), "");
    // W106 fix deletes the duplicate together with its comma
    let a = analyze_query("p{Y(X = 1, X = 1) = 1}", None);
    let e = a.diagnostics[0]
        .suggestion
        .as_ref()
        .unwrap()
        .edit
        .as_ref()
        .unwrap();
    assert_eq!(e.span.slice("p{Y(X = 1, X = 1) = 1}"), ", X = 1");
}

#[test]
fn resolution() {
    let v = vocab();
    let q = |s: &str| codes(&analyze_query(s, Some(&v))).join(",");
    let c = |s: &str| codes(&analyze_constraint(s, Some(&v))).join(",");
    assert_eq!(q("p{Y(X = 2) = 1}"), "");
    assert_eq!(q("p{Y(X = 3) = 1}"), "Q102");
    assert_eq!(q("p{Y(X = 1) = 2}"), "Q102");
    assert_eq!(q("p{Yy(X = 1) = 1}"), "Q101");
    assert_eq!(q("p{Y(Q = 1) = 1}"), "Q101");
    assert_eq!(q("ATE(X -> Y; treat = 3)"), "Q102");
    assert_eq!(q("ATE(X -> Y; level = 2)"), "Q102");
    assert_eq!(q("CDE(X -> Y | M = 2)"), "Q102");
    assert_eq!(q("NDE(X -> Y via Q)"), "Q101");
    assert_eq!(c("X(Z = 1) == 3"), "Q102");
    assert_eq!(c("X(Z = 1) == 2"), "");
    assert_eq!(c("Y(X = 1, M = M) >= Y(X = 0, M = M)"), "");
    assert_eq!(c("Y(X = 1, M = Q) >= Y(X = 0, M = Q)"), "Q101,Q101");
    assert_eq!(c("p{Y = 1} <= delta + 1/2*eps"), "");
    assert_eq!(c("p{Y = 1} <= gamma"), "Q109");
    assert_eq!(c("p{Y = 1} <= Y"), "Q109");
    let d = &analyze_query("p{Yy(X = 1) = 1}", Some(&v)).diagnostics[0];
    assert_eq!(
        d.suggestion.as_ref().unwrap().edit.as_ref().unwrap().text,
        "Y"
    );
}

#[test]
fn resolved_forms() {
    let v = vocab();
    let r = |s: &str| analyze_query(s, Some(&v)).resolved.unwrap().print(&v);
    // repeated terms add (Sina's test); trailing whitespace is insignificant
    assert_eq!(r("p{Y(X=1)=1} + p{Y(X=1)=1} "), "2*p{Y(X = 1) = 1}");
    assert_eq!(r("p{Y = 1} - p{Y = 1}"), "0");
    assert_eq!(
        r("1/2*(p{Y = 1} - p{M = 1}) + 1"),
        "1/2*p{Y = 1} - 1/2*p{M = 1} + 1"
    );
    // argument order is irrelevant: arguments are sorted, so these are like terms
    assert_eq!(
        r("p{Y(X = 1, Z(X = 1)) = 1} - p{Y(Z(X = 1), X = 1) = 1}"),
        "0"
    );
    // event order in a conjunction is irrelevant for combining
    assert_eq!(r("p{Y = 1; M = 0} + p{M = 0; Y = 1}"), "2*p{Y = 1; M = 0}");
    // identical events and duplicate arguments merged
    assert_eq!(
        r("p{Y(M(X = 1, X = 1)) = 1; Y(M(X = 1)) = 1}"),
        "p{Y(M(X = 1)) = 1}"
    );
    // shorthands (spec/query-language.md §4.3)
    assert_eq!(r("ATE(X -> Y)"), "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}");
    assert_eq!(
        r("ATE(X -> Y; treat = 2, control = 1, level = 0)"),
        "p{Y(X = 2) = 0} - p{Y(X = 1) = 0}"
    );
    assert_eq!(
        r("CDE(X -> Y | M = 0)"),
        "p{Y(M = 0, X = 1) = 1} - p{Y(M = 0, X = 0) = 1}"
    );
    assert_eq!(
        r("NDE(X -> Y via M)"),
        "p{Y(M(X = 0), X = 1) = 1} - p{Y(M(X = 0), X = 0) = 1}"
    );
    assert_eq!(
        r("NDE(X -> Y via M; ref = 1)"),
        "p{Y(M(X = 1), X = 1) = 1} - p{Y(M(X = 1), X = 0) = 1}"
    );
    assert_eq!(
        r("NIE(X -> Y via M)"),
        "p{Y(M(X = 1), X = 1) = 1} - p{Y(M(X = 0), X = 1) = 1}"
    );
    assert_eq!(r("PNS(X -> Y)"), "p{Y(X = 1) = 1; Y(X = 0) = 0}");
    assert_eq!(
        r("PNS(X -> Y; level = 0, level0 = 1)"),
        "p{Y(X = 1) = 0; Y(X = 0) = 1}"
    );
}

#[test]
fn nde_plus_nie_is_ate() {
    // Y(t, M(c)) - Y(c, M(c)) + Y(t, M(t)) - Y(t, M(c)) = Y(t, M(t)) - Y(c, M(c)), which is
    // the ATE once path completion turns Y(X = x) into Y(M(X = x), X = x).
    let v = vocab();
    let r = |s: &str| analyze_query(s, Some(&v)).resolved.unwrap().print(&v);
    assert_eq!(
        r("NDE(X -> Y via M) + NIE(X -> Y via M)"),
        "-p{Y(M(X = 0), X = 0) = 1} + p{Y(M(X = 1), X = 1) = 1}"
    );
}

#[test]
fn resolved_constraints() {
    let v = vocab();
    let r = |s: &str| analyze_constraint(s, Some(&v)).resolved.unwrap().print(&v);
    assert_eq!(
        r("Y(X = 1, M = 0) >= Y(M = 0, X = 0)"),
        "Y(M = 0, X = 1) >= Y(M = 0, X = 0)"
    );
    assert_eq!(r("X(Z = 1) = 1"), "X(Z = 1) == 1");
    assert_eq!(r("2*p{Y = 1} <= delta + delta"), "2*p{Y = 1} <= 2*delta");
    assert_eq!(
        r("ATE(X -> Y) >= 0"),
        "p{Y(X = 1) = 1} - p{Y(X = 0) = 1} >= 0"
    );
    let res = analyze_constraint("p{Y = 1} <= delta", Some(&v))
        .resolved
        .unwrap();
    let ResolvedConstraint::Probability { rhs, .. } = res else {
        panic!()
    };
    assert_eq!(rhs.parameters[0].param, ParamId(0));
}

#[test]
fn analysis_serialises() {
    let v = vocab();
    let a = analyze_query("p{Yy(X = 1) = 1}", Some(&v));
    let j = serde_json::to_value(&a).unwrap();
    assert_eq!(j["diagnostics"][0]["code"], "Q101");
    assert_eq!(
        j["diagnostics"][0]["span"],
        serde_json::json!({"start": 2, "end": 4})
    );
    let back: Vec<Diagnostic> = serde_json::from_value(j["diagnostics"].clone()).unwrap();
    assert_eq!(back, a.diagnostics);
    let api = a.diagnostics[0].to_api_json("p{Yy(X = 1) = 1}", Some("/query"));
    assert_eq!(api["fix"], "did you mean `Y`?");
}

#[test]
fn vocabulary_from_cobound() {
    let doc = serde_json::json!({
        "variables": [{"name": "X", "levels": 2}, {"name": "Y", "levels": 3}],
        "parameters": [{"name": "delta", "lower": "0", "upper": "1"}]
    });
    let v = Vocabulary::from_cobound(&doc).unwrap();
    assert_eq!(v.levels(v.var("Y").unwrap()), 3);
    assert_eq!(v.param("delta"), Some(ParamId(0)));
    assert!(Vocabulary::from_cobound(&serde_json::json!({})).is_err());
}
