//! `insta` snapshots of the diagnostics for malformed inputs (one snapshot per input:
//! the rendered diagnostics followed by their JSON).

use co_query::*;

fn vocab() -> Vocabulary {
    Vocabulary::new([("Z", 2), ("X", 2), ("M", 2), ("Y", 2)]).with_parameters(["delta"])
}

fn report(start: &str, src: &str) -> String {
    let v = vocab();
    let diags = match start {
        "query" => analyze_query(src, Some(&v)).diagnostics,
        _ => analyze_constraint(src, Some(&v)).diagnostics,
    };
    assert!(!diags.is_empty(), "{src:?} has no diagnostics");
    // JSON round trip
    let json = serde_json::to_string_pretty(&diags).unwrap();
    let back: Vec<Diagnostic> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, diags);
    let rendered: String = diags.iter().map(|d| d.render(src)).collect();
    format!("{start}: {src:?}\n---- rendered\n{rendered}---- json\n{json}\n")
}

macro_rules! snap {
    ($name:ident, $start:literal, $src:literal) => {
        #[test]
        fn $name() {
            insta::assert_snapshot!(stringify!($name), report($start, $src));
        }
    };
}

// syntax
snap!(empty_input, "query", "");
snap!(unclosed_brace, "query", "p{Y(X = 1) = 1");
snap!(mismatched_brackets, "query", "p{Y(X = 1} = 1)");
snap!(unmatched_closer, "query", "p{Y(X = 1) = 1}}");
snap!(dangling_operator, "query", "p{Y(X = 1) = 1} -");
snap!(
    dangling_operator_constraint,
    "constraint",
    "p{Y = 1} >= 0 +"
);
snap!(missing_operator, "query", "p{Y(X = 1) = 1} p{Y(X = 0) = 1}");
snap!(bad_character, "query", "p{Y_1 = 1}");
snap!(not_equal, "constraint", "X(Z = 1) != X(Z = 0)");
snap!(unicode_minus, "query", "p{Y = 1} − p{Y = 0}");
snap!(
    comma_between_events,
    "query",
    "p{Y(X = 1) = 1, X(Z = 1) = 0}"
);
snap!(missing_level, "query", "p{Y(X = 1)}");
snap!(decimal_level, "query", "p{Y(X = 1.5) = 1}");
snap!(double_equals_in_argument, "query", "p{Y(X == 1) = 1}");
snap!(counterfactual_outside_p, "query", "Y(X = 1)");
snap!(zero_denominator, "query", "1/0*p{Y = 1}");
snap!(level_too_large, "query", "p{Y = 99999999999}");
snap!(unknown_option, "query", "ATE(X -> Y; trea = 1)");
snap!(dangling_via, "query", "NDE(X -> Y via)");
snap!(quantifier_in_query, "query", "p{Y(X = M) = 1}");
// well-formedness
snap!(reserved_name, "query", "p{p = 1}");
snap!(own_outcome, "query", "p{Y(Y = 1) = 1}");
snap!(conflicting_arguments, "query", "p{Y(M(X = 1, X = 0)) = 1}");
snap!(duplicate_argument, "query", "p{Y(M(X = 1, X = 1)) = 1}");
snap!(parameter_in_query, "query", "p{Y = 1} - delta");
snap!(strict_relation, "constraint", "p{Y = 1} < delta");
snap!(
    shorthand_misuse,
    "query",
    "NDE(X -> Y via Y; level0 = 1, ref = 0, ref = 1)"
);
snap!(contradictory_events, "query", "p{Y = 1; Y = 0}");
// resolution
snap!(unknown_variable, "query", "p{Yy(X = 1) = 1}");
snap!(unknown_variable_no_suggestion, "query", "p{Y(Q = 1) = 1}");
snap!(level_out_of_range, "query", "p{Y(X = 2) = 1}");
snap!(level_out_of_range_constraint, "constraint", "X(Z = 1) == 2");
snap!(option_level_out_of_range, "query", "ATE(X -> Y; treat = 3)");
snap!(
    undeclared_parameter,
    "constraint",
    "p{Y = 1} <= delta + gamma"
);
snap!(
    several_errors,
    "query",
    "p{Yy(X = 2) = 1} - p{Y(Y = 1) = 3}"
);
