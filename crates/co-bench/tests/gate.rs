//! The gate exits non-zero on a regression (card P1 acceptance). These tests write synthetic
//! criterion output (the same `<group>/<case>/new/{benchmark,estimates}.json` layout criterion
//! writes) derived from the real 1.1.0 baseline, inject slowdowns, and run the real `compare`
//! binary. A slowdown injected into the real benchmark (`CO_BENCH_INJECT`) is shown in
//! `bench/README.md`.

use std::path::Path;
use std::process::{Command, Output};

use co_bench::{repo_root, Baseline, Metric, FAST_SUBSET};
use serde_json::{json, Value};

fn baseline() -> Baseline {
    Baseline::load(&repo_root().join("bench/baseline-1.1.0.json")).unwrap()
}

fn write_estimate(dir: &Path, group: &str, id: &str, seconds: f64) {
    let d = dir.join(group).join(id).join("new");
    std::fs::create_dir_all(&d).unwrap();
    let bench = json!({
        "group_id": group, "function_id": id, "value_str": null, "throughput": null,
        "full_id": format!("{group}/{id}"), "directory_name": format!("{group}/{id}"),
        "title": format!("{group}/{id}")
    });
    let ns = seconds * 1e9;
    let est = |x: f64| json!({"confidence_interval": {"confidence_level": 0.95, "lower_bound": x * 0.99, "upper_bound": x * 1.01}, "point_estimate": x, "standard_error": x * 0.005});
    let estimates = json!({"mean": est(ns), "median": est(ns), "median_abs_dev": est(ns * 0.01), "slope": null, "std_dev": est(ns * 0.01)});
    std::fs::write(d.join("benchmark.json"), bench.to_string()).unwrap();
    std::fs::write(d.join("estimates.json"), estimates.to_string()).unwrap();
}

/// Criterion output with every (case, metric) at `factor(group, case)` × the 1.1.0 time, and
/// the calibration benchmark at `calibration_s`.
fn synthetic(
    dir: &Path,
    cases: &[String],
    factor: impl Fn(&str, &str) -> Option<f64>,
    calibration_s: f64,
) {
    let b = baseline();
    write_estimate(dir, "calibration", "bigint", calibration_s);
    for case in cases {
        for m in Metric::ALL {
            if let (Some(base), Some(f)) = (b.seconds(case, m), factor(m.group(), case)) {
                write_estimate(dir, m.group(), case, base * f);
            }
        }
    }
}

fn all_cases() -> Vec<String> {
    baseline().cases()
}

struct Run {
    code: i32,
    stdout: String,
    markdown: String,
    json: Value,
}

fn compare(crit: &Path, extra: &[&str]) -> Run {
    let tmp = tempfile::tempdir().unwrap();
    let md = tmp.path().join("report.md");
    let js = tmp.path().join("report.json");
    let mref = tmp.path().join("machine-reference.json");
    std::fs::write(
        &mref,
        json!({"schema": "bench-machine-reference/1", "benchmark": "calibration/bigint",
               "median_s": 0.001, "machine": "test", "measured": "2026-12-05", "note": "test"})
        .to_string(),
    )
    .unwrap();
    let out: Output = Command::new(env!("CARGO_BIN_EXE_compare"))
        .arg("--criterion")
        .arg(crit)
        .arg("--out")
        .arg(&md)
        .arg("--json")
        .arg(&js)
        .arg("--machine-reference")
        .arg(&mref)
        .arg("--date")
        .arg("2026-12-05")
        .args(extra)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let code = out.status.code().unwrap();
    assert!(
        md.exists() || code == 2,
        "no report written (exit {code}): {stderr}"
    );
    Run {
        code,
        stdout: String::from_utf8_lossy(&out.stdout).to_string(),
        markdown: std::fs::read_to_string(&md).unwrap_or_default(),
        json: std::fs::read_to_string(&js)
            .ok()
            .map(|t| serde_json::from_str(&t).unwrap())
            .unwrap_or(Value::Null),
    }
}

fn verdict(r: &Run, group: &str, case: &str) -> String {
    r.json["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["case"] == case && c["metric"] == group)
        .unwrap_or_else(|| panic!("no check {group}/{case}"))["verdict"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn passes_when_every_case_is_faster() {
    let tmp = tempfile::tempdir().unwrap();
    synthetic(tmp.path(), &all_cases(), |_, _| Some(0.5), 0.001);
    let r = compare(tmp.path(), &[]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(r.markdown.contains("**Gate: PASS.**"));
    // 38 e2e checks + 34 x 2 enumeration checks.
    assert_eq!(r.json["checks"].as_array().unwrap().len(), 38 + 68);
    assert!(r.markdown.contains("| `two_ivs` |"));
    assert!(!r.markdown.contains("## Informational"));
}

/// Corpus cases with no 1.1.0 baseline (card X1 observation regimes) are informational: they are
/// listed, never gated, and their absence is not "missing".
#[test]
fn cases_without_baseline_are_informational() {
    let x1 = [
        "iv_bivariate",
        "iv_experimental_arm",
        "iv_missing_cell",
        "iv_missing_x1_z1",
    ];
    let b = baseline();
    for c in x1 {
        assert!(b.raw["cases"].get(c).is_none(), "{c} is in the baseline");
        assert!(
            repo_root()
                .join(format!("corpus/cases/{c}.expected.json"))
                .is_file(),
            "{c}"
        );
    }
    let tmp = tempfile::tempdir().unwrap();
    synthetic(tmp.path(), &all_cases(), |_, _| Some(0.5), 0.001);
    // Slow, unbaselined benchmarks change nothing in the verdict.
    for c in x1 {
        for m in Metric::ALL {
            write_estimate(tmp.path(), m.group(), c, 100.0);
        }
    }
    let r = compare(tmp.path(), &[]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert_eq!(r.json["checks"].as_array().unwrap().len(), 38 + 68);
    assert_eq!(r.json["informational"].as_array().unwrap().len(), 4 * 3);
    assert!(r.markdown.contains("## Informational"));
    assert!(r.markdown.contains("| `iv_experimental_arm` |"));
    assert!(
        r.stdout.contains("12 informational benchmarks"),
        "{}",
        r.stdout
    );
    // The fast subset does not list them.
    let r = compare(tmp.path(), &["--subset", "fast"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(r.json["informational"].as_array().unwrap().is_empty());
}

#[test]
fn injected_e2e_slowdown_fails_the_gate() {
    let tmp = tempfile::tempdir().unwrap();
    synthetic(
        tmp.path(),
        &all_cases(),
        |g, c| {
            Some(if (g, c) == ("e2e", "iv_ate") {
                1.2
            } else {
                0.5
            })
        },
        0.001,
    );
    let r = compare(tmp.path(), &[]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains("REGRESSION e2e/iv_ate"), "{}", r.stdout);
    assert!(r.markdown.contains("**Gate: FAIL.**"));
    assert!(r.markdown.contains("## Regressions"));
    assert!(r.markdown.contains("* `e2e/iv_ate`"));
    assert_eq!(verdict(&r, "e2e", "iv_ate"), "regression");
    assert_eq!(verdict(&r, "enum_lower", "iv_ate"), "ok");
    assert_eq!(
        r.json["checks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["verdict"] == "regression")
            .count(),
        1
    );
}

#[test]
fn injected_enumeration_slowdown_fails_the_gate() {
    let tmp = tempfile::tempdir().unwrap();
    synthetic(
        tmp.path(),
        &all_cases(),
        |g, c| {
            Some(if (g, c) == ("enum_upper", "two_ivs") {
                1.11
            } else {
                0.9
            })
        },
        0.001,
    );
    let r = compare(tmp.path(), &[]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stdout.contains("REGRESSION enum_upper/two_ivs"),
        "{}",
        r.stdout
    );
    assert_eq!(verdict(&r, "enum_upper", "two_ivs"), "regression");
}

#[test]
fn slowdown_within_the_noise_tolerance_passes() {
    let tmp = tempfile::tempdir().unwrap();
    synthetic(
        tmp.path(),
        &all_cases(),
        |g, c| {
            Some(if (g, c) == ("e2e", "med_nde") {
                1.09
            } else {
                0.5
            })
        },
        0.001,
    );
    let r = compare(tmp.path(), &[]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert_eq!(verdict(&r, "e2e", "med_nde"), "noise");
    // A stricter tolerance turns the same data into a failure.
    let r = compare(tmp.path(), &["--tolerance", "0.05"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
}

#[test]
fn missing_benchmark_is_incomplete() {
    let tmp = tempfile::tempdir().unwrap();
    synthetic(
        tmp.path(),
        &all_cases(),
        |g, c| ((g, c) != ("enum_lower", "iv_z4")).then_some(0.5),
        0.001,
    );
    let r = compare(tmp.path(), &[]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(r.stdout.contains("MISSING enum_lower/iv_z4"));
    assert!(r.markdown.contains("**Gate: INCOMPLETE.**"));
}

#[test]
fn fast_subset_requires_only_the_subset() {
    let tmp = tempfile::tempdir().unwrap();
    let fast: Vec<String> = FAST_SUBSET.iter().map(|s| s.to_string()).collect();
    synthetic(tmp.path(), &fast, |_, _| Some(0.5), 0.001);
    let r = compare(tmp.path(), &["--subset", "fast"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    let n = r.json["checks"].as_array().unwrap().len();
    assert!(n >= FAST_SUBSET.len(), "{n}");
    // The full set is incomplete with the same data.
    assert_eq!(compare(tmp.path(), &[]).code, 2);

    // An injected slowdown inside the subset fails it.
    let tmp = tempfile::tempdir().unwrap();
    synthetic(
        tmp.path(),
        &fast,
        |g, c| Some(if (g, c) == ("e2e", "iv_z4") { 3.0 } else { 0.5 }),
        0.001,
    );
    let r = compare(tmp.path(), &["--subset", "fast"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains("REGRESSION e2e/iv_z4"));
}

#[test]
fn auto_scale_rescales_the_baseline_by_the_calibration_ratio() {
    // A machine twice as slow as the reference (calibration 2 ms vs 1 ms): every case at
    // 1.5 x the reference-machine 1.1.0 time is a ratio of 0.75 after scaling.
    let tmp = tempfile::tempdir().unwrap();
    synthetic(tmp.path(), &all_cases(), |_, _| Some(1.5), 0.002);
    let r = compare(tmp.path(), &["--scale", "auto"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!((r.json["scale"].as_f64().unwrap() - 2.0).abs() < 1e-9);
    let ratio = r.json["checks"][0]["ratio"].as_f64().unwrap();
    assert!((ratio - 0.75).abs() < 1e-9, "{ratio}");
    // Without scaling the same data fails.
    assert_eq!(compare(tmp.path(), &[]).code, 1);
    // A fixed scale works the same way.
    assert_eq!(compare(tmp.path(), &["--scale", "2"]).code, 0);
}

#[test]
fn repeated_runs_use_the_minimum_median() {
    // Run 1 was disturbed (e2e/iv_ate 1.5 x), run 2 was not: the gate takes the minimum.
    let r1 = tempfile::tempdir().unwrap();
    let r2 = tempfile::tempdir().unwrap();
    synthetic(
        r1.path(),
        &all_cases(),
        |g, c| {
            Some(if (g, c) == ("e2e", "iv_ate") {
                1.5
            } else {
                0.5
            })
        },
        0.001,
    );
    synthetic(r2.path(), &all_cases(), |_, _| Some(0.6), 0.001);
    assert_eq!(compare(r1.path(), &[]).code, 1);
    let p2 = r2.path().to_str().unwrap();
    let r = compare(r1.path(), &["--criterion", p2]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(r.markdown.contains("2 runs; per benchmark the minimum"));
    let c = r.json["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["case"] == "iv_ate" && c["metric"] == "e2e")
        .unwrap();
    assert!((c["ratio"].as_f64().unwrap() - 0.6).abs() < 1e-9);
}

#[test]
fn bad_input_is_a_usage_error() {
    let tmp = tempfile::tempdir().unwrap();
    let r = compare(&tmp.path().join("nope"), &[]);
    assert_eq!(r.code, 2);
    synthetic(tmp.path(), &all_cases(), |_, _| Some(0.5), 0.001);
    assert_eq!(compare(tmp.path(), &["--scale", "zero"]).code, 2);
    assert_eq!(compare(tmp.path(), &["--tolerance", "1.5"]).code, 2);
}
