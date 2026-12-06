//! Observation regimes (Tier A2, card X1): the E6 validity and tightness properties on random
//! instances of every regime, plus targeted checks.
//!
//! For each regime (`selection`, `marginal`, `missing_cells`, experimental arms) at least 200
//! random instances are generated: a base model (IV with a binary or ternary instrument,
//! confounded X → Y with a selection child S, a mediator model) and a random regime
//! configuration (selection condition; marginal tables, sometimes per stratum or pooling the
//! instrument; missing cell patterns; experimental arms on top of a random observational
//! regime). Each instance is solved, and for random response-type distributions q (a dense
//! and a sparse one):
//!
//! * **validity**: `L(M q) ≤ αᵀq ≤ U(M q)`, exactly, and `M q` satisfies the testable
//!   implications (observable constraints);
//! * **tightness**: the exact LP optima `min/max αᵀq'` over `{q' ∈ Δ : M q' = M q}` equal
//!   `L(M q)` and `U(M q)`.
//!
//! `CO_X1_INSTANCES=<n>` changes the number of instances per regime (default 200).

use std::collections::BTreeMap;

use co_bounds::num::Q;
use co_bounds::{eval, solve, CddBackend, SolveOptions, Solved};
use co_model::Model;
use co_poly::{solve_lp, HRep, Lp, LpStatus, Rational, Sense};
use serde_json::{json, Value};

// ------------------------------------------------------------------ deterministic RNG
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn coin(&mut self, p_percent: u64) -> bool {
        self.below(100) < p_percent
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len() as u64) as usize]
    }
}

// ------------------------------------------------------------------------ base models
struct Base {
    vars: Vec<(&'static str, u32)>,
    edges: Vec<(&'static str, &'static str)>,
    latent: Vec<Vec<&'static str>>,
    query: &'static str,
    /// variables that can be intervened on in an experimental arm
    treat: Vec<&'static str>,
}

fn bases() -> Vec<Base> {
    vec![
        Base {
            vars: vec![("Z", 2), ("X", 2), ("Y", 2)],
            edges: vec![("Z", "X"), ("X", "Y")],
            latent: vec![vec!["X", "Y"]],
            query: "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}",
            treat: vec!["X", "Z"],
        },
        Base {
            vars: vec![("Z", 3), ("X", 2), ("Y", 2)],
            edges: vec![("Z", "X"), ("X", "Y")],
            latent: vec![vec!["X", "Y"]],
            query: "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}",
            treat: vec!["X"],
        },
        Base {
            vars: vec![("X", 2), ("Y", 2), ("S", 2)],
            edges: vec![("X", "Y"), ("Y", "S")],
            latent: vec![vec!["X", "Y", "S"]],
            query: "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}",
            treat: vec!["X"],
        },
        Base {
            vars: vec![("X", 2), ("M", 2), ("Y", 2)],
            edges: vec![("X", "M"), ("M", "Y"), ("X", "Y")],
            latent: vec![vec!["M", "Y"]],
            query: "p{Y(X = 1, M = 0) = 1} - p{Y(X = 0, M = 0) = 1}",
            treat: vec!["X", "M"],
        },
    ]
}

fn levels(b: &Base, v: &str) -> u32 {
    b.vars.iter().find(|(n, _)| *n == v).unwrap().1
}

fn random_cell(rng: &mut Rng, b: &Base, vars: &[&str]) -> Value {
    let mut m = serde_json::Map::new();
    for &v in vars {
        if rng.coin(70) {
            m.insert(v.into(), json!(rng.below(levels(b, v) as u64)));
        }
    }
    if m.is_empty() {
        let v = *rng.pick(vars);
        m.insert(v.into(), json!(rng.below(levels(b, v) as u64)));
    }
    Value::Object(m)
}

fn random_subset<'a>(rng: &mut Rng, vars: &[&'a str]) -> Vec<&'a str> {
    loop {
        let s: Vec<&str> = vars.iter().copied().filter(|_| rng.coin(50)).collect();
        if !s.is_empty() {
            return s;
        }
    }
}

fn random_arms(rng: &mut Rng, b: &Base) -> Value {
    let all: Vec<&str> = b.vars.iter().map(|(n, _)| *n).collect();
    let n_arms = 1 + rng.below(2);
    let arms: Vec<Value> = (0..n_arms)
        .map(|_| {
            let t = *rng.pick(&b.treat);
            let others: Vec<&str> = all.iter().copied().filter(|&v| v != t).collect();
            let observe = random_subset(rng, &others);
            json!({"do": {t: rng.below(levels(b, t) as u64)}, "observe": observe})
        })
        .collect();
    Value::Array(arms)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Selection,
    Marginal,
    Missing,
    Experimental,
}

fn random_observation(rng: &mut Rng, b: &Base, kind: Kind) -> Value {
    let all: Vec<&str> = b.vars.iter().map(|(n, _)| *n).collect();
    match kind {
        Kind::Selection => {
            let mut cond = serde_json::Map::new();
            let k = if rng.coin(20) { 2 } else { 1 };
            while cond.len() < k {
                let v = *rng.pick(&all);
                cond.insert(v.into(), json!(rng.below(levels(b, v) as u64)));
            }
            json!({"regime": "selection", "condition": cond})
        }
        Kind::Marginal => {
            let n = 1 + rng.below(3);
            let tables: Vec<Value> = (0..n)
                .map(|_| {
                    let vars = random_subset(rng, &all);
                    let mut t = json!({"variables": vars});
                    if rng.coin(20) {
                        let v = *rng.pick(&vars);
                        t["condition"] = json!({v: rng.below(levels(b, v) as u64)});
                    } else if rng.coin(15) && vars.len() > 1 {
                        t["missing_cells"] = json!([random_cell(rng, b, &vars)]);
                    }
                    t
                })
                .collect();
            json!({"regime": "marginal", "tables": tables})
        }
        Kind::Missing => {
            let n = 1 + rng.below(3);
            let cells: Vec<Value> = (0..n).map(|_| random_cell(rng, b, &all)).collect();
            json!({"regime": "missing_cells", "cells": cells})
        }
        Kind::Experimental => {
            let arms = random_arms(rng, b);
            match rng.below(4) {
                0 => json!({"regime": "experimental", "arms": arms}),
                1 => {
                    let mut o = random_observation(rng, b, Kind::Marginal);
                    o["arms"] = arms;
                    o
                }
                _ => json!({"regime": "joint", "arms": arms}),
            }
        }
    }
}

fn model_json(b: &Base, observation: &Value) -> Value {
    json!({
        "schema_version": "1.1.0",
        "variables": b.vars.iter().map(|(n, l)| json!({"name": n, "levels": l})).collect::<Vec<_>>(),
        "edges": b.edges.iter().map(|(f, t)| json!({"from": f, "to": t})).collect::<Vec<_>>(),
        "latent_sets": b.latent.iter().map(|m| json!({"members": m})).collect::<Vec<_>>(),
        "observation": observation,
        "query": b.query,
    })
}

// --------------------------------------------------------------------- the properties
fn pr(q: &Q) -> Rational {
    Rational::from(q.clone())
}

/// `{q ≥ 0, 1ᵀq = 1, M q = m}` over the solved problem's columns.
fn region(s: &Solved, m: &[Q]) -> HRep {
    let lp = s.compiled.problem();
    let n = lp.n_cols();
    let mut rows: Vec<Vec<Rational>> = Vec::new();
    let mut lin = Vec::new();
    for j in 0..n {
        let mut r = vec![Rational::zero(); n + 1];
        r[j + 1] = Rational::one();
        rows.push(r);
    }
    let mut r = vec![Rational::one(); n + 1];
    r[0] = Rational::from(-1i64);
    lin.push(rows.len());
    rows.push(r);
    for (i, mi) in m.iter().enumerate() {
        let mut r = vec![Rational::zero(); n + 1];
        r[0] = -pr(mi);
        for (j, col) in lp.p.columns.iter().enumerate() {
            if col.binary_search(&(i as u32)).is_ok() {
                r[j + 1] = Rational::one();
            }
        }
        lin.push(rows.len());
        rows.push(r);
    }
    HRep::new(n, rows, lin).unwrap()
}

fn random_q(rng: &mut Rng, n: usize, sparse: bool) -> Vec<Q> {
    loop {
        let w: Vec<u64> = (0..n)
            .map(|_| {
                if sparse && rng.coin(70) {
                    0
                } else {
                    1 + rng.below(50)
                }
            })
            .collect();
        let tot: u64 = w.iter().sum();
        if tot > 0 {
            return w
                .into_iter()
                .map(|x| Q::new((x as i64).into(), (tot as i64).into()))
                .collect();
        }
    }
}

/// Validity and tightness at `m = M q` for one q. Returns an error message on failure.
fn check_instance(s: &Solved, q: &[Q]) -> Result<(), String> {
    let lp = s.compiled.problem();
    let mut m = vec![Q::from_integer(0.into()); lp.p.n_rows()];
    for (j, col) in lp.p.columns.iter().enumerate() {
        for &i in col {
            m[i as usize] += &q[j];
        }
    }
    let alpha = &lp.objective.as_ref().unwrap().alpha;
    let aq: Q = alpha.iter().zip(q).map(|(a, x)| &a.0 * x).sum();
    let map: BTreeMap<String, Q> =
        lp.p.rows
            .iter()
            .map(|o| o.symbol.clone())
            .zip(m.iter().cloned())
            .collect();
    let row = eval::evaluate(&s.result, &map)?;
    if !(row.lower <= aq && aq <= row.upper) {
        return Err(format!(
            "validity: L = {} , alpha.q = {}, U = {}",
            row.lower, aq, row.upper
        ));
    }
    if !row.valid {
        return Err(format!(
            "a compatible m violates observable constraints {:?}",
            row.violations
        ));
    }
    let obj: Vec<Rational> = std::iter::once(Rational::zero())
        .chain(alpha.iter().map(|a| pr(&a.0)))
        .collect();
    let h = region(s, &m);
    for (sense, bound) in [(Sense::Minimize, &row.lower), (Sense::Maximize, &row.upper)] {
        let sol = solve_lp(&Lp::new(h.clone(), obj.clone(), sense).unwrap()).unwrap();
        if sol.status != LpStatus::Optimal {
            return Err(format!("LP not optimal: {:?}", sol.status));
        }
        if sol.optimum != Some(pr(bound)) {
            return Err(format!(
                "tightness ({sense:?}): LP optimum {:?} vs symbolic {}",
                sol.optimum, bound
            ));
        }
    }
    Ok(())
}

/// Semantics of the observation map, independently of the table construction: every row of
/// the regime's `P` must equal, at a random response-type distribution, the sum of the joint
/// cells it pools (or the arm cell), computed from the joint model with the same sides (the
/// joint `P` is the one checked against causaloptim 1.x by the corpus harness).
fn check_semantics(model: &Model, doc: &Value, rng: &mut Rng) -> Result<(), String> {
    let opts = co_lp::CompileOptions {
        merge_columns: false,
        ..co_lp::CompileOptions::default()
    };
    let reg = co_lp::compile(model, &opts).map_err(|e| format!("{e:?}"))?;
    let names = |set: &co_model::VarSet| -> Vec<String> {
        set.iter().map(|&v| reg.dag.names[v].clone()).collect()
    };
    let mut jdoc = doc.clone();
    let mut jobs = json!({"regime": "joint"});
    if let Some(a) = doc["observation"].get("arms") {
        jobs["arms"] = a.clone();
    }
    jdoc["observation"] = jobs;
    jdoc["sides"] = json!({"left": names(&reg.sides.left), "right": names(&reg.sides.right)});
    let jm = Model::from_json_value(jdoc).map_err(|e| e.to_string())?;
    let joint = co_lp::compile(&jm, &opts).map_err(|e| format!("{e:?}"))?;
    if joint.full.n_cols() != reg.full.n_cols() {
        return Err("joint reference has other response types".into());
    }
    let q = random_q(rng, reg.full.n_cols(), false);
    let image = |p: &co_lp::PMatrix| {
        let mut m = vec![Q::from_integer(0.into()); p.n_rows()];
        for (j, col) in p.columns.iter().enumerate() {
            for &i in col {
                m[i as usize] += &q[j];
            }
        }
        m
    };
    let mj = image(&joint.full.p);
    let mr = image(&reg.full.p);
    for (o, v) in reg.full.p.rows.iter().zip(&mr) {
        let want: Q = joint
            .full
            .p
            .rows
            .iter()
            .zip(&mj)
            .filter(|(c, _)| {
                c.intervention == o.intervention
                    && if o.intervention.is_empty() {
                        o.given.iter().all(|(n, l)| c.given.get(n) == Some(l))
                            && o.event.iter().all(|(n, l)| c.event.get(n) == Some(l))
                    } else {
                        c.event == o.event
                    }
            })
            .map(|(_, x)| x.clone())
            .sum();
        // a pooled cell sums over the strata it pools only through its own given: the joint
        // cells are conditional on every conditioning-side variable, so with the given equal
        // to the full conditioning set the sum is exact
        let full_given = o.given.len() == reg.sides.left.len() || !o.intervention.is_empty();
        if full_given && &want != v {
            return Err(format!("row {} = {v}, joint cells give {want}", o.display));
        }
    }
    Ok(())
}

fn instances() -> usize {
    std::env::var("CO_X1_INSTANCES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(200)
}

fn run_regime(kind: Kind, seed: u64) {
    let bases = bases();
    let mut rng = Rng(seed);
    let want = instances();
    let (mut ok, mut tried, mut rejected) = (0usize, 0usize, BTreeMap::<String, usize>::new());
    let mut n_terms = 0usize;
    while ok < want {
        tried += 1;
        assert!(
            tried < 20 * want,
            "{kind:?}: too many rejected instances: {rejected:?}"
        );
        let b = rng.pick(&bases);
        let obs = random_observation(&mut rng, b, kind);
        let doc = model_json(b, &obs);
        let model = match Model::from_json_value(doc.clone()) {
            Ok(m) => m,
            Err(e) => panic!("{kind:?}: generated an invalid model {doc}: {e}"),
        };
        let s = match solve(&model, &SolveOptions::default(), &CddBackend) {
            Ok(s) => s,
            Err(e) => {
                // the only legitimate refusal: an experimental cell that is not OnlyR for any
                // admissible partition never happens here; record anything else and fail
                *rejected.entry(e.codes().join(",")).or_default() += 1;
                panic!("{kind:?}: solve failed on {doc}: {e}");
            }
        };
        n_terms += s.result.lower.terms.len() + s.result.upper.terms.len();
        if let Err(e) = check_semantics(&model, &doc, &mut rng) {
            panic!("{kind:?}: observation map of {doc} is wrong: {e}");
        }
        let n = s.compiled.problem().n_cols();
        for sparse in [false, true] {
            let q = random_q(&mut rng, n, sparse);
            if let Err(e) = check_instance(&s, &q) {
                panic!("{kind:?}: instance {ok} ({doc}) fails: {e}");
            }
        }
        ok += 1;
    }
    eprintln!(
        "{kind:?}: {ok} random instances (2 distributions each) valid and tight, observation map equal to sums of joint cells; {n_terms} terms in total"
    );
}

#[test]
fn selection_regime_is_valid_and_tight_on_random_instances() {
    run_regime(Kind::Selection, 0x5e1e_c710);
}

#[test]
fn marginal_regime_is_valid_and_tight_on_random_instances() {
    run_regime(Kind::Marginal, 0x3a26_14a1);
}

#[test]
fn missing_cells_regime_is_valid_and_tight_on_random_instances() {
    run_regime(Kind::Missing, 0x0d15_51e9);
}

#[test]
fn experimental_arms_are_valid_and_tight_on_random_instances() {
    run_regime(Kind::Experimental, 0xe4be_7a11);
}

// --------------------------------------------------------------------- targeted checks
fn iv(observation: Value) -> Model {
    let b = &bases()[0];
    Model::from_json_value(model_json(b, &observation)).unwrap()
}

fn solved(m: &Model) -> Solved {
    solve(m, &SolveOptions::default(), &CddBackend).unwrap()
}

/// A compatible IV data point: the cells p[X,Y|Z] and the arms P(Y(x) = y) of one random
/// response-type distribution, with their structured observables.
fn iv_point(rng: &mut Rng) -> Vec<(co_bounds::Observable, Q)> {
    let joint = solved(&iv(json!({"regime": "joint", "arms": [
        {"do": {"X": 0}, "observe": ["Y"]}, {"do": {"X": 1}, "observe": ["Y"]}
    ]})));
    let lp = joint.compiled.problem();
    let q = random_q(rng, lp.n_cols(), false);
    let mut m = vec![Q::from_integer(0.into()); lp.p.n_rows()];
    for (j, col) in lp.p.columns.iter().enumerate() {
        for &i in col {
            m[i as usize] += &q[j];
        }
    }
    joint
        .result
        .observables
        .0
        .iter()
        .map(|(_, o)| o.clone())
        .zip(m)
        .collect()
}

/// The value of an observable of another regime from the joint point: a sum of joint cells
/// within its stratum (or the arm cell itself).
fn value_of(o: &co_bounds::Observable, point: &[(co_bounds::Observable, Q)]) -> Q {
    point
        .iter()
        .filter(|(c, _)| {
            c.intervention == o.intervention
                && c.given == o.given
                && o.event.iter().all(|(v, l)| c.event.get(v) == Some(l))
                && (o.intervention.is_empty() || c.event == o.event)
        })
        .map(|(_, x)| x.clone())
        .sum()
}

fn eval_at(s: &Solved, point: &[(co_bounds::Observable, Q)]) -> (Q, Q) {
    let mine: BTreeMap<String, Q> = s
        .result
        .observables
        .0
        .iter()
        .map(|(k, o)| (k.clone(), value_of(o, point)))
        .collect();
    let r = eval::evaluate(&s.result, &mine).unwrap();
    assert!(
        r.valid,
        "a compatible point violates the observable constraints"
    );
    (r.lower, r.upper)
}

#[test]
fn both_arms_identify_the_ate_and_one_missing_cell_loses_nothing() {
    let both = solved(&iv(json!({"regime": "joint", "arms": [
        {"do": {"X": 0}, "observe": ["Y"]}, {"do": {"X": 1}, "observe": ["Y"]}
    ]})));
    assert_eq!(both.result.schema_version, "1.1.0");
    assert!(both.result.observables.get("p_Y_1__do_X_1").is_some());
    let bp = solved(&iv(json!({"regime": "joint"})));
    assert_eq!(bp.result.schema_version, "1.0.0");
    let missing = solved(&iv(
        json!({"regime": "missing_cells", "cells": [{"X": 1, "Y": 0, "Z": 1}]}),
    ));
    let bivariate = solved(&iv(
        json!({"regime": "marginal", "tables": [{"variables": ["X", "Z"]}, {"variables": ["Y", "Z"]}]}),
    ));
    let mut rng = Rng(7);
    for _ in 0..50 {
        let all = iv_point(&mut rng);
        // two arms: the ATE is point identified
        let arm = |x: u32| {
            let o = &both
                .result
                .observables
                .get(&format!("p_Y_1__do_X_{x}"))
                .unwrap()
                .clone();
            value_of(o, &all)
        };
        let ate = arm(1) - arm(0);
        let (lo, up) = eval_at(&both, &all);
        assert_eq!((&lo, &up), (&ate, &ate));
        // one missing cell: the Balke-Pearl bounds
        let (l0, u0) = eval_at(&bp, &all);
        assert_eq!(eval_at(&missing, &all), (l0.clone(), u0.clone()));
        // bivariate tables: a relaxation of the trivariate table
        let (lb, ub) = eval_at(&bivariate, &all);
        assert!(lb <= l0 && u0 <= ub);
    }
    // the regime is reported with the L1 theorem
    let r = &both.result.sharpness.reasons;
    assert!(r.iter().any(|x| x.code == "regime_linear_map"
        && x.theorem.as_deref() == Some("CausalOptim.Bound.proposition4Fused_tight")));
    assert!(bivariate
        .result
        .sharpness
        .reasons
        .iter()
        .any(|x| x.code == "regime_linear_map"
            && x.theorem.as_deref() == Some("CausalOptim.Bound.proposition4Obs_tight")));
    assert!(!bp
        .result
        .sharpness
        .reasons
        .iter()
        .any(|x| x.code == "regime_linear_map"));
    // the bound result validates and round-trips (schema 1.1 observables with `do`)
    let text = both.result.to_json_pretty();
    assert!(text.contains("\"do\": {"));
    let back = co_bounds::BoundResult::from_json_str(&text).unwrap();
    assert!(back.validate().is_empty());
    assert_eq!(
        back.observables.resolve("p[Y=1|do(X=1)]"),
        Some("p_Y_1__do_X_1")
    );
}

#[test]
fn experimental_data_add_testable_implications() {
    let arm = solved(&iv(
        json!({"regime": "joint", "arms": [{"do": {"X": 1}, "observe": ["Y"]}]}),
    ));
    let bp = solved(&iv(json!({"regime": "joint"})));
    // e.g. p[X=1,Y=1|Z=z] <= P(Y(X=1) = 1)
    assert!(arm.result.observable_constraints.len() > bp.result.observable_constraints.len());
    assert!(arm
        .result
        .observable_constraints
        .iter()
        .any(|c| c.coefficients.keys().any(|k| k.contains("__do_X_1"))));
    // data that contradict the arm are flagged
    let mut rng = Rng(11);
    let all = iv_point(&mut rng);
    let mut mine: BTreeMap<String, Q> = arm
        .result
        .observables
        .0
        .iter()
        .map(|(k, o)| (k.clone(), value_of(o, &all)))
        .collect();
    assert!(eval::evaluate(&arm.result, &mine).unwrap().valid);
    mine.insert("p_Y_1__do_X_1".into(), Q::from_integer(0.into()));
    mine.insert("p_Y_0__do_X_1".into(), Q::from_integer(1.into()));
    assert!(!eval::evaluate(&arm.result, &mine).unwrap().valid);
}

#[test]
fn pooled_tables_relax_or_fail_and_regimes_reach_every_subcommand_input() {
    // P(X, Y) without Z: Z is pooled; automatic sides move Z to the outcome side
    let m = iv(json!({"regime": "marginal", "tables": [{"variables": ["X", "Y"]}]}));
    let s = solved(&m);
    assert!(s.compiled.sides.right.contains(&0));
    assert!(s.diagnostics.iter().any(|d| d.code == "L207"));
    // the enlarged sides add right-side confounding: valid, not guaranteed sharp, and the
    // regime reason says that attainment is for the relaxed model only
    assert_eq!(
        s.result.sharpness.label,
        co_bounds::SharpnessLabel::ValidNotGuaranteedSharp
    );
    let reason = s
        .result
        .sharpness
        .reasons
        .iter()
        .find(|x| x.code == "regime_linear_map")
        .unwrap();
    assert!(
        reason
            .message
            .contains("not necessarily by the drawn model"),
        "{}",
        reason.message
    );
    // without the relaxation the regime reason claims attainment
    let bivariate = solved(&iv(
        json!({"regime": "marginal", "tables": [{"variables": ["X", "Z"]}, {"variables": ["Y", "Z"]}]}),
    ));
    let reason = bivariate
        .result
        .sharpness
        .reasons
        .iter()
        .find(|x| x.code == "regime_linear_map")
        .unwrap();
    assert!(reason
        .message
        .contains("valid and attained for every compatible m"));
    // with fixed sides, an arm that observes a conditioning-side variable is an M103 that
    // names the arm
    let mut doc = model_json(
        &bases()[0],
        &json!({"regime": "joint", "arms": [{"do": {"X": 1}, "observe": ["Z"]}]}),
    );
    doc["sides"] = json!({"left": ["Z"], "right": ["X", "Y"]});
    let e = solve(
        &Model::from_json_value(doc).unwrap(),
        &SolveOptions::default(),
        &CddBackend,
    )
    .unwrap_err();
    let d = e.diagnostics.iter().find(|d| d.code == "M103").unwrap();
    assert!(
        d.message
            .starts_with("Outcome Z is on the conditioning side")
            && d.message.contains("/observation/arms/0 observes Z"),
        "{}",
        d.message
    );
    // with the sides fixed it is an error (L209)
    let mut doc = model_json(
        &bases()[0],
        &json!({"regime": "marginal", "tables": [{"variables": ["X", "Y"]}]}),
    );
    doc["sides"] = json!({"left": ["Z"], "right": ["X", "Y"]});
    let fixed = Model::from_json_value(doc).unwrap();
    let e = solve(&fixed, &SolveOptions::default(), &CddBackend).unwrap_err();
    assert_eq!(e.codes()[0], "L209");
    // a table with only conditioning-side variables is ignored (L210)
    let s = solved(&iv(
        json!({"regime": "marginal", "tables": [{"variables": ["Z"]}, {"variables": ["X", "Y", "Z"]}]}),
    ));
    assert!(s.diagnostics.iter().any(|d| d.code == "L210"));
    assert_eq!(s.compiled.problem().p.n_rows(), 8);
    // the regime is applied in compile (used by solve, check and matrices alike)
    let c = co_lp::compile(
        &iv(json!({"regime": "selection", "condition": {"Y": 1}})),
        &co_lp::CompileOptions::default(),
    )
    .unwrap();
    assert_eq!(c.full.p.n_rows(), 4);
    assert!(c.full.p.rows.iter().all(|o| o.event["Y"] == 1));
}
