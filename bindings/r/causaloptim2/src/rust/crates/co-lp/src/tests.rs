use super::*;
use crate::eval::{compile_term, ProbProgram};
use crate::pnf::{interventional_matrix, pnf_term};
use co_model::{Model, SideOrigin};
use co_query::{RProb, RTerm, Rational, Vocabulary};

#[test]
fn crate_name_matches_package() {
    assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
}

// ---- helpers ------------------------------------------------------------------------------

/// A small DAG written as `(variable, parents)` pairs.
type GraphSpec = &'static [(&'static str, &'static [&'static str])];

/// A binary DAG from `(name, parents)` pairs, in the given (declaration) order.
fn dag(spec: &[(&str, &[&str])]) -> Dag {
    let names: Vec<String> = spec.iter().map(|(n, _)| n.to_string()).collect();
    let idx = |n: &str| names.iter().position(|m| m == n).unwrap();
    let parents = spec
        .iter()
        .map(|(_, ps)| ps.iter().map(|p| idx(p)).collect())
        .collect();
    Dag::from_parents(names.clone(), vec![2; names.len()], parents)
}

fn vocab(d: &Dag) -> Vocabulary {
    Vocabulary::new(d.names.iter().cloned().zip(d.levels.iter().copied()))
}

fn prob(d: &Dag, text: &str) -> RProb {
    let a = co_query::analyze_query(text, Some(&vocab(d)));
    assert!(a.is_ok(), "{text}: {:?}", a.diagnostics);
    a.resolved.unwrap().form.terms[0].prob.clone()
}

fn term(d: &Dag, text: &str) -> RTerm {
    match &prob(d, &format!("p{{{text} = 0}}")).events[0] {
        co_query::REvent::Counterfactual { term, .. } => term.clone(),
        _ => panic!("not a counterfactual"),
    }
}

fn show_term(d: &Dag, t: &RTerm) -> String {
    t.to_ast(&vocab(d)).to_string()
}

fn all_funcs(d: &Dag) -> Vec<VarFunctions> {
    (0..d.n())
        .map(|v| VarFunctions::all(d, v).unwrap())
        .collect()
}

/// Every full assignment of response functions (small graphs only).
fn for_all_assignments(funcs: &[VarFunctions], mut f: impl FnMut(&[u32])) {
    let n = funcs.len();
    let mut cur = vec![0u32; n];
    loop {
        f(&cur);
        let mut i = 0;
        while i < n {
            cur[i] += 1;
            if (cur[i] as usize) < funcs[i].len() {
                break;
            }
            cur[i] = 0;
            i += 1;
        }
        if i == n {
            return;
        }
    }
}

/// Lean `Query.hEval` transcription (spec/tools/complete.py `heval`).
fn heval(
    a: &std::collections::BTreeMap<(usize, Vec<usize>), u32>,
    d: &Dag,
    funcs: &[VarFunctions],
    assign: &[u32],
    node: usize,
    path: &[usize],
) -> u32 {
    if let Some(&v) = a.get(&(node, path.to_vec())) {
        return v;
    }
    let mut p2 = vec![node];
    p2.extend_from_slice(path);
    let vals: Vec<u32> = d.parents[node]
        .iter()
        .map(|&p| heval(a, d, funcs, assign, p, &p2))
        .collect();
    let vf = &funcs[node];
    let k: usize = vals
        .iter()
        .zip(&vf.strides)
        .map(|(&v, &s)| v as usize * s)
        .sum();
    vf.output(assign[node] as usize, k)
}

const IV_MED: GraphSpec = &[("Z", &[]), ("X", &["Z"]), ("M", &["X"]), ("Y", &["M", "X"])];
const MED: GraphSpec = &[("X", &[]), ("M", &["X"]), ("Y", &["M", "X"])];
const IV: GraphSpec = &[("Z", &[]), ("X", &["Z"]), ("Y", &["X"])];
const CHAIN: GraphSpec = &[
    ("X", &[]),
    ("M1", &["X"]),
    ("M2", &["M1", "X"]),
    ("Y", &["M2", "X"]),
];
const FIG2: GraphSpec = &[("W1", &[]), ("W2", &["W1"]), ("W3", &["W1", "W2"])];

// ---- response functions -------------------------------------------------------------------

#[test]
fn response_function_codes_follow_1x_numbering() {
    let d = dag(IV);
    let x = VarFunctions::all(&d, 1).unwrap();
    assert_eq!(x.len(), 4);
    // code = Σ_k f(config k)·2^k: 1 = (Z=0→1, Z=1→0), 2 = (0→0, 1→1)
    assert_eq!(x.outputs(1), &[1, 0]);
    assert_eq!(x.outputs(2), &[0, 1]);
    assert_eq!(x.label(2), Some("complier"));
    assert_eq!(x.label(1), Some("defier"));
    assert_eq!(x.describe(2, &d), "Z=0→0, Z=1→1");
    let z = VarFunctions::all(&d, 0).unwrap();
    assert_eq!(z.describe(1, &d), "Z = 1");
    let d = dag(MED);
    let y = VarFunctions::all(&d, 2).unwrap();
    assert_eq!(y.len(), 16);
    assert_eq!(y.n_configs, 4);
    // parents (X, M) in declaration order; X fastest
    assert_eq!(y.config_values(1), vec![1, 0]);
    // 1.x lists right-side parents first: with X on the left, M becomes the fastest parent
    let is_right = [false, true, true];
    let f = 2usize; // outputs [0,1,0,0]: 1 only at X=1, M=0
    assert_eq!(y.outputs(f), &[0, 1, 0, 0]);
    assert_eq!(y.index_1x(f, &is_right), 4); // 1.x configuration (M=0,X=1) is index 2 -> 2^2
    assert_eq!(y.index_1x(f, &[true, true, true]), 2);
}

#[test]
fn monotone_edges_remove_decreasing_functions() {
    let d = dag(IV);
    let mut x = VarFunctions::all(&d, 1).unwrap();
    x.retain_monotone_in(0);
    assert_eq!(x.codes, vec![0, 2, 3]); // the defier (code 1) is removed
    let d3 = Dag::from_parents(
        vec!["Z".into(), "X".into()],
        vec![3, 2],
        vec![vec![], vec![0]],
    );
    let mut x = VarFunctions::all(&d3, 1).unwrap();
    x.retain_monotone_in(0);
    // non-decreasing 0/1 sequences of length 3: 000, 001, 011, 111
    assert_eq!(x.len(), 4);
}

// ---- Rule P -------------------------------------------------------------------------------

#[test]
fn pnf_matches_the_spec_table() {
    // spec/query-language.md §5.3 (from spec/tools/complete.py)
    let cases: &[(GraphSpec, &str, &str)] = &[
        (IV, "Y(Z = 1)", "Y(X(Z = 1))"),
        (MED, "Y(X = 1)", "Y(M(X = 1), X = 1)"),
        (MED, "Y(M(X = 0), X = 1)", "Y(M(X = 0), X = 1)"),
        (MED, "Y(M(X = 0))", "Y(M(X = 0))"),
        (CHAIN, "Y(X = 1)", "Y(M2(M1(X = 1), X = 1), X = 1)"),
        (
            CHAIN,
            "Y(M2(X = 0), X = 1)",
            "Y(M2(M1(X = 0), X = 0), X = 1)",
        ),
        (FIG2, "W3(W2(W1 = 0), W1 = 1)", "W3(W1 = 1, W2(W1 = 0))"),
        (IV_MED, "Y(X = 1)", "Y(M(X = 1), X = 1)"),
    ];
    for (g, written, expanded) in cases {
        let d = dag(g);
        let t = term(&d, written);
        assert_eq!(show_term(&d, &pnf_term(&t, &d)), *expanded, "{written}");
    }
}

#[test]
fn interventional_matrix_matches_paper_fig2() {
    let d = dag(FIG2);
    // W3(W2(W1 = 0), W1 = 1): A_3(W1, W1→W2→W3) = 0, A_3(W1, W1→W3) = 1
    let a = interventional_matrix(&term(&d, "W3(W2(W1 = 0), W1 = 1)"), &d);
    let want: std::collections::BTreeMap<(usize, Vec<usize>), u32> =
        [((0, vec![1, 2]), 0), ((0, vec![2]), 1)]
            .into_iter()
            .collect();
    assert_eq!(a, want);
    // W3(W2 = 0, W1 = 1): A_3(W1, W1→W3) = 1, A_3(W2, W2→W3) = 0
    let a = interventional_matrix(&term(&d, "W3(W2 = 0, W1 = 1)"), &d);
    let want: std::collections::BTreeMap<(usize, Vec<usize>), u32> =
        [((0, vec![2]), 1), ((1, vec![2]), 0)].into_iter().collect();
    assert_eq!(a, want);
}

#[test]
fn compiled_evaluation_equals_heval_and_pnf_on_the_worked_examples() {
    let cases: &[(GraphSpec, &str)] = &[
        (IV_MED, "Y(X = 1)"),
        (IV_MED, "Y(M(X = 1), X = 1)"),
        (MED, "Y(X = 1)"),
        (MED, "Y(M(X = 0), X = 1)"),
        (MED, "Y(M(X = 0))"),
        (IV, "Y(Z = 1)"),
        (CHAIN, "Y(M2(X = 0), X = 1)"),
        (CHAIN, "Y(X = 1)"),
        (FIG2, "W3(W2(W1 = 0), W1 = 1)"),
        (FIG2, "W3(W2 = 0, W1 = 1)"),
    ];
    for (g, text) in cases {
        let d = dag(g);
        let funcs = all_funcs(&d);
        let t = term(&d, text);
        let prog = compile_term(&d, &t);
        let prog_pnf = compile_term(&d, &pnf_term(&t, &d));
        let a = interventional_matrix(&t, &d);
        let mut scratch = Vec::new();
        let mut n = 0;
        for_all_assignments(&funcs, |assign| {
            let v = prog.eval(&funcs, assign, &mut scratch);
            assert_eq!(v, heval(&a, &d, &funcs, assign, t.var.0, &[]), "{text}");
            assert_eq!(v, prog_pnf.eval(&funcs, assign, &mut scratch), "{text}");
            n += 1;
        });
        assert!(n >= 32);
    }
}

#[test]
fn programs_consult_and_force_the_right_variables() {
    let d = dag(IV);
    let p = compile_term(&d, &term(&d, "Y(Z = 1)"));
    assert_eq!(p.consulted().into_iter().collect::<Vec<_>>(), vec![1, 2]);
    assert_eq!(p.forced().into_iter().collect::<Vec<_>>(), vec![0]);
    let d = dag(MED);
    // Y(M(X = 0)): X is natural on X -> Y, so X's response function is consulted
    let p = compile_term(&d, &term(&d, "Y(M(X = 0))"));
    assert_eq!(p.consulted().into_iter().collect::<Vec<_>>(), vec![0, 1, 2]);
}

// ---- models -------------------------------------------------------------------------------

fn model(json: &str) -> Model {
    Model::from_json_str(json).unwrap_or_else(|e| panic!("{e:?}"))
}

fn iv_model(extra: &str) -> Model {
    model(&format!(
        r#"{{"schema_version": "1.0.0",
        "variables": [{{"name": "Z", "levels": 2}}, {{"name": "X", "levels": 2}}, {{"name": "Y", "levels": 2}}],
        "edges": [{{"from": "Z", "to": "X"}}, {{"from": "X", "to": "Y"}}],
        "latent_sets": [{{"members": ["X", "Y"]}}]{extra}}}"#
    ))
}

#[test]
fn iv_ate_matrices() {
    let m = iv_model(r#", "query": "ATE(X -> Y)""#);
    let c = compile(&m, &CompileOptions::default()).unwrap();
    assert_eq!(
        c.sides.right.iter().copied().collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(c.full.p.n_rows(), 8);
    assert_eq!(c.full.n_cols(), 16);
    // every column has one 1 per value of Z
    assert!(c.full.p.columns.iter().all(|col| col.len() == 2));
    // Λ: p{Z = z}; P* = Λ P
    let lam = c.full.p.lambda().unwrap();
    assert_eq!(lam[0].unwrap().symbol, "p_Z_0");
    assert_eq!(c.full.p.rows[0].symbol, "p_X_0_Y_0__Z_0");
    assert_eq!(c.full.p.rows[0].display, "p[X=0,Y=0|Z=0]");
    let alpha = &c.full.objective.as_ref().unwrap().alpha;
    let sum: i64 = alpha
        .iter()
        .map(|a| a.to_string().parse::<i64>().unwrap())
        .sum();
    assert_eq!(sum, 0); // 4 helped (+1), 4 hurt (-1), 8 zeros
    assert_eq!(c.only_r.len(), 2);
    assert!(c.only_r.iter().all(|r| r.check.holds && r.check.syntactic));
    assert_eq!(c.sharpness_reasons, vec!["conditions_hold".to_string()]);
    assert_eq!(c.model_used.n_response_types, Some(16));
    let table = c.response_type_table();
    assert_eq!(table.types.len(), 16);
    assert_eq!(table.variables[0].variable, "X");
    assert_eq!(table.types[0].name_1x, "q0_0");
    assert_eq!(table.types[0].name, "X:never-taker Y:never-taker");
    // serialisable for the explain panels
    let j = serde_json::to_value(&table).unwrap();
    assert_eq!(j["variables"][0]["functions"][2]["label"], "complier");
}

#[test]
fn contaminated_iv_fails_only_r_with_fixed_sides_and_relaxes_otherwise() {
    let base = r#"{"schema_version": "1.0.0",
        "variables": [{"name": "Z", "levels": 2}, {"name": "X", "levels": 2}, {"name": "Y", "levels": 2}],
        "edges": [{"from": "Z", "to": "X"}, {"from": "X", "to": "Y"}, {"from": "Z", "to": "Y"}],
        "latent_sets": [{"members": ["X", "Y"]}], "query": "p{Y(X = 1) = 1}" SIDES}"#;
    let fixed = model(&base.replace(
        "SIDES",
        r#", "sides": {"left": ["Z"], "right": ["X", "Y"]}"#,
    ));
    let e = compile(&fixed, &CompileOptions::default()).unwrap_err();
    let d = e.diagnostics.iter().find(|d| d.code == "Q120").unwrap();
    assert!(d.message.contains("`Y(X = 1) = 1`"), "{}", d.message);
    assert!(d.message.contains("variable Z"), "{}", d.message);
    assert_eq!(d.nodes, vec!["Z".to_string()]);
    assert_eq!(d.path.as_deref(), Some("/query"));
    assert!(d.span.is_some());

    let auto = model(&base.replace("SIDES", ""));
    let c = compile(&auto, &CompileOptions::default()).unwrap();
    assert_eq!(c.sides.origin, SideOrigin::Enlarged);
    assert!(c.sides.left.is_empty());
    assert!(c.diagnostics.iter().any(|d| d.code == "L207"));
    // without relaxation the automatic sides fail like the fixed ones
    let no_relax = CompileOptions {
        relax_sides: false,
        ..CompileOptions::default()
    };
    assert_eq!(
        compile(&auto, &no_relax).unwrap_err().error_codes(),
        vec!["Q120"]
    );
}

#[test]
fn ett_numerator_fails_only_r_for_the_iv_partition() {
    // spec/query-language.md §7
    let m = iv_model(
        r#", "sides": {"left": ["Z"], "right": ["X", "Y"]}, "query": "p{Y(X = 1) = 1; X = 1}""#,
    );
    let e = compile(&m, &CompileOptions::default()).unwrap_err();
    let d = &e.diagnostics[0];
    assert_eq!(d.code, "Q120");
    assert!(d.message.contains("the event `X = 1`"), "{}", d.message);
}

#[test]
fn only_r_accepts_more_than_conditions_5_6() {
    // With X(Z = 1) == X(Z = 0), X's response function is constant in Z, so the factual event
    // X = 1 does not depend on Z although it is a factual event with a non-empty left side.
    let m = iv_model(
        r#", "sides": {"left": ["Z"], "right": ["X", "Y"]},
        "constraints": ["X(Z = 1) == X(Z = 0)"], "query": "p{Y(X = 1) = 1; X = 1}""#,
    );
    let c = compile(&m, &CompileOptions::default()).unwrap();
    assert!(c.only_r[0].check.holds);
    assert!(!c.only_r[0].check.syntactic);
    assert!(c.sharpness_reasons.contains(&"only_r_holds".to_string()));
    assert_eq!(c.full.n_cols(), 8); // 2 constant X functions times 4 Y functions
}

#[test]
fn path_completion_cases_expand_and_match_explicit_nesting() {
    let g = |q: &str| {
        model(&format!(
            r#"{{"schema_version": "1.0.0",
            "variables": [{{"name": "X", "levels": 2}}, {{"name": "M1", "levels": 2}}, {{"name": "Y", "levels": 2}}],
            "edges": [{{"from": "M1", "to": "Y"}}, {{"from": "X", "to": "M1"}}, {{"from": "X", "to": "Y"}}],
            "latent_sets": [{{"members": ["M1", "Y"]}}],
            "sides": {{"left": ["X"], "right": ["M1", "Y"]}}, "query": "{q}"}}"#
        ))
    };
    let imp = compile(&g("p{Y(X = 1) = 1}"), &CompileOptions::default()).unwrap();
    let exp = compile(&g("p{Y(M1(X = 1), X = 1) = 1}"), &CompileOptions::default()).unwrap();
    assert_eq!(
        imp.query_expanded.as_deref(),
        Some("p{Y(M1(X = 1), X = 1) = 1}")
    );
    assert_eq!(imp.full, exp.full);
    assert!(imp.only_r[0].check.syntactic);
}

#[test]
fn non_root_base_variable_is_completed_where_1x_silently_was_not() {
    // spec/reports/path-completion.md, graph `iv_chain`: Z -> X -> M -> Y. causaloptim 1.1.0
    // accepts p{Y(X = 1) = 1} (check_parents finds X -> M -> Y) but builds c0 without any
    // completion (find_all_paths finds no path from the non-root X), so its objective differs
    // from p{Y(M(X = 1)) = 1} in 8 of 64 columns. Rule P gives the explicit nesting.
    let g = |q: &str| {
        model(&format!(
            r#"{{"schema_version": "1.0.0",
            "variables": [{{"name": "Z", "levels": 2}}, {{"name": "X", "levels": 2}}, {{"name": "M", "levels": 2}}, {{"name": "Y", "levels": 2}}],
            "edges": [{{"from": "Z", "to": "X"}}, {{"from": "X", "to": "M"}}, {{"from": "M", "to": "Y"}}],
            "latent_sets": [{{"members": ["X", "M", "Y"]}}],
            "sides": {{"left": ["Z"], "right": ["X", "M", "Y"]}}, "query": "{q}"}}"#
        ))
    };
    let imp = compile(&g("p{Y(X = 1) = 1}"), &CompileOptions::default()).unwrap();
    let exp = compile(&g("p{Y(M(X = 1)) = 1}"), &CompileOptions::default()).unwrap();
    assert_eq!(imp.query_expanded.as_deref(), Some("p{Y(M(X = 1)) = 1}"));
    assert_eq!(imp.full, exp.full);
    assert_eq!(imp.full.n_cols(), 64);
    let ones = imp
        .full
        .objective
        .as_ref()
        .unwrap()
        .alpha
        .iter()
        .filter(|a| a.is_one())
        .count();
    assert_eq!(ones, 32); // 1.x c0 has 36 ones (spec/tools/path_completion_1x.R)
    assert!(imp.only_r[0].check.holds);
}

#[test]
fn ineffective_arguments_warn() {
    let m = iv_model(r#", "query": "p{X(Y = 1, Z = 1) = 1}""#);
    let c = compile(&m, &CompileOptions::default()).unwrap();
    let w: Vec<_> = c.diagnostics.iter().filter(|d| d.code == "W107").collect();
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].nodes, vec!["Y".to_string()]);
    assert_eq!(c.query_expanded.as_deref(), Some("p{X(Z = 1) = 1}"));
}

#[test]
fn structural_zero_rows_are_dropped() {
    let m = iv_model(
        r#", "sides": {"left": ["Z"], "right": ["X", "Y"]},
        "constraints": ["X(Z = 1) == 1"], "query": "ATE(X -> Y)""#,
    );
    let c = compile(&m, &CompileOptions::default()).unwrap();
    assert_eq!(c.full.p.n_rows(), 6);
    let zeros: Vec<&str> = c
        .structural_zeros
        .iter()
        .map(|o| o.symbol.as_str())
        .collect();
    assert_eq!(zeros, vec!["p_X_0_Y_0__Z_1", "p_X_0_Y_1__Z_1"]);
    assert!(c.diagnostics.iter().any(|d| d.code == "L205"));
}

#[test]
fn joint_restrictions_filter_types_and_monotone_edges_prune_functions() {
    // Y(Z = 1) >= Y(Z = 0) completes to Y(X(Z = 1)) >= Y(X(Z = 0)): a joint X–Y restriction
    let m = iv_model(r#", "constraints": ["Y(Z = 1) >= Y(Z = 0)"], "query": "ATE(X -> Y)""#);
    let c = compile(&m, &CompileOptions::default()).unwrap();
    assert_eq!(c.types.n_product, 16);
    // violated iff X is a complier/defier and Y is monotone decreasing in X the "wrong" way:
    // (complier, Y = 1-X) and (defier, Y = X)
    assert_eq!(c.types.n_types, 14);
    let m = iv_model(r#", "monotone_edges": [{"from": "Z", "to": "X"}], "query": "ATE(X -> Y)""#);
    let c = compile(&m, &CompileOptions::default()).unwrap();
    assert_eq!(c.functions[1].codes, vec![0, 2, 3]);
    assert_eq!(c.full.n_cols(), 12);
}

#[test]
fn level_quantifiers_are_paired() {
    let m = model(
        r#"{"schema_version": "1.0.0",
        "variables": [{"name": "X", "levels": 2}, {"name": "M", "levels": 2}, {"name": "Y", "levels": 2}],
        "edges": [{"from": "X", "to": "M"}, {"from": "M", "to": "Y"}, {"from": "X", "to": "Y"}],
        "latent_sets": [{"members": ["X", "M", "Y"]}],
        "constraints": ["Y(X = 1, M = M) >= Y(X = 0, M = M)"],
        "query": "ATE(X -> Y)"}"#,
    );
    let c = compile(&m, &CompileOptions::default()).unwrap();
    // Y's functions non-decreasing in X for each M: 3 choices per value of M -> 9 of 16
    assert_eq!(c.functions[2].len(), 9);
}

#[test]
fn prob_constraints_give_b_and_d() {
    let m = iv_model(
        r#", "sides": {"left": ["Z"], "right": ["X", "Y"]},
        "parameters": [{"name": "delta", "lower": "0", "upper": "1/2"}],
        "constraints": ["p{X(Z = 1) = 0; X(Z = 0) = 1} <= delta", "p{Y(X = 1) = 1} >= 1/4"],
        "query": "ATE(X -> Y)""#,
    );
    let c = compile(&m, &CompileOptions::default()).unwrap();
    let rows = &c.full.constraint_rows;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].rel, RowRel::Le);
    assert_eq!(rows[0].d.constant, Rational::zero());
    assert_eq!(
        rows[0].d.parameters,
        vec![("delta".to_string(), Rational::one())]
    );
    // the defier indicator: X function code 1, any Y function
    let ones: Vec<usize> = (0..c.full.n_cols())
        .filter(|&j| rows[0].b[j].is_one())
        .collect();
    assert_eq!(ones.len(), 4);
    assert!(ones.iter().all(|&j| c.types.get(j)[0] == 1));
    // >= is negated: -p{...} <= -1/4
    assert_eq!(rows[1].rel, RowRel::Le);
    assert_eq!(rows[1].d.constant, Rational::new(-1, 4));
    assert!(rows[1]
        .b
        .iter()
        .all(|b| b.is_zero() || *b == Rational::from_int(-1)));
    // B takes part in column merging
    let merged = c.merged.as_ref().unwrap();
    assert_eq!(merged.constraint_rows.len(), 2);
}

#[test]
fn column_merging_preserves_p_alpha_and_b() {
    let m = model(
        r#"{"schema_version": "1.0.0",
        "variables": [{"name": "X", "levels": 2}, {"name": "M", "levels": 2}, {"name": "Y", "levels": 2}],
        "edges": [{"from": "X", "to": "M"}, {"from": "M", "to": "Y"}, {"from": "X", "to": "Y"}],
        "latent_sets": [{"members": ["M", "Y"]}],
        "sides": {"left": ["X"], "right": ["M", "Y"]},
        "query": "p{Y(M(X = 0), X = 1) = 1} - p{Y(M(X = 0), X = 0) = 1}"}"#,
    );
    let c = compile(&m, &CompileOptions::default()).unwrap();
    let merge = c.merge.as_ref().unwrap();
    let mp = c.merged.as_ref().unwrap();
    assert_eq!(mp.n_cols(), merge.groups.len());
    assert!(mp.n_cols() < c.full.n_cols());
    // a q over the full columns, aggregated over the groups, gives the same P q and α q
    let n = c.full.n_cols();
    let qfull: Vec<Rational> = (0..n).map(|j| Rational::new(j as i64 + 1, 1)).collect();
    let qm: Vec<Rational> = merge
        .groups
        .iter()
        .map(|g| g.iter().fold(Rational::zero(), |a, &j| &a + &qfull[j]))
        .collect();
    let pq = |p: &PMatrix, q: &[Rational]| -> Vec<Rational> {
        (0..p.n_rows())
            .map(|i| {
                (0..p.n_cols())
                    .filter(|&j| p.get(i, j) == 1)
                    .fold(Rational::zero(), |a, j| &a + &q[j])
            })
            .collect()
    };
    assert_eq!(pq(&c.full.p, &qfull), pq(&mp.p, &qm));
    let dot = |a: &[Rational], q: &[Rational]| {
        a.iter()
            .zip(q)
            .fold(Rational::zero(), |s, (x, y)| &s + &(x * y))
    };
    assert_eq!(
        dot(&c.full.objective.as_ref().unwrap().alpha, &qfull),
        dot(&mp.objective.as_ref().unwrap().alpha, &qm)
    );
    assert_eq!(c.model_used.n_response_types, Some(mp.n_cols() as u64));
    for (j, &g) in merge.column_of.iter().enumerate() {
        assert!(merge.groups[g].contains(&j));
    }
}

#[test]
fn only_r_reduction_to_consulted_variables_matches_full_enumeration() {
    // the ETT numerator under the IV partition: decided by consulting only Z
    let d = dag(IV);
    let funcs = all_funcs(&d);
    let is_right = [false, true, true];
    let types = RightTypes::enumerate(&funcs, vec![1, 2], &[], 1 << 20).unwrap();
    for (text, want) in [
        ("p{Y(X = 1) = 1; X = 1}", false),
        ("p{Y(X = 1) = 1}", true),
        ("p{Y(Z = 1) = 1}", true),
        ("p{Y = 1}", false),
        ("p{X(Z = 0) = 1; X(Z = 1) = 0}", true),
    ] {
        let pp = ProbProgram::compile(&d, &prob(&d, text));
        let c = onlyr::check_only_r(&pp, &d, &funcs, &types, &is_right, 1 << 30);
        assert_eq!(c.holds, want, "{text}");
    }
}
