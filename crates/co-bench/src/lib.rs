//! Benchmarks and the performance gate against causaloptim 1.1.0 (card P1, proposal §4.3,
//! decision D10).
//!
//! This library is the comparison side, used by the `compare` binary (`bench/compare`): it reads
//! criterion's JSON estimates (`target/criterion/<group>/<case>/new/`) written by the `corpus`
//! benchmark, and the 1.1.0 baseline `bench/baseline-1.1.0.json`, and computes per-case ratios
//! and the gate verdict. It links no engine code (and no co-poly).
//!
//! Gates, per corpus case, with time ratios `2.0 / (1.1.0 × scale)`:
//!
//! * `e2e`: 2.0 parse → bounds against 1.1.0 `total_s` (`create_causalmodel +
//!   create_linearcausalproblem + optimize_effect_2`);
//! * `enum_lower` / `enum_upper`: co-poly's enumeration path (`h_to_v_with`: duplicate-row
//!   removal, backend selection, H→V; card P2) on the stored dual H-representation against
//!   rcdd `scdd_min_s` / `scdd_max_s` on the same matrix.
//!
//! A ratio ≤ 1 meets the requirement; `1 < ratio ≤ 1 + tolerance` (default 10 %) is noise and
//! passes; above that the gate fails.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The repository root (from the crate's manifest directory).
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

/// The CI subset: cases spread over the model families, each with a meaningful 1.1.0 time,
/// small enough that the subset runs in a minute or two. It includes the two largest
/// enumerations (`two_ivs`, `iv_z4`), where 2.0 and rcdd run the same cddlib algorithm and the
/// enumeration gate is tightest, and one expected-error and one path-completion case.
pub const FAST_SUBSET: &[&str] = &[
    "iv_ate",
    "iv_monotone",
    "hyperarc_iv",
    "med_nde",
    "med_nde_arvid",
    "rj_med_cde0",
    "ods_iv",
    "iv_y3_true",
    "mr_ternary_iv",
    "med_xleft_implicit",
    "iv_contaminated",
    "two_ivs",
    "iv_z4",
];

/// Which corpus cases are benchmarked / required.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subset {
    All,
    Fast,
}

impl Subset {
    /// `CO_BENCH_SUBSET=fast` selects [`FAST_SUBSET`]; anything else (or unset) is every case.
    pub fn from_env() -> Subset {
        match std::env::var("CO_BENCH_SUBSET").as_deref() {
            Ok("fast") => Subset::Fast,
            _ => Subset::All,
        }
    }

    pub fn contains(self, case: &str) -> bool {
        match self {
            Subset::All => true,
            Subset::Fast => FAST_SUBSET.contains(&case),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Subset::All => "all",
            Subset::Fast => "fast",
        }
    }
}

/// Cases whose 1.1.0 timing has a special meaning (shown in the report).
pub fn case_note(case: &str) -> Option<&'static str> {
    Some(match case {
        "iv_med_implicit" | "med_xleft_implicit" => {
            "path completion: 1.1.0 fails (time to the error), 2.0 solves it"
        }
        "iv_contaminated" | "iv_treated_nonlinear" => {
            "expected error: both fail; time to the diagnostic"
        }
        "interventional_direct" => {
            "1.1.0 mis-completes the query (D4); 2.0 solves the correct query from the co-bounds fixture (marginal observation regime)"
        }
        "meas_error_outcome" => {
            "2.0 runs the co-bounds fixture (marginal observation regime; no corpus .cobound)"
        }
        _ => return None,
    })
}

// ------------------------------------------------------------------------------- inputs

/// The metric of one gate check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    E2e,
    EnumLower,
    EnumUpper,
}

impl Metric {
    pub const ALL: [Metric; 3] = [Metric::E2e, Metric::EnumLower, Metric::EnumUpper];

    /// The criterion group name.
    pub fn group(self) -> &'static str {
        match self {
            Metric::E2e => "e2e",
            Metric::EnumLower => "enum_lower",
            Metric::EnumUpper => "enum_upper",
        }
    }

    /// The 1.1.0 baseline field (seconds).
    pub fn baseline_field(self) -> &'static str {
        match self {
            Metric::E2e => "total_s",
            Metric::EnumLower => "scdd_min_s",
            Metric::EnumUpper => "scdd_max_s",
        }
    }
}

/// Median point estimates (seconds) from a criterion output directory, keyed by
/// (group, function id). Reads every `<group>/<id>/new/benchmark.json` + `estimates.json`.
pub fn read_criterion(dir: &Path) -> Result<BTreeMap<(String, String), f64>, String> {
    let mut out = BTreeMap::new();
    let groups = std::fs::read_dir(dir)
        .map_err(|e| format!("cannot read criterion directory {}: {e}", dir.display()))?;
    for g in groups {
        let g = g.map_err(|e| e.to_string())?.path();
        if !g.is_dir() {
            continue;
        }
        for b in std::fs::read_dir(&g).map_err(|e| e.to_string())? {
            let new = b.map_err(|e| e.to_string())?.path().join("new");
            let (bj, ej) = (new.join("benchmark.json"), new.join("estimates.json"));
            if !bj.is_file() || !ej.is_file() {
                continue;
            }
            let read = |p: &Path| -> Result<Value, String> {
                serde_json::from_str(
                    &std::fs::read_to_string(p)
                        .map_err(|e| format!("cannot read {}: {e}", p.display()))?,
                )
                .map_err(|e| format!("{}: {e}", p.display()))
            };
            let (bv, ev) = (read(&bj)?, read(&ej)?);
            let group = bv["group_id"]
                .as_str()
                .ok_or_else(|| format!("{}: no group_id", bj.display()))?;
            let id = bv["function_id"]
                .as_str()
                .ok_or_else(|| format!("{}: no function_id", bj.display()))?;
            let ns = ev["median"]["point_estimate"]
                .as_f64()
                .ok_or_else(|| format!("{}: no median.point_estimate", ej.display()))?;
            out.insert((group.to_string(), id.to_string()), ns * 1e-9);
        }
    }
    Ok(out)
}

/// The 1.1.0 baseline (`bench/baseline-1.1.0.json`, schema `bench-baseline/1`).
#[derive(Clone, Debug)]
pub struct Baseline {
    pub raw: Value,
}

impl Baseline {
    pub fn load(path: &Path) -> Result<Baseline, String> {
        let raw: Value = serde_json::from_str(
            &std::fs::read_to_string(path)
                .map_err(|e| format!("cannot read baseline {}: {e}", path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", path.display()))?;
        if raw["schema"] != "bench-baseline/1" || !raw["cases"].is_object() {
            return Err(format!("{}: not a bench-baseline/1 file", path.display()));
        }
        Ok(Baseline { raw })
    }

    /// Case ids, sorted.
    pub fn cases(&self) -> Vec<String> {
        let mut v: Vec<String> = self.raw["cases"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        v.sort();
        v
    }

    pub fn status(&self, case: &str) -> &str {
        self.raw["cases"][case]["status"].as_str().unwrap_or("?")
    }

    /// Baseline seconds for a metric, if 1.1.0 has it (no enumeration for error cases).
    pub fn seconds(&self, case: &str, m: Metric) -> Option<f64> {
        self.raw["cases"][case][m.baseline_field()].as_f64()
    }

    pub fn machine_summary(&self) -> String {
        let m = &self.raw["machine"];
        format!(
            "{}, {} logical cores, {} GB; {}; causaloptim {}, rcdd {}, igraph {}",
            m["cpu"].as_str().unwrap_or("?"),
            m["logical_cores"],
            m["memory_gb"],
            m["R"].as_str().unwrap_or("?"),
            m["causaloptim"].as_str().unwrap_or("?"),
            m["rcdd"].as_str().unwrap_or("?"),
            m["igraph"].as_str().unwrap_or("?"),
        )
    }
}

/// The calibration benchmark that `--scale auto` uses.
pub const CALIBRATION: (&str, &str) = ("calibration", "bigint");

/// `bench/machine-reference.json`: the calibration time on the reference machine (the machine
/// of the 1.1.0 baseline).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MachineReference {
    pub schema: String,
    pub benchmark: String,
    pub median_s: f64,
    pub machine: String,
    pub measured: String,
    pub note: String,
}

// ---------------------------------------------------------------------------- comparison

/// The verdict of one check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// ratio ≤ 1.
    Ok,
    /// 1 < ratio ≤ 1 + tolerance.
    Noise,
    /// ratio > 1 + tolerance: the gate fails.
    Regression,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Check {
    pub case: String,
    pub metric: Metric,
    /// 1.1.0 seconds as recorded (reference machine).
    pub baseline_s: f64,
    /// 2.0 seconds (criterion median).
    pub new_s: f64,
    /// `new_s / (baseline_s * scale)`.
    pub ratio: f64,
    pub verdict: Verdict,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub subset: String,
    pub tolerance: f64,
    pub scale: f64,
    pub scale_source: String,
    pub checks: Vec<Check>,
    /// Required benchmarks with no criterion estimate (`<group>/<case>`).
    pub missing: Vec<String>,
    /// Required cases that are not in the baseline.
    pub unknown_cases: Vec<String>,
    /// Benchmarks of corpus cases with no 1.1.0 baseline (e.g. the card X1 observation-regime
    /// cases): reported for information, never gated.
    #[serde(default)]
    pub informational: Vec<Informational>,
}

/// A benchmark with no 1.1.0 counterpart.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Informational {
    pub case: String,
    pub metric: Metric,
    /// 2.0 seconds (criterion median).
    pub new_s: f64,
}

impl Report {
    pub fn regressions(&self) -> Vec<&Check> {
        self.checks
            .iter()
            .filter(|c| c.verdict == Verdict::Regression)
            .collect()
    }

    pub fn worst(&self, m: Metric) -> Option<&Check> {
        self.checks
            .iter()
            .filter(|c| c.metric == m)
            .max_by(|a, b| a.ratio.total_cmp(&b.ratio))
    }

    /// 0 = pass, 1 = regression, 2 = incomplete data.
    pub fn exit_code(&self) -> i32 {
        if !self.regressions().is_empty() {
            1
        } else if !self.missing.is_empty() || !self.unknown_cases.is_empty() {
            2
        } else {
            0
        }
    }
}

/// Compare criterion estimates with the baseline over a subset of cases.
pub fn compare(
    baseline: &Baseline,
    estimates: &BTreeMap<(String, String), f64>,
    subset: Subset,
    tolerance: f64,
    scale: f64,
    scale_source: &str,
) -> Report {
    let mut checks = Vec::new();
    let mut missing = Vec::new();
    let unknown_cases = match subset {
        Subset::All => Vec::new(),
        Subset::Fast => FAST_SUBSET
            .iter()
            .filter(|c| baseline.raw["cases"].get(**c).is_none())
            .map(|c| c.to_string())
            .collect(),
    };
    for case in baseline.cases().into_iter().filter(|c| subset.contains(c)) {
        for m in Metric::ALL {
            let Some(base) = baseline.seconds(&case, m) else {
                continue;
            };
            let Some(&new) = estimates.get(&(m.group().to_string(), case.clone())) else {
                missing.push(format!("{}/{case}", m.group()));
                continue;
            };
            let ratio = new / (base * scale);
            let verdict = if ratio <= 1.0 {
                Verdict::Ok
            } else if ratio <= 1.0 + tolerance {
                Verdict::Noise
            } else {
                Verdict::Regression
            };
            checks.push(Check {
                case: case.clone(),
                metric: m,
                baseline_s: base,
                new_s: new,
                ratio,
                verdict,
            });
        }
    }
    let informational = estimates
        .iter()
        .filter_map(|((group, case), &new_s)| {
            let metric = Metric::ALL.into_iter().find(|m| m.group() == group)?;
            (baseline.raw["cases"].get(case).is_none() && subset.contains(case)).then(|| {
                Informational {
                    case: case.clone(),
                    metric,
                    new_s,
                }
            })
        })
        .collect();
    Report {
        subset: subset.name().to_string(),
        tolerance,
        scale,
        scale_source: scale_source.to_string(),
        checks,
        missing,
        unknown_cases,
        informational,
    }
}

// ------------------------------------------------------------------------------- output

fn fmt_ms(s: f64) -> String {
    let ms = s * 1e3;
    if ms >= 100.0 {
        format!("{ms:.0}")
    } else if ms >= 1.0 {
        format!("{ms:.2}")
    } else {
        format!("{ms:.3}")
    }
}

fn verdict_word(v: Verdict) -> &'static str {
    match v {
        Verdict::Ok => "ok",
        Verdict::Noise => "noise (≤ tolerance)",
        Verdict::Regression => "**REGRESSION**",
    }
}

/// Context lines for the report header.
pub struct Context {
    pub date: String,
    pub machine: String,
    pub criterion_dir: String,
    /// Number of criterion runs merged (minimum of the per-run medians).
    pub n_runs: usize,
    pub command: String,
}

/// The markdown report (`bench/results/<date>.md`).
pub fn render_markdown(report: &Report, baseline: &Baseline, ctx: &Context) -> String {
    let mut s = String::new();
    let n_cases = {
        let mut v: Vec<&str> = report.checks.iter().map(|c| c.case.as_str()).collect();
        v.dedup();
        v.len()
    };
    let _ = writeln!(s, "# Benchmarks vs causaloptim 1.1.0: {}\n", ctx.date);
    let _ = writeln!(
        s,
        "Written by `bench/compare` (card P1; gates from proposal §4.3, case set from decision D10). Do not edit by hand.\n"
    );
    let _ = writeln!(s, "* **Machine (2.0):** {}", ctx.machine);
    let _ = writeln!(
        s,
        "* **Baseline (1.1.0):** `bench/baseline-1.1.0.json`, {}; generated {}",
        baseline.machine_summary(),
        baseline.raw["generated"].as_str().unwrap_or("?")
    );
    let _ = writeln!(s, "* **Command:** `{}`", ctx.command);
    let _ = writeln!(
        s,
        "* **Criterion output:** `{}` ({})",
        ctx.criterion_dir,
        if ctx.n_runs > 1 {
            format!(
                "{} runs; per benchmark the minimum of the per-run medians",
                ctx.n_runs
            )
        } else {
            "median of the samples".to_string()
        }
    );
    let _ = writeln!(
        s,
        "* **Subset:** {} ({n_cases} cases, {} checks); **tolerance:** {:.0} %; **baseline scale:** {:.3} ({})",
        report.subset,
        report.checks.len(),
        report.tolerance * 100.0,
        report.scale,
        report.scale_source
    );
    let regs = report.regressions();
    let n_ok = report
        .checks
        .iter()
        .filter(|c| c.verdict == Verdict::Ok)
        .count();
    let n_noise = report
        .checks
        .iter()
        .filter(|c| c.verdict == Verdict::Noise)
        .count();
    let _ = writeln!(
        s,
        "\n**Gate: {}.** {n_ok} checks at or below 1.1.0, {n_noise} within the noise tolerance, {} regressions{}.\n",
        match report.exit_code() {
            0 => "PASS",
            1 => "FAIL",
            _ => "INCOMPLETE",
        },
        regs.len(),
        if report.missing.is_empty() {
            String::new()
        } else {
            format!(", {} missing benchmarks", report.missing.len())
        }
    );
    for m in Metric::ALL {
        if let Some(w) = report.worst(m) {
            let _ = writeln!(
                s,
                "* worst `{}` ratio: {:.3} (`{}`)",
                m.group(),
                w.ratio,
                w.case
            );
        }
    }
    let _ = writeln!(
        s,
        "\nRatio = 2.0 / (1.1.0 × scale). `e2e`: 2.0 parse → bounds (one `co_bounds::solve` with the default backend \
`AutoBackend`, i.e. cddlib, or cddlib/lrslib per dual polyhedron in a build with the `lrs` feature; observable \
constraints included) vs 1.1.0 `create_causalmodel + create_linearcausalproblem + optimize_effect_2`. \
`lower`/`upper`: co-poly's enumeration path `h_to_v_with` (duplicate-row removal, backend selection, H→V) on the \
stored dual H-representation vs rcdd `scdd` on the same matrix \
(`dual.min` / `dual.max`). 1.1.0 times are medians of 5 `system.time` runs, so values of a few ms are at R's 1 ms \
timer resolution.\n"
    );
    let _ = writeln!(
        s,
        "| case | e2e 1.1.0 (ms) | e2e 2.0 (ms) | ratio | lower scdd (ms) | lower 2.0 (ms) | ratio | upper scdd (ms) | upper 2.0 (ms) | ratio | verdict | note |"
    );
    let _ = writeln!(
        s,
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|---|"
    );
    let mut by_case: BTreeMap<&str, BTreeMap<Metric, &Check>> = BTreeMap::new();
    for c in &report.checks {
        by_case.entry(&c.case).or_default().insert(c.metric, c);
    }
    for (case, ms) in &by_case {
        let mut row = format!("| `{case}` |");
        for m in Metric::ALL {
            match ms.get(&m) {
                Some(c) => {
                    let _ = write!(
                        row,
                        " {} | {} | {:.3} |",
                        fmt_ms(c.baseline_s),
                        fmt_ms(c.new_s),
                        c.ratio
                    );
                }
                None => row.push_str(" | | |"),
            }
        }
        let worst = ms
            .values()
            .map(|c| c.verdict)
            .max_by_key(|v| match v {
                Verdict::Ok => 0,
                Verdict::Noise => 1,
                Verdict::Regression => 2,
            })
            .unwrap();
        let _ = writeln!(
            row,
            " {} | {} |",
            verdict_word(worst),
            case_note(case).unwrap_or("")
        );
        s.push_str(&row);
    }
    if !regs.is_empty() {
        let _ = writeln!(s, "\n## Regressions\n");
        for c in &regs {
            let _ = writeln!(
                s,
                "* `{}/{}`: {} ms vs {} ms (× scale {:.3}): ratio {:.3} > {:.2}",
                c.metric.group(),
                c.case,
                fmt_ms(c.new_s),
                fmt_ms(c.baseline_s),
                report.scale,
                c.ratio,
                1.0 + report.tolerance
            );
        }
    }
    if !report.informational.is_empty() {
        let _ = writeln!(
            s,
            "\n## Informational (no 1.1.0 baseline; not gated)\n\n\
Corpus cases added after the 1.1.0 baseline, e.g. the card X1 observation regimes, which 1.1.0 cannot express.\n"
        );
        let _ = writeln!(
            s,
            "| case | e2e 2.0 (ms) | lower 2.0 (ms) | upper 2.0 (ms) |"
        );
        let _ = writeln!(s, "|---|---:|---:|---:|");
        let mut by_case: BTreeMap<&str, BTreeMap<Metric, f64>> = BTreeMap::new();
        for i in &report.informational {
            by_case
                .entry(&i.case)
                .or_default()
                .insert(i.metric, i.new_s);
        }
        for (case, ms) in &by_case {
            let cell = |m: Metric| ms.get(&m).map(|&x| fmt_ms(x)).unwrap_or_default();
            let _ = writeln!(
                s,
                "| `{case}` | {} | {} | {} |",
                cell(Metric::E2e),
                cell(Metric::EnumLower),
                cell(Metric::EnumUpper)
            );
        }
    }
    if !report.missing.is_empty() || !report.unknown_cases.is_empty() {
        let _ = writeln!(s, "\n## Missing\n");
        for m in &report.missing {
            let _ = writeln!(s, "* no criterion estimate for `{m}`");
        }
        for c in &report.unknown_cases {
            let _ = writeln!(s, "* `{c}` is not in the baseline");
        }
    }
    s
}

/// Today's date (UTC) as `YYYY-MM-DD`.
pub fn today_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    civil_date((secs / 86_400) as i64)
}

/// Days since 1970-01-01 → `YYYY-MM-DD` (proleptic Gregorian; Howard Hinnant's algorithm).
pub fn civil_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// This machine, from `/proc/cpuinfo` where available.
pub fn machine_description() -> String {
    let cpu = std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|t| {
            t.lines()
                .find(|l| l.starts_with("model name"))
                .and_then(|l| l.split_once(':'))
                .map(|(_, v)| v.trim().to_string())
        })
        .unwrap_or_else(|| std::env::consts::ARCH.to_string());
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    format!("{cpu}, {cores} logical cores, {}", std::env::consts::OS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil_date(0), "1970-01-01");
        assert_eq!(civil_date(20_792), "2026-12-05");
        assert_eq!(civil_date(11_016), "2000-02-29");
    }

    #[test]
    fn fast_subset_is_in_the_baseline() {
        let b = Baseline::load(&repo_root().join("bench/baseline-1.1.0.json")).unwrap();
        for c in FAST_SUBSET {
            assert!(b.raw["cases"].get(*c).is_some(), "{c}");
        }
    }
}
