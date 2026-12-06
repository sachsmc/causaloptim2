//! Validity and tightness properties on random problems (card E6, proposal §4.2). No
//! causaloptim 1.x is involved.
//!
//! For each problem from the `co-gen` proptest strategy that co-bounds solves, and for random
//! response-type distributions `q` (one dense, as 1.x `sample_distribution_rational` draws them,
//! and one sparse, which puts `p = P q` on the boundary of the observable polytope):
//!
//! * **validity**: `L(P q) ≤ αᵀq ≤ U(P q)`, exactly, with α and `q` over the unmerged response
//!   types (so column merging is checked too);
//! * **tightness**: the exact primal LP optimum `min / max {αᵀq' : P q' = P q, q' ≥ 0, 1ᵀq' = 1}`
//!   (co-poly, cddlib's exact simplex) equals the symbolic bound `L(P q)` / `U(P q)`;
//! * the observable constraints of the bound result hold at `P q`.
//!
//! The number of problems is `CO_PROP_CASES` (default 2000 per test in a release build, 48 in a
//! debug build); each test asserts that at least that many problems were solved and checked:
//!
//! ```text
//! cargo test --release -p co-bounds --test properties -- --nocapture
//! ```
//!
//! A failure prints the generated `.cobound` (proptest shrinks it first).

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use co_bounds::num::{self, Q};
use co_bounds::sample::{p_of, sample_distribution_rational, sample_from_weights, Sample};
use co_bounds::{solve, CddBackend, SolveOptions, Solved};
use co_gen::{GenOptions, Problem, SidesMode, SplitMix64};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed, TestCaseError, TestRunner};

fn cases() -> u32 {
    std::env::var("CO_PROP_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(if cfg!(debug_assertions) { 48 } else { 2000 })
}

#[derive(Default)]
struct Counts {
    generated: AtomicUsize,
    solved: AtomicUsize,
    rejected: AtomicUsize,
    points: AtomicUsize,
    restricted: AtomicUsize,
    codes: std::sync::Mutex<std::collections::BTreeMap<String, usize>>,
}

fn check_point(s: &Solved, sample: &Sample) -> Result<(), String> {
    let full = &s.compiled.full;
    let alpha = &full.objective.as_ref().ok_or("no objective")?.alpha;
    let value: Q = alpha.iter().zip(&sample.q).map(|(a, x)| &a.0 * x).sum();
    // p from the unmerged problem equals p from the merged one
    let p_full = p_of(&full.p.columns, full.p.n_rows(), &sample.q);
    let rows = &s.compiled.problem().p.rows;
    for (o, x) in rows.iter().zip(&sample.p) {
        let i = full
            .p
            .rows
            .iter()
            .position(|r| r.symbol == o.symbol)
            .ok_or("row missing from the unmerged problem")?;
        if p_full[i] != *x {
            return Err(format!(
                "P q differs between merged and unmerged at {}",
                o.symbol
            ));
        }
    }
    let get = |sym: &str| {
        rows.iter()
            .position(|o| o.symbol == sym)
            .map(|i| sample.p[i].clone())
    };
    let lo = s.result.lower.eval(&get)?.value;
    let up = s.result.upper.eval(&get)?.value;
    let show = |x: &Q| num::to_string(x);
    if !(lo <= value && value <= up) {
        return Err(format!(
            "validity: L = {}, alpha.q = {}, U = {}",
            show(&lo),
            show(&value),
            show(&up)
        ));
    }
    for c in &s.result.observable_constraints {
        if !c.holds(&get)? {
            return Err("an observable constraint fails at P q".into());
        }
    }
    let (lp_lo, lp_up) =
        common::lp_bounds(s, &sample.p).ok_or("the primal LP is infeasible at P q")?;
    if lp_lo != lo || lp_up != up {
        return Err(format!(
            "tightness: symbolic [{}, {}], LP [{}, {}]",
            show(&lo),
            show(&up),
            show(&lp_lo),
            show(&lp_up)
        ));
    }
    Ok(())
}

fn check_problem(p: &Problem, seed: u64, counts: &Counts) -> Result<(), TestCaseError> {
    counts.generated.fetch_add(1, Ordering::Relaxed);
    let model = p
        .model()
        .map_err(|e| TestCaseError::fail(format!("{e:?}")))?;
    let t0 = std::time::Instant::now();
    // V→H of the observable polytope is exponential in |p| and checked by the corpus
    // harness; here it is computed only for small domains
    let opts = SolveOptions {
        observable_constraints: p.n_observables() <= 16,
        compile: co_lp::CompileOptions {
            // automatic sides may enlarge the outcome side; larger problems are rejected
            // with L204 (counted, not checked)
            max_response_types: 64,
            ..co_lp::CompileOptions::default()
        },
        ..SolveOptions::default()
    };
    let res = solve(&model, &opts, &CddBackend);
    if std::env::var("CO_PROP_VERBOSE").is_ok() {
        eprintln!(
            "  |q| {} |p| {} {:?} {:.0} ms: {}",
            p.n_response_types(),
            p.n_observables(),
            res.as_ref().map(|s| s.compiled.problem().n_cols()).ok(),
            t0.elapsed().as_secs_f64() * 1000.0,
            p.query
        );
    }
    let s = match res {
        Ok(s) => s,
        Err(e) => {
            // a structured rejection (Q120: an objective that is not linear in q; L204: the
            // automatic sides exceed the size limit; ...) is not a property failure; a backend
            // or internal failure (B3xx) is
            let codes = e.codes();
            if codes
                .iter()
                .all(|c| ["Q", "M", "L", "W"].iter().any(|k| c.starts_with(k)))
            {
                counts.rejected.fetch_add(1, Ordering::Relaxed);
                *counts
                    .codes
                    .lock()
                    .unwrap()
                    .entry(codes.first().map(|c| c.to_string()).unwrap_or_default())
                    .or_default() += 1;
                return Ok(());
            }
            return Err(TestCaseError::fail(format!("solve failed: {e}")));
        }
    };
    if !s.compiled.problem().constraint_rows.is_empty() {
        // random q need not satisfy probability constraints; co-gen does not write them
        return Err(TestCaseError::fail("unexpected constraint rows"));
    }
    if !p.constraints.is_empty() || !p.monotone_edges.is_empty() {
        counts.restricted.fetch_add(1, Ordering::Relaxed);
    }
    let n = s.compiled.full.n_cols();
    let mut rng = SplitMix64::new(seed);
    let mut uniform = || rng.uniform();
    let dense = sample_distribution_rational(&s.compiled, &mut uniform);
    // sparse: one to three response types with weight
    let mut w = vec![0u64; n];
    let k = 1 + (rng.next_u64() % 3) as usize;
    for _ in 0..k {
        w[(rng.next_u64() % n as u64) as usize] += 1 + rng.next_u64() % 9;
    }
    let sparse = sample_from_weights(&s.compiled, w);
    for (name, sample) in [("dense", &dense), ("sparse", &sparse)] {
        check_point(&s, sample).map_err(|e| {
            TestCaseError::fail(format!(
                "{name} point, weights {:?}: {e}\nquery {}",
                sample.weights, p.query
            ))
        })?;
        counts.points.fetch_add(1, Ordering::Relaxed);
    }
    counts.solved.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

fn run(name: &str, opts: GenOptions) {
    let n = cases();
    let counts = Counts::default();
    // A fixed proptest seed (distinct per test) so a run is reproducible: the default
    // `RngSeed::Random` drew a fresh stream on every invocation, which the report had
    // to flag as unseeded. Failures still print the generated problem.
    let fixed_seed = name.bytes().fold(0x9e37_79b9u64, |acc, b| {
        acc.wrapping_mul(0x100_0000_01b3).wrapping_add(b as u64)
    });
    let mut runner = TestRunner::new(Config {
        cases: n,
        failure_persistence: None,
        max_shrink_iters: 200,
        rng_seed: RngSeed::Fixed(fixed_seed),
        ..Config::default()
    });
    let strategy = (co_gen::strategy::problems(opts.clone()), any::<u64>());
    let res = runner.run(&strategy, |(p, seed)| {
        let r = check_problem(&p, seed, &counts);
        if r.is_err() {
            eprintln!(
                "failing problem:\n{}",
                p.to_json_string("property failure", serde_json::Value::Null)
            );
        }
        r
    });
    let (g, s, rj, pts, rs) = (
        counts.generated.load(Ordering::Relaxed),
        counts.solved.load(Ordering::Relaxed),
        counts.rejected.load(Ordering::Relaxed),
        counts.points.load(Ordering::Relaxed),
        counts.restricted.load(Ordering::Relaxed),
    );
    eprintln!(
        "{name}: {g} generated, {s} solved and checked ({rs} with monotonicity), {rj} rejected by a diagnostic, {pts} points"
    );
    if let Err(e) = res {
        panic!("{name}: {e}");
    }
    // proptest counts a case only when it passes; rejected problems pass trivially, so ask
    // for enough solved problems by topping up with seeded ones. Bounded so that a
    // configuration where nothing solves fails the assertion below instead of looping
    // forever.
    let mut seed = 0u64;
    let mut solved = s;
    let max_top_up = (n as u64).saturating_mul(20).saturating_add(1000);
    while solved < n as usize && seed < max_top_up {
        let p = co_gen::from_seed(0x5eed_0000 + seed, &opts);
        let before = counts.solved.load(Ordering::Relaxed);
        if let Err(e) = check_problem(&p, seed, &counts) {
            panic!(
                "{name}: seeded problem {} failed: {e}\n{}",
                0x5eed_0000 + seed,
                p.to_json_string("property failure", serde_json::Value::Null)
            );
        }
        solved += counts.solved.load(Ordering::Relaxed) - before;
        seed += 1;
    }
    eprintln!(
        "{name}: {solved} problems solved and checked in total (validity and tightness at {} points); rejections by code: {:?}",
        counts.points.load(Ordering::Relaxed),
        counts.codes.lock().unwrap()
    );
    assert!(solved >= n as usize);
}

/// Problems causaloptim 1.1.0 can express (explicit sides), kept small enough for 2000 solves.
#[test]
fn validity_and_tightness_explicit_sides() {
    run(
        "explicit sides",
        GenOptions {
            max_vars: 4,
            max_q: 64,
            max_p: 16,
            ..GenOptions::default()
        },
    );
}

/// Automatic sides and constructs outside 1.1.0 (monotone edges anywhere).
#[test]
fn validity_and_tightness_automatic_sides() {
    run(
        "automatic sides",
        GenOptions {
            max_vars: 4,
            max_q: 64,
            max_p: 16,
            sides: SidesMode::Automatic,
            compat_1x: false,
            ..GenOptions::default()
        },
    );
}
