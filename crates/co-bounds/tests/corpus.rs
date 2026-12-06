//! Corpus harness (card E5 acceptance), against the golden corpus extracted from causaloptim
//! 1.1.0 (`corpus/cases/*.expected.json`, card F3). Per case:
//!
//! * **ok cases** (with a `.cobound`): the lower and upper term sets equal the 1.x terms after
//!   canonical normalization (both sides reduced modulo the identities of the observable
//!   domain, `co_bounds::Domain`); the bounds equal the stored exact lower/upper values at
//!   the 20 sample points and at the named extra points, and the active terms agree; the
//!   observable constraints agree (every facet of the observable polytope, the affine hull,
//!   and the rows 1.x lists);
//! * the two **path-completion** cases (`iv_med_implicit`, `med_xleft_implicit`) succeed and
//!   equal their explicitly nested equivalents (the explicit case's 1.x data, and the
//!   explicit case solved by co-bounds);
//! * `interventional_direct`, which 1.1.0 accepts but completes wrongly (deviation D4,
//!   `spec/query-language.md` §5.7), is compared in the same way with its explicit nesting
//!   (1.x data in `tests/data/interventional_direct_explicit.expected.json`, written by
//!   `corpus/tools/extract_fixtures.R`); against the corpus data of the implicit query only
//!   the lower bound (terms and 20 points) must agree, since the 1.x upper bound is invalid;
//! * the other **expected errors** still fail, with a structured diagnostic;
//! * cases without a `.cobound` (not expressible in `.cobound` v1) are reported, not run.
//!
//! `CO_BOUNDS_UPDATE_REPORT=1 cargo test -p co-bounds --release --test corpus` rewrites
//! `spec/reports/co-bounds-corpus.md` (parity and an informational end-to-end timing table
//! against `bench/baseline-1.1.0.json`; median of 5 solves per case).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use co_bounds::num::{self, Q};
use co_bounds::observable::{
    canonical_facet, modulo, observable_constraints_from_dual, standard_identities,
};
use co_bounds::{solve, Bound, CddBackend, Domain, SolveOptions, Solved};
use co_model::Model;
use serde_json::Value;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

struct Case {
    id: String,
    status: String,
    expected: Value,
    model: Option<Model>,
    /// The observation regime of the model (`joint` by default).
    regime: String,
    /// True if the model comes from `crates/co-bounds/tests/data`: the corpus has no
    /// `.cobound` because the 1.x model has latent non-`U` variables, which the fixture declares
    /// and leaves out of the observed tables (`marginal` regime, card X1).
    fixture: bool,
}

/// The observation regime of a model for the report: the regime name, plus ` + arms` when it
/// has experimental arms.
fn regime_label(o: &co_model::Observation) -> String {
    if o.arms.is_empty() {
        o.regime.as_str().to_string()
    } else {
        format!("{} + arms", o.regime.as_str())
    }
}

fn load_cases() -> Vec<Case> {
    let dir = repo_root().join("corpus/cases");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".expected.json"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|p| {
            let expected: Value =
                serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            let id = expected["case"].as_str().unwrap().to_string();
            let status = expected["status"].as_str().unwrap().to_string();
            let mut fixture = false;
            let model = match expected["model"]["cobound"].as_str() {
                Some(f) => {
                    Some(Model::from_path(dir.join(f)).unwrap_or_else(|e| panic!("{id}: {e}")))
                }
                None => {
                    let f = fixtures.join(format!("{id}.cobound"));
                    fixture = f.exists();
                    fixture.then(|| Model::from_path(&f).unwrap_or_else(|e| panic!("{id}: {e}")))
                }
            };
            let regime = model
                .as_ref()
                .map_or("joint".to_string(), |m| regime_label(m.observation()));
            Case {
                id,
                status,
                expected,
                model,
                regime,
                fixture,
            }
        })
        .collect()
}

fn q(v: &Value) -> Q {
    num::parse_canonical(v.as_str().expect("rational string")).expect("canonical rational")
}

/// The nested equivalent of a query that 1.1.0 completes wrongly: the two path-completion cases
/// (1.x rejects them) and `interventional_direct` (1.x accepts it and silently leaves M natural,
/// deviation D4). Returns the reference id and whether it is a fixture-only reference
/// (`tests/data/<id>.{cobound,expected.json}`, written by `corpus/tools/extract_fixtures.R`).
fn explicit_of(id: &str) -> Option<(&'static str, bool)> {
    match id {
        "iv_med_implicit" => Some(("iv_med_explicit", false)),
        "med_xleft_implicit" => Some(("med_xleft_explicit", false)),
        "interventional_direct" => Some(("interventional_direct_explicit", true)),
        _ => None,
    }
}

/// A fixture-only reference case (1.x data and model in `tests/data`).
fn load_fixture_reference(id: &str) -> Case {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let expected: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(format!("{id}.expected.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(expected["case"].as_str(), Some(id));
    let model =
        Model::from_path(dir.join(format!("{id}.cobound"))).unwrap_or_else(|e| panic!("{id}: {e}"));
    let regime = regime_label(model.observation());
    Case {
        id: id.to_string(),
        status: expected["status"].as_str().unwrap().to_string(),
        expected,
        model: Some(model),
        regime,
        fixture: true,
    }
}

/// Exact agreement of one side of our bound with 1.x data at its sample points:
/// (points equal, points).
fn side_points(s: &Solved, exp: &Value, side: &str) -> (usize, usize) {
    let params: Vec<String> = exp["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["symbol"].as_str().unwrap().to_string())
        .collect();
    let b = if side == "lower" {
        &s.result.lower
    } else {
        &s.result.upper
    };
    let pts = exp["sample_points"].as_array().unwrap();
    let ok = pts
        .iter()
        .filter(|pt| {
            let p: BTreeMap<String, Q> = params
                .iter()
                .cloned()
                .zip(pt["p"].as_array().unwrap().iter().map(q))
                .collect();
            b.eval(&|s: &str| p.get(s).cloned())
                .is_ok_and(|v| v.value == q(&pt[side]))
        })
        .count();
    (ok, pts.len())
}

/// Canonical dense terms of 1.x bound terms (`{constant, coefficients}`), sorted.
fn expected_terms(domain: &Domain, terms: &Value) -> Result<Vec<Vec<Q>>, String> {
    let mut out = Vec::new();
    for t in terms.as_array().unwrap() {
        let mut v = vec![num::zero(); domain.symbols().len() + 1];
        v[0] = q(&t["constant"]);
        for (s, c) in t["coefficients"].as_object().unwrap() {
            let i = domain.index_of(s).ok_or_else(|| {
                format!("1.x term uses {s}, which is not an observable of the 2.0 model")
            })?;
            v[i + 1] = &v[i + 1] + q(c);
        }
        domain.reduce(&mut v);
        out.push(v);
    }
    Ok(out)
}

fn ours(domain: &Domain, b: &Bound) -> Vec<Vec<Q>> {
    co_bounds::solve::dense_terms(domain, b).unwrap()
}

fn as_set(v: &[Vec<Q>]) -> BTreeSet<Vec<Q>> {
    v.iter().cloned().collect()
}

#[derive(Default)]
struct Outcome {
    /// Problems found (empty = parity).
    problems: Vec<String>,
    /// Short per-column notes for the report.
    terms: String,
    points: String,
    constraints: String,
}

/// Compare a solve with 1.x reference data `exp` (an ok case).
fn compare(s: &Solved, exp: &Value, out: &mut Outcome) {
    let d = &s.domain;
    let r = &s.result;
    // ---- term sets ----
    let mut term_ok = true;
    let mut exp_terms: BTreeMap<&str, Vec<Vec<Q>>> = BTreeMap::new();
    for (side, b) in [("lower", &r.lower), ("upper", &r.upper)] {
        match expected_terms(d, &exp["bounds"][side]["terms"]) {
            Err(e) => {
                out.problems.push(format!("{side}: {e}"));
                term_ok = false;
            }
            Ok(e) => {
                let mine = ours(d, b);
                if as_set(&mine) != as_set(&e) {
                    term_ok = false;
                    out.problems.push(format!(
                        "{side} term sets differ: {} ours vs {} 1.x ({} only ours, {} only 1.x)",
                        mine.len(),
                        e.len(),
                        as_set(&mine).difference(&as_set(&e)).count(),
                        as_set(&e).difference(&as_set(&mine)).count()
                    ));
                }
                if mine.len() != as_set(&mine).len() {
                    term_ok = false;
                    out.problems
                        .push(format!("{side}: duplicate terms in our bound"));
                }
                exp_terms.insert(side, e);
            }
        }
    }
    out.terms = format!(
        "{} / {} {}",
        r.lower.terms.len(),
        r.upper.terms.len(),
        if term_ok { "equal" } else { "**DIFFER**" }
    );

    // ---- sample points and extra points ----
    let params: Vec<String> = exp["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["symbol"].as_str().unwrap().to_string())
        .collect();
    let mut n_pts = 0;
    let mut n_ok = 0;
    let mut n_active = 0;
    let points = exp["sample_points"].as_array().unwrap().iter().chain(
        exp["extra_points"]
            .as_array()
            .map_or(&[][..], |v| v.as_slice())
            .iter(),
    );
    for (k, pt) in points.enumerate() {
        n_pts += 1;
        let p: BTreeMap<String, Q> = params
            .iter()
            .cloned()
            .zip(pt["p"].as_array().unwrap().iter().map(q))
            .collect();
        let get = |s: &str| p.get(s).cloned();
        let (lo, up) = match (r.lower.eval(&get), r.upper.eval(&get)) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(e), _) | (_, Err(e)) => {
                out.problems.push(format!("point {k}: {e}"));
                continue;
            }
        };
        if lo.value == q(&pt["lower"]) && up.value == q(&pt["upper"]) {
            n_ok += 1;
        } else {
            out.problems.push(format!(
                "point {k}: ours [{}, {}] vs 1.x [{}, {}]",
                num::to_string(&lo.value),
                num::to_string(&up.value),
                pt["lower"],
                pt["upper"]
            ));
        }
        // active terms, compared as canonical terms
        let mut active_ok = true;
        for (side, val) in [("lower", &lo), ("upper", &up)] {
            let Some(e) = exp_terms.get(side) else {
                continue;
            };
            let mine_terms = ours(d, if side == "lower" { &r.lower } else { &r.upper });
            let mine: BTreeSet<Vec<Q>> =
                val.active.iter().map(|&i| mine_terms[i].clone()).collect();
            let theirs: BTreeSet<Vec<Q>> = pt[format!("{side}_active_terms")]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| e[i.as_u64().unwrap() as usize].clone())
                .collect();
            if mine != theirs {
                active_ok = false;
                out.problems
                    .push(format!("point {k}: {side} active terms differ"));
            }
        }
        if active_ok {
            n_active += 1;
        }
        // observable constraints verdict
        if let Some(sat) = pt["satisfies_observable_constraints"].as_bool() {
            let ok = r
                .observable_constraints
                .iter()
                .all(|c| c.holds(&get).unwrap())
                && p.values().all(|x| !num_traits::Signed::is_negative(x));
            if ok != sat {
                out.problems.push(format!(
                    "point {k}: observable constraints say {ok}, 1.x says {sat}"
                ));
            }
        }
    }
    out.points = format!("{n_ok}/{n_pts} exact, {n_active}/{n_pts} active");

    // ---- observable constraints ----
    let Some(oc) = &s.observable else {
        out.problems
            .push("observable constraints not computed".into());
        return;
    };
    let m = d.symbols().len();
    let row_of = |r: &Value| -> Result<(String, Vec<Q>), String> {
        // 1.x: sum a p (le|eq) b  ->  [b, -a] (le: b - a.p >= 0) / [-b, a] (eq)
        let rel = r["relation"].as_str().unwrap().to_string();
        let b = q(&r["bound"]);
        let mut v = vec![num::zero(); m + 1];
        let sign = if rel == "le" {
            -Q::from_integer(1.into())
        } else {
            Q::from_integer(1.into())
        };
        v[0] = -&sign * &b;
        for (sym, c) in r["coefficients"].as_object().unwrap() {
            let i = d
                .index_of(sym)
                .ok_or_else(|| format!("1.x observable constraint uses unknown {sym}"))?;
            v[i + 1] = &sign * q(c);
        }
        Ok((rel, v))
    };
    let mut facets_1x = BTreeSet::new();
    let mut listed_1x = BTreeSet::new();
    let mut dropped_by_1x_rule = BTreeSet::new();
    let mut eq_1x = Vec::new();
    let mut eq_listed_1x = Vec::new();
    let mut oc_ok = true;
    for row in exp["observable_constraints"]["rows"].as_array().unwrap() {
        match row_of(row) {
            Err(e) => {
                out.problems.push(e);
                oc_ok = false;
            }
            Ok((rel, v)) if rel == "le" => {
                let f = canonical_facet(d, &v);
                if f.iter().all(num_traits::Zero::is_zero) {
                    continue;
                }
                if row["listed_1x"].as_bool().unwrap() {
                    listed_1x.insert(f.clone());
                } else {
                    // 1.x drops a row as "non-negativity" when it has exactly one -1 coefficient
                    // and bound 0, without checking that the other coefficients are zero
                    // (create_causalmodel, causal-model.R:240). Record such genuine
                    // inequalities: 2.0 lists them (deviation D-OC1).
                    let coeffs = row["coefficients"].as_object().unwrap();
                    let n_minus = coeffs.values().filter(|c| c.as_str() == Some("-1")).count();
                    if n_minus == 1 && row["bound"].as_str() == Some("0") && coeffs.len() > 1 {
                        dropped_by_1x_rule.insert(f.clone());
                    }
                }
                facets_1x.insert(f);
            }
            Ok((_, v)) => {
                if !d.is_identity(&v) {
                    oc_ok = false;
                    out.problems
                        .push("a 1.x equation is not an identity of our domain".into());
                }
                if row["listed_1x"].as_bool().unwrap() {
                    eq_listed_1x.push(v.clone());
                }
                eq_1x.push(v);
            }
        }
    }
    let facets: BTreeSet<Vec<Q>> = oc.facets.iter().map(|f| f.row.clone()).collect();
    if facets != facets_1x {
        oc_ok = false;
        out.problems.push(format!(
            "facets differ: {} ours vs {} 1.x",
            facets.len(),
            facets_1x.len()
        ));
    }
    if num::rref_last(eq_1x).len() != d.identities().len() {
        oc_ok = false;
        out.problems.push("affine hulls differ".into());
    }
    let listed: BTreeSet<Vec<Q>> = oc
        .facets
        .iter()
        .filter(|f| !f.standard)
        .map(|f| f.row.clone())
        .collect();
    let extra: BTreeSet<Vec<Q>> = listed.difference(&listed_1x).cloned().collect();
    let listed_ok = listed_1x.is_subset(&listed) && extra.is_subset(&dropped_by_1x_rule);
    if !listed_ok {
        oc_ok = false;
        if std::env::var("CO_BOUNDS_DEBUG").is_ok() {
            let show = |v: &Vec<Q>| {
                let (c, k) = d.sparse(v);
                format!(
                    "{} + {:?} >= 0",
                    num::to_string(&c),
                    k.iter()
                        .map(|(s, x)| format!("{x}*{s}"))
                        .collect::<Vec<_>>()
                )
            };
            for f in &listed {
                eprintln!(
                    "ours: {}{}",
                    show(f),
                    if listed_1x.contains(f) {
                        ""
                    } else {
                        "  [only ours]"
                    }
                );
            }
            for f in &listed_1x {
                eprintln!(
                    "1.x:  {}{}",
                    show(f),
                    if listed.contains(f) {
                        ""
                    } else {
                        "  [only 1.x]"
                    }
                );
            }
        }
        out.problems.push(format!(
            "listed inequalities differ: {} ours vs {} 1.x",
            listed.len(),
            listed_1x.len()
        ));
    }
    let givens: Vec<_> = s
        .compiled
        .problem()
        .p
        .rows
        .iter()
        .map(|o| o.stratum_key())
        .collect();
    let std = standard_identities(d, &givens);
    let eq_ours: Vec<Vec<Q>> = oc.equations.iter().map(|e| e.row.clone()).collect();
    if modulo(&std, &eq_listed_1x) != eq_ours {
        oc_ok = false;
        out.problems.push("listed equations differ".into());
    }
    // Cross-check of the constraint-row path (Farkas: images of the dual's extreme rays and
    // lines, redundancy removed) against V→H of the columns of P.
    let (farkas, fd) = observable_constraints_from_dual(
        d,
        &givens,
        &s.lower.problem,
        &s.lower.generators,
        &CddBackend,
    )
    .expect("observable constraints from the dual rays");
    if farkas.facets != oc.facets
        || farkas.equations != oc.equations
        || fd.identities() != d.identities()
    {
        oc_ok = false;
        out.problems
            .push("observable constraints from the dual rays differ from V→H".into());
    }
    out.constraints = format!(
        "{} facets, {} listed + {} eq {}{}",
        facets.len(),
        listed.len(),
        eq_ours.len(),
        if oc_ok { "equal" } else { "**DIFFER**" },
        if extra.is_empty() {
            String::new()
        } else {
            format!(" (+{} that 1.x hides, D-OC1)", extra.len())
        }
    );
}

fn baseline() -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("bench/baseline-1.1.0.json")).unwrap(),
    )
    .unwrap()
}

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

#[test]
fn corpus_parity() {
    let update = std::env::var("CO_BOUNDS_UPDATE_REPORT").is_ok_and(|v| v == "1");
    let reps = if update { 5 } else { 1 };
    let cases = load_cases();
    assert_eq!(cases.len(), 42, "corpus case count");
    let by_id: BTreeMap<&str, &Case> = cases.iter().map(|c| (c.id.as_str(), c)).collect();
    let base = baseline();
    let default_opts = SolveOptions::default();

    let mut rows = String::new();
    let mut failures: Vec<String> = Vec::new();
    let (mut n_applicable, mut n_parity) = (0usize, 0usize);
    let mut worst_ratio = 0.0f64;
    for c in &cases {
        let b = &base["cases"][&c.id];
        let base_ms = b["total_s"].as_f64().map(|x| x * 1000.0);
        let Some(model) = &c.model else {
            failures.push(format!(
                "{}: no model (no corpus .cobound and no fixture)",
                c.id
            ));
            continue;
        };
        n_applicable += 1;
        let opts = SolveOptions::default();
        let mut times = Vec::new();
        let mut res = None;
        for _ in 0..reps {
            let t = Instant::now();
            let r = solve(model, &opts, &CddBackend);
            times.push(t.elapsed());
            res = Some(r);
        }
        let res = res.unwrap();
        let t = median(times);
        let ratio = base_ms.map(|b| ms(t) / b);
        let mut out = Outcome::default();
        let kind;
        match (c.status.as_str(), explicit_of(&c.id)) {
            ("ok", Some((ex, true))) => {
                // 1.1.0 accepts the implicit query but completes it wrongly (D4): compare with 1.x
                // on the explicit nesting, and with the explicit nesting solved by co-bounds. The
                // corpus data of the implicit query are kept: the lower bound must still equal
                // them exactly (1.x's wrong objective gives the right lower bound here); the
                // upper bound is reported, not compared (the 1.x upper bound is invalid).
                kind =
                    "ok in 1.x but silently mis-completed (D4): compared with the explicit nesting";
                match &res {
                    Ok(s) => {
                        let exc = load_fixture_reference(ex);
                        compare(s, &exc.expected, &mut out);
                        let se =
                            solve(exc.model.as_ref().unwrap(), &default_opts, &CddBackend).unwrap();
                        if !s.result.same_bounds(&se.result) {
                            out.problems
                                .push(format!("bounds differ from {ex} solved by co-bounds"));
                        }
                        if s.result.observable_constraints != se.result.observable_constraints {
                            out.problems
                                .push(format!("observable constraints differ from {ex}"));
                        }
                        let (lo_ok, n) = side_points(s, &c.expected, "lower");
                        let (up_ok, _) = side_points(s, &c.expected, "upper");
                        if lo_ok != n {
                            out.problems.push(format!(
                                "lower bound differs from the 1.x data of the implicit query at {} of {n} points",
                                n - lo_ok
                            ));
                        }
                        match expected_terms(&s.domain, &c.expected["bounds"]["lower"]["terms"]) {
                            Ok(e) if as_set(&e) == as_set(&ours(&s.domain, &s.result.lower)) => {}
                            _ => out.problems.push(
                                "lower terms differ from the 1.x data of the implicit query".into(),
                            ),
                        }
                        out.terms.push_str(&format!(
                            " (= `{ex}`; vs 1.x implicit data: lower terms equal, lower {lo_ok}/{n}, upper {up_ok}/{n} points)"
                        ));
                    }
                    Err(e) => out.problems.push(format!("solve failed: {e}")),
                }
                out.terms.push_str(&format!(" (regime: {})", c.regime));
            }
            ("ok", _) => {
                kind = if c.fixture {
                    "ok; latent variables left out of the observed table (fixture)"
                } else if c.expected["reference"].is_string() {
                    "ok; X1 observation regime (1.x engine on the observation map)"
                } else {
                    "ok"
                };
                match &res {
                    Ok(s) => compare(s, &c.expected, &mut out),
                    Err(e) => out.problems.push(format!("solve failed: {e}")),
                }
                if c.regime != "joint" {
                    out.terms.push_str(&format!(" (regime: {})", c.regime));
                }
            }
            ("expected_error", Some((ex, _))) => {
                kind = "path completion: must succeed";
                match &res {
                    Ok(s) => {
                        let exc = by_id[ex];
                        compare(s, &exc.expected, &mut out);
                        let se =
                            solve(exc.model.as_ref().unwrap(), &default_opts, &CddBackend).unwrap();
                        if !s.result.same_bounds(&se.result) {
                            out.problems
                                .push(format!("bounds differ from {ex} solved by co-bounds"));
                        }
                        if s.result.observable_constraints != se.result.observable_constraints {
                            out.problems
                                .push(format!("observable constraints differ from {ex}"));
                        }
                        out.terms.push_str(&format!(" (= `{ex}`)"));
                    }
                    Err(e) => out.problems.push(format!("solve failed: {e}")),
                }
            }
            ("expected_error", None) => {
                kind = "expected error: must fail";
                match &res {
                    Ok(_) => out
                        .problems
                        .push("solved, but 1.x rejects this case for a reason".into()),
                    Err(e) => {
                        let d = &e.diagnostics[0];
                        if d.code.is_empty() || d.message.is_empty() || !d.is_error() {
                            out.problems.push("unstructured diagnostic".into());
                        }
                        out.terms =
                            format!("fails: {} at {}", d.code, d.path.as_deref().unwrap_or("-"));
                        if d.code != "Q120" {
                            out.problems.push(format!("expected Q120, got {}", d.code));
                        }
                    }
                }
            }
            (other, _) => panic!("{}: unknown status {other}", c.id),
        }
        let ok = out.problems.is_empty();
        if ok {
            n_parity += 1;
        } else {
            failures.push(format!("{}: {}", c.id, out.problems.join("; ")));
        }
        if let Some(rt) = ratio {
            if res.is_ok() {
                worst_ratio = worst_ratio.max(rt);
            }
        }
        let _ = writeln!(
            rows,
            "| `{}` | {} | {} | {} | {} | {} | {} | {:.2} | {} |",
            c.id,
            kind,
            if ok { "**parity**" } else { "**FAIL**" },
            out.terms,
            out.points,
            out.constraints,
            base_ms.map_or("—".into(), |b| format!("{b:.0}")),
            ms(t),
            ratio.map_or("—".into(), |r| format!("{r:.4}")),
        );
    }
    eprintln!(
        "corpus parity: {n_parity}/{n_applicable} runnable cases of {}",
        cases.len()
    );
    let n_fixture = cases.iter().filter(|c| c.fixture).count();
    let n_x1 = cases
        .iter()
        .filter(|c| c.expected["reference"].is_string())
        .count();
    if update {
        let report = format!(
            "# co-bounds: corpus parity and end-to-end timing (card E5)\n\n\
Generated by `CO_BOUNDS_UPDATE_REPORT=1 cargo test -p co-bounds --release --test corpus` from the golden corpus\n\
(`corpus/cases`, causaloptim 1.1.0) and the timing baseline `bench/baseline-1.1.0.json`. Do not edit by hand.\n\n\
**Parity: {n_parity}/{n_applicable} cases** (all {} corpus cases). Worst end-to-end ratio (2.0 / 1.1.0, solved cases):\n\
{worst_ratio:.4}.\n\n\
{n_fixture} cases have latent non-`U` variables (a latent outcome measured with error; latent copies of the treatment).\n\
The corpus (extracted from 1.x, which has no observation regimes) has no `.cobound` for them; they run from fixtures in\n\
`crates/co-bounds/tests/data` that declare the variables and observe only the others, with the `marginal` observation\n\
regime of card X1 (a table without the outcome-side variable sums it out of `P`; a conditioning-side variable left out of\n\
the table must be a deterministic function of the other conditioning variables, and the strata where it disagrees are\n\
dropped).\n\n\
{n_x1} cases test the observation regimes of card X1 for which 1.x has no input syntax (marginal tables, experimental arms,\n\
missing cells). Their reference data come from the 1.x engine itself, applied to an observation map built in R\n\
(`corpus/tools/extract_x1.R`: 1.x `create_causalmodel`/`create_linearcausalproblem`, rows of `R` replaced by the observed\n\
cells, then 1.x `optimize_effect_2`; the missing-cell case is a 1.x `p.vals` subset), with exact LP optima (rcdd `lpcdd`)\n\
at the sample points. The two outcome-dependent-sampling cases (`ods_*`, selection regime) are 1.x test-suite models.\n\n\
`interventional_direct` is accepted by 1.1.0 but silently mis-completed (deviation D4, `spec/query-language.md` §5.7,\n\
`spec/reports/path-completion.md` §6; the 1.x upper bound is invalid). Like the two path-completion cases, it is compared\n\
with 1.1.0 on its explicit nesting (`crates/co-bounds/tests/data/interventional_direct_explicit.expected.json`, from\n\
`corpus/tools/extract_fixtures.R`; same model and sample points) and with the explicit nesting solved by co-bounds; against\n\
the corpus data of the implicit query only the lower bound (terms and points) must agree.\n\n\
* **Terms**: lower / upper term counts of co-bounds, and whether the term sets equal the 1.x terms after canonical\n\
  normalization (both reduced modulo the identities of the observable domain; `co_bounds::Domain`). For the two\n\
  path-completion cases and `interventional_direct` the reference is the explicitly nested case (1.x data and the co-bounds solve).\n\
* **Points**: exact equality of the lower and upper bound with the stored rcdd rational values at the 20 sample points\n\
  and the named extra points, and equality of the active term sets (as canonical terms).\n\
* **Observable constraints**: every facet of the observable polytope (canonical, standard ones included) and the affine\n\
  hull agree with `create_causalmodel`, and so do the rows 1.x lists, except that co-bounds also lists the genuine\n\
  inequalities 1.x hides with its non-negativity filter (deviation D-OC1, `crates/co-bounds/README.md`). The same\n\
  facets are also derived from the rays of the lower-bound dual (the path used with constraint rows) and must agree.\n\
* **Time** (informational; the gates belong to card P1): 1.x = `create_causalmodel + create_linearcausalproblem +\n\
  optimize_effect_2` (`total_s`, median of 5, R 4.5.3); 2.0 = one `co_bounds::solve` call from the loaded model\n\
  (construction, both vertex enumerations with cddlib, canonical terms, observable constraints), median of 5,\n\
  release build, same machine.\n\n\
| case | kind | verdict | terms L / U | points | observable constraints | 1.x (ms) | 2.0 (ms) | ratio |\n\
|---|---|---|---|---|---|---:|---:|---:|\n{rows}",
            cases.len()
        );
        std::fs::write(repo_root().join("spec/reports/co-bounds-corpus.md"), report).unwrap();
    }
    assert!(
        failures.is_empty(),
        "corpus parity failures:\n{}",
        failures.join("\n")
    );
    assert_eq!(n_parity, cases.len(), "every corpus case");
}
