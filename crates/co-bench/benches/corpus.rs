//! Corpus benchmarks (card P1, decision D10: the models of the causaloptim 1.1.0 test suite).
//!
//! Groups (criterion ids `<group>/<case>`):
//!
//! * `e2e/<case>`: parse the `.cobound` text (already in memory) and solve it with the default
//!   backend (`co_bounds::AutoBackend::default()`: cddlib or lrslib per dual polyhedron, card
//!   P2) and the default options (duplicate-row removal): construction, both vertex
//!   enumerations, canonical terms and the observable constraints, i.e. one `causaloptim2
//!   solve` without file I/O. 1.1.0 counterpart: `total_s` =
//!   `create_causalmodel + create_linearcausalproblem + optimize_effect_2`. Expected-error
//!   cases are timed to the diagnostic (1.1.0: to the error).
//! * `enum_lower/<case>`, `enum_upper/<case>`: the production enumeration path
//!   `co_poly::h_to_v_with(h, BackendChoice::Auto, Redundancy::Duplicates)` (duplicate-row
//!   removal, backend selection, enumeration) on the dual H-representation stored in
//!   `corpus/cases/<case>.expected.json` (`dual.min` gives the lower bound, `dual.max` the
//!   upper). 1.1.0 counterpart: `scdd_min_s` / `scdd_max_s` (rcdd `scdd` on the same matrix,
//!   with the options `opt_effect()` passes).
//! * With `CO_BENCH_BACKENDS=1` only (card P2 evidence, not gated): `enum_cdd_<side>/<case>`
//!   (plain `co_poly::h_to_v`, i.e. cddlib on the matrix as stored: the P1 measurement) and,
//!   in a build with the `lrs` feature, `enum_lrs_<side>/<case>` (lrslib on the matrix as
//!   stored).
//! * Cases with no 1.1.0 baseline (the card X1 observation-regime cases `iv_bivariate`,
//!   `iv_experimental_arm`, `iv_missing_cell`, `iv_missing_x1_z1`) are benchmarked too; `compare`
//!   lists them as informational and they never enter the gate.
//! * `calibration/bigint`: a fixed exact-integer workload that uses no workspace code;
//!   `bench/compare --scale auto` uses it to rescale the reference-machine baseline on other
//!   machines (CI).
//!
//! ```sh
//! cargo bench -p co-bench --bench corpus                      # every case (~8 min)
//! CO_BENCH_SUBSET=fast cargo bench -p co-bench --bench corpus  # the CI subset
//! bench/compare                                                # writes bench/results/<date>.md
//! ```
//!
//! `CO_BENCH_INJECT="e2e/iv_ate=30,enum_upper/two_ivs=2"` multiplies the time of the listed
//! benchmarks by busy-waiting after each call (used to demonstrate the gate; `bench/README.md`).

use std::collections::BTreeMap;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use co_bench::{repo_root, Subset};
use co_bounds::{solve, AutoBackend, SolveOptions};
use co_model::Model;
use co_poly::{h_to_v_with, BackendChoice, BackendKind, HRep, Redundancy};
use criterion::measurement::Measurement;
use criterion::{criterion_group, criterion_main, BenchmarkGroup, Criterion};
use num_bigint::BigInt;
use serde_json::Value;

struct Case {
    id: String,
    /// The `.cobound` text (corpus file, or the co-bounds fixture with a `marginal` observation
    /// regime for cases whose 1.x model has an unobserved variable).
    cobound: Option<String>,
    /// Stored dual H-representations (rcdd rows): (lower, upper).
    hreps: Option<(HRep, HRep)>,
    /// The 2.0 solve must succeed even on the two path-completion fixtures where 1.x failed.
    expect_solve: bool,
}

fn rcdd_rows(v: &Value) -> Vec<Vec<String>> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|r| {
            r.as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect()
        })
        .collect()
}

fn load_cases(subset: Subset) -> Vec<Case> {
    let root = repo_root();
    let dir = root.join("corpus/cases");
    let fixtures = root.join("crates/co-bounds/tests/data");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".expected.json"))
        .collect();
    paths.sort();
    let cases: Vec<Case> = paths
        .into_iter()
        .filter_map(|p| {
            let exp: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            let id = exp["case"].as_str().unwrap().to_string();
            if !subset.contains(&id) {
                return None;
            }
            let cobound_path: Option<PathBuf> = match exp["model"]["cobound"].as_str() {
                Some(f) => Some(dir.join(f)),
                None => Some(fixtures.join(format!("{id}.cobound"))).filter(|f| f.exists()),
            };
            let cobound = cobound_path.map(|f| std::fs::read_to_string(f).unwrap());
            let hreps = (exp["status"] == "ok").then(|| {
                let side = |s: &str| {
                    HRep::from_rcdd_rows(&rcdd_rows(&exp["dual"][s]["hrep"]["rows"]))
                        .unwrap_or_else(|e| panic!("{id}/{s}: {e}"))
                };
                (side("min"), side("max"))
            });
            let expect_solve = exp["status"] == "ok"
                || matches!(id.as_str(), "iv_med_implicit" | "med_xleft_implicit");
            Some(Case {
                id,
                cobound,
                hreps,
                expect_solve,
            })
        })
        .collect();
    assert!(!cases.is_empty(), "no corpus cases selected");
    cases
}

/// `CO_BENCH_INJECT`: benchmark id -> time multiplier.
fn injections() -> BTreeMap<String, f64> {
    std::env::var("CO_BENCH_INJECT")
        .unwrap_or_default()
        .split(',')
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            let (k, f) = s.split_once('=').unwrap_or_else(|| {
                panic!("CO_BENCH_INJECT: expected <group>/<case>=<factor>, got {s:?}")
            });
            let f: f64 = f.trim().parse().expect("CO_BENCH_INJECT factor");
            assert!(f >= 1.0, "CO_BENCH_INJECT factor must be >= 1");
            (k.trim().to_string(), f)
        })
        .collect()
}

/// Run `f`, then busy-wait until `factor` times its duration has passed (injected slowdown).
fn slowed<T>(factor: Option<f64>, f: impl FnOnce() -> T) -> T {
    let t0 = Instant::now();
    let out = f();
    if let Some(k) = factor {
        let target = t0.elapsed().mul_f64(k);
        while t0.elapsed() < target {
            std::hint::spin_loop();
        }
    }
    out
}

fn configure<M: Measurement>(g: &mut BenchmarkGroup<'_, M>, quick: bool) {
    if quick {
        g.sample_size(10)
            .warm_up_time(Duration::from_millis(500))
            .measurement_time(Duration::from_secs(2));
    } else {
        g.sample_size(20)
            .warm_up_time(Duration::from_secs(1))
            .measurement_time(Duration::from_secs(3));
    }
}

/// Fixed exact-integer workload (no workspace code): fraction-free (Bareiss) elimination of a
/// 28x28 integer matrix; returns the determinant's decimal string.
fn calibration_workload() -> String {
    let n = 28usize;
    let mut a: Vec<Vec<BigInt>> = (0..n)
        .map(|i| {
            (0..n)
                .map(|j| {
                    let x = ((i * 7 + j * 13 + i * j * 3) % 19) as i64 - 9;
                    BigInt::from(if i == j { x + 40 } else { x })
                })
                .collect()
        })
        .collect();
    let mut prev = BigInt::from(1);
    for k in 0..n - 1 {
        for i in k + 1..n {
            for j in k + 1..n {
                a[i][j] = (&a[i][j] * &a[k][k] - &a[i][k] * &a[k][j]) / &prev;
            }
        }
        prev = a[k][k].clone();
    }
    a[n - 1][n - 1].to_string()
}

fn benches(c: &mut Criterion) {
    let subset = Subset::from_env();
    let quick = subset == Subset::Fast;
    let inject = injections();
    let cases = load_cases(subset);
    let backend = AutoBackend::default();

    {
        let mut g = c.benchmark_group("calibration");
        configure(&mut g, quick);
        g.bench_function("bigint", |b| b.iter(|| black_box(calibration_workload())));
        g.finish();
    }

    {
        let mut g = c.benchmark_group("e2e");
        configure(&mut g, quick);
        for case in &cases {
            let Some(text) = &case.cobound else { continue };
            // Never reward an accidental early diagnostic with a better time.
            let model = Model::from_json_str(text).expect("valid benchmark fixture");
            let opts = SolveOptions::default();
            let sanity = solve(&model, &opts, &backend);
            assert_eq!(
                sanity.is_ok(),
                case.expect_solve,
                "{}: {:?}",
                case.id,
                sanity.err()
            );
            let factor = inject.get(&format!("e2e/{}", case.id)).copied();
            g.bench_function(&case.id, |b| {
                b.iter(|| {
                    slowed(factor, || {
                        // Parse -> bounds. A diagnostic (expected-error case) is also a timed outcome.
                        // The observation regime (card X1) is part of the model and is
                        // applied by `co_lp::compile` inside `solve`.
                        let r = Model::from_json_str(black_box(text)).map(|model| {
                            solve(&model, &SolveOptions::default(), &backend).map(|s| s.result)
                        });
                        black_box(r)
                    })
                })
            });
        }
        g.finish();
    }

    for (group, lower) in [("enum_lower", true), ("enum_upper", false)] {
        let mut g = c.benchmark_group(group);
        configure(&mut g, quick);
        for case in &cases {
            let Some((lo, up)) = &case.hreps else {
                continue;
            };
            let h = if lower { lo } else { up };
            let factor = inject.get(&format!("{group}/{}", case.id)).copied();
            g.bench_function(&case.id, |b| {
                b.iter(|| {
                    slowed(factor, || {
                        black_box(
                            h_to_v_with(black_box(h), BackendChoice::Auto, Redundancy::Duplicates)
                                .unwrap(),
                        )
                    })
                })
            });
        }
        g.finish();
    }

    if std::env::var("CO_BENCH_BACKENDS").is_ok_and(|v| v == "1") {
        let mut groups: Vec<(&str, bool, BackendChoice)> = vec![
            ("enum_cdd_lower", true, BackendChoice::Cdd),
            ("enum_cdd_upper", false, BackendChoice::Cdd),
        ];
        if BackendKind::Lrs.available() {
            groups.push(("enum_lrs_lower", true, BackendChoice::Lrs));
            groups.push(("enum_lrs_upper", false, BackendChoice::Lrs));
        }
        for (group, lower, choice) in groups {
            let mut g = c.benchmark_group(group);
            configure(&mut g, quick);
            for case in &cases {
                let Some((lo, up)) = &case.hreps else {
                    continue;
                };
                let h = if lower { lo } else { up };
                g.bench_function(&case.id, |b| {
                    b.iter(|| {
                        black_box(h_to_v_with(black_box(h), choice, Redundancy::None).unwrap())
                    })
                });
            }
            g.finish();
        }
    }
}

fn config() -> Criterion {
    // No plots: bench/compare reads criterion's JSON estimates.
    Criterion::default().without_plots()
}

criterion_group! {
    name = corpus;
    config = config();
    targets = benches
}
criterion_main!(corpus);
