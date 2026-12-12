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

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use co_bounds::{solve, CddBackend, SolveOptions};
use co_model::Model;
use common::{as_set, compare, expected_terms, ours, point_map, side_points, Outcome};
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

/// (sample points, points where both bounds evaluate to exactly 0).
fn zero_points(s: &co_bounds::Solved, exp: &Value) -> (usize, usize) {
    let pts = exp["sample_points"].as_array().cloned().unwrap_or_default();
    let zero = co_bounds::num::zero();
    let zeros = pts
        .iter()
        .filter(|pt| {
            let m = point_map(exp, pt);
            let get = |x: &str| m.get(x).cloned();
            s.result.lower.eval(&get).is_ok_and(|v| v.value == zero)
                && s.result.upper.eval(&get).is_ok_and(|v| v.value == zero)
        })
        .count();
    (pts.len(), zeros)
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

/// The slow differential cases: stock 1.x errors, checked against exact primal LPs only.
fn is_slow(c: &Case) -> bool {
    c.expected["differential"]["reference"].as_str() == Some("stock_error_primal")
}

#[test]
fn corpus_parity() {
    let update = std::env::var("CO_BOUNDS_UPDATE_REPORT").is_ok_and(|v| v == "1");
    // Shards are independent processes (cddlib has global state). This keeps the full
    // E5 assertions while permitting the expanded differential corpus to run in parallel.
    let shards = std::env::var("CO_CORPUS_SHARDS")
        .map(|s| {
            s.parse::<usize>()
                .expect("CO_CORPUS_SHARDS must be an integer")
        })
        .unwrap_or(1);
    let shard = std::env::var("CO_CORPUS_SHARD")
        .map(|s| {
            s.parse::<usize>()
                .expect("CO_CORPUS_SHARD must be an integer")
        })
        .unwrap_or(0);
    assert!(shards > 0 && shard < shards, "invalid corpus shard");
    assert!(
        !update || shards == 1,
        "cannot update the report from a shard"
    );
    // CO_SLOW_CORPUS selects which part of the corpus runs: unset (or 0) = the default
    // suite (every case except the slow ones), `1` = only the slow suite, `all` = both.
    // The slow cases are the two `stock_error_primal` differential cases (diff-253/254,
    // ~46k-term bounds; about 7-10 minutes each in a release build).
    let slow_mode = std::env::var("CO_SLOW_CORPUS").unwrap_or_default();
    assert!(
        matches!(slow_mode.as_str(), "" | "0" | "1" | "all"),
        "CO_SLOW_CORPUS must be unset, 0, 1 or all"
    );
    assert!(
        !update || slow_mode == "all",
        "updating the report needs the whole corpus: set CO_SLOW_CORPUS=all"
    );
    let reps = if update { 5 } else { 1 };
    let all_cases = load_cases();
    assert_eq!(all_cases.len(), 296, "corpus case count");
    assert_eq!(
        all_cases.iter().filter(|c| is_slow(c)).count(),
        2,
        "slow corpus case count"
    );
    let cases: Vec<Case> = all_cases
        .into_iter()
        .filter(|c| match slow_mode.as_str() {
            "1" => is_slow(c),
            "all" => true,
            _ => !is_slow(c),
        })
        .collect();
    let expected_len = match slow_mode.as_str() {
        "1" => 2,
        "all" => 296,
        _ => 294,
    };
    assert_eq!(cases.len(), expected_len, "selected corpus case count");
    let by_id: BTreeMap<&str, &Case> = cases.iter().map(|c| (c.id.as_str(), c)).collect();
    let base = baseline();
    let default_opts = SolveOptions::default();

    let mut rows = String::new();
    let mut failures: Vec<String> = Vec::new();
    let (mut n_applicable, mut n_parity) = (0usize, 0usize);
    let mut worst_ratio = 0.0f64;
    let selected = cases
        .iter()
        .enumerate()
        .filter(|(i, _)| i % shards == shard)
        .count();
    for (_, c) in cases
        .iter()
        .enumerate()
        .filter(|(i, _)| i % shards == shard)
    {
        if std::env::var_os("CO_CORPUS_VERBOSE").is_some() {
            eprintln!("checking {}", c.id);
        }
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
        let primal_only = is_slow(c);
        let opts = SolveOptions {
            // The two large stock-error problems have no usable 1.x bound reference;
            // verify the computed bounds against the exact primal LP instead. This
            // intentionally does not claim observable-constraint parity.
            observable_constraints: !primal_only,
            // The primal-LP check evaluates the (unpruned) bound at exact points and does
            // not need minimal term lists. LP dominance pruning of diff-253's 46,656
            // upper-bound terms takes over an hour, against ~7.5 min unpruned.
            prune: !primal_only,
            ..SolveOptions::default()
        };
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
            ("expected_error", None) if primal_only => {
                kind = "stock 1.x error: 2.0 bounds checked against exact primal LP";
                match &res {
                    Ok(s) => {
                        let pts = c.expected["sample_points"].as_array().unwrap();
                        if pts.len() != 20 {
                            out.problems
                                .push(format!("expected 20 points, got {}", pts.len()));
                        }
                        let mut n_equal = 0;
                        for pt in pts {
                            let m = point_map(&c.expected, pt);
                            let p = common::p_in_row_order(s, &m);
                            let get = |x: &str| m.get(x).cloned();
                            let bounds = (s.result.lower.eval(&get), s.result.upper.eval(&get));
                            if let (Some((lo, up)), (Ok(l), Ok(u))) =
                                (common::lp_bounds(s, &p), bounds)
                            {
                                if l.value == lo && u.value == up {
                                    n_equal += 1;
                                }
                            }
                        }
                        if n_equal != pts.len() {
                            out.problems.push(format!(
                                "primal bounds differ at {} points",
                                pts.len() - n_equal
                            ));
                        }
                        if let Some(q) = c.expected["differential"]["expected_expansion"].as_str() {
                            if s.result.query_expanded.as_deref() != Some(q) {
                                out.problems.push("path completion differs".into());
                            }
                            if s.compiled.full.objective.as_ref().is_none_or(|o| {
                                o.alpha.iter().all(|a| a.0 == co_bounds::num::zero())
                            }) {
                                out.problems.push("path-completed objective is zero".into());
                            }
                        }
                        out.terms = format!(
                            "{} / {}",
                            s.result.lower.terms.len(),
                            s.result.upper.terms.len()
                        );
                        out.points = format!("{n_equal}/{} exact primal comparisons", pts.len());
                    }
                    Err(e) => out.problems.push(format!("solve failed: {e}")),
                }
            }
            ("expected_error", None)
                if c.expected["differential"]["reference"].as_str() == Some("zero_objective") =>
            {
                // differential case (card E6): 1.x accepts the query, but its objective is
                // identically zero and optimize_effect_2 prints no term (scdd finds no vertex of
                // a dual cone with lines); the bounds are exactly [0, 0]
                kind = "differential: 1.x prints empty bounds (zero objective); must be [0, 0]";
                match &res {
                    Ok(s) => {
                        let objective_zero =
                            s.compiled.full.objective.as_ref().is_some_and(|o| {
                                o.alpha.iter().all(|a| a.0 == co_bounds::num::zero())
                            });
                        if !objective_zero {
                            out.problems
                                .push("objective is not identically zero".into());
                        }
                        let (n, zeros) = zero_points(s, &c.expected);
                        out.terms = format!(
                            "{} / {}",
                            s.result.lower.terms.len(),
                            s.result.upper.terms.len()
                        );
                        out.points = format!("{zeros}/{n} points with L = U = 0");
                        if n == 0 || zeros != n {
                            out.problems.push(format!(
                                "bounds are not identically zero ({zeros}/{n} points)"
                            ));
                        }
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
{n_fixture} cases have latent non-`U` variables (a latent outcome measured with error; latent copies of the treatment),\n\
which `.cobound` v1 cannot declare, so the corpus has no `.cobound` for them. They run from fixtures in\n\
`crates/co-bounds/tests/data` using the marginal observation regime.\n\n\
{n_x1} cases use X1 observation maps and references from `corpus/tools/extract_x1.R`.\n\n\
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
    assert_eq!(n_parity, selected, "every selected corpus case");
}
