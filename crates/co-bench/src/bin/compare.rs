//! `compare`: criterion estimates vs the causaloptim 1.1.0 baseline (card P1).
//!
//! ```sh
//! bench/compare                       # all cases; writes bench/results/<today>.md
//! bench/compare --subset fast --scale auto --out bench/results/ci.md   # the CI gate
//! ```
//!
//! Exit status: 0 = every check within the tolerance, 1 = at least one regression,
//! 2 = incomplete data (a required benchmark has no estimate) or a usage/input error.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use co_bench::{
    compare, machine_description, read_criterion, render_markdown, repo_root, today_utc, Baseline,
    Context, MachineReference, Subset, CALIBRATION,
};

#[derive(Clone, Copy, Debug, ValueEnum)]
enum SubsetArg {
    All,
    Fast,
}

#[derive(Parser, Debug)]
#[command(
    name = "compare",
    about = "Compare criterion corpus benchmarks with the causaloptim 1.1.0 baseline and gate regressions"
)]
struct Args {
    /// Criterion output directory [default: $CRITERION_HOME, else $CARGO_TARGET_DIR/criterion,
    /// else <repo>/target/criterion]. Repeatable: with several directories (copies of
    /// repeated runs) each benchmark's time is the minimum of its per-run medians, which
    /// discards runs disturbed by other load on a shared machine.
    #[arg(long)]
    criterion: Vec<PathBuf>,
    /// The 1.1.0 baseline.
    #[arg(long)]
    baseline: Option<PathBuf>,
    /// Markdown report [default: <repo>/bench/results/<date>.md].
    #[arg(long)]
    out: Option<PathBuf>,
    /// Also write the checks as JSON.
    #[arg(long)]
    json: Option<PathBuf>,
    /// Date for the report name and title [default: today, UTC].
    #[arg(long)]
    date: Option<String>,
    /// Which cases must be present and pass.
    #[arg(long, value_enum, default_value = "all")]
    subset: SubsetArg,
    /// Noise tolerance: a ratio up to 1 + TOLERANCE passes.
    #[arg(long, default_value_t = 0.10)]
    tolerance: f64,
    /// Multiply the baseline times by this factor, or `auto`: the calibration benchmark's time
    /// here divided by its time on the reference machine (bench/machine-reference.json).
    #[arg(long, default_value = "1")]
    scale: String,
    /// The reference-machine calibration file.
    #[arg(long)]
    machine_reference: Option<PathBuf>,
    /// Write the machine-reference file from this run's calibration benchmark (run only on the
    /// machine that produced the 1.1.0 baseline), then compare as usual.
    #[arg(long)]
    update_machine_reference: bool,
}

fn run(args: Args) -> Result<i32, String> {
    let root = repo_root();
    let crits: Vec<PathBuf> = if args.criterion.is_empty() {
        vec![std::env::var_os("CRITERION_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("CARGO_TARGET_DIR")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| root.join("target"))
                    .join("criterion")
            })]
    } else {
        args.criterion.clone()
    };
    let baseline_path = args
        .baseline
        .unwrap_or_else(|| root.join("bench/baseline-1.1.0.json"));
    let mref_path = args
        .machine_reference
        .unwrap_or_else(|| root.join("bench/machine-reference.json"));
    let date = args.date.unwrap_or_else(today_utc);
    let subset = match args.subset {
        SubsetArg::All => Subset::All,
        SubsetArg::Fast => Subset::Fast,
    };
    if !(0.0..1.0).contains(&args.tolerance) {
        return Err(format!(
            "--tolerance {} out of range [0, 1)",
            args.tolerance
        ));
    }

    let baseline = Baseline::load(&baseline_path)?;
    let mut estimates = BTreeMap::new();
    for crit in &crits {
        for (k, t) in read_criterion(crit)? {
            estimates
                .entry(k)
                .and_modify(|x: &mut f64| *x = x.min(t))
                .or_insert(t);
        }
    }
    let calib = estimates
        .get(&(CALIBRATION.0.to_string(), CALIBRATION.1.to_string()))
        .copied();

    if args.update_machine_reference {
        let t = calib.ok_or("no calibration/bigint estimate to record")?;
        let m = MachineReference {
            schema: "bench-machine-reference/1".into(),
            benchmark: format!("{}/{}", CALIBRATION.0, CALIBRATION.1),
            median_s: t,
            machine: machine_description(),
            measured: date.clone(),
            note: "criterion median of the calibration benchmark on the machine of bench/baseline-1.1.0.json; \
bench/compare --scale auto divides the local calibration time by this"
                .into(),
        };
        std::fs::write(&mref_path, serde_json::to_string_pretty(&m).unwrap() + "\n")
            .map_err(|e| format!("cannot write {}: {e}", mref_path.display()))?;
        eprintln!("wrote {}", mref_path.display());
    }

    let (scale, scale_source) = if args.scale == "auto" {
        let m: MachineReference = serde_json::from_str(
            &std::fs::read_to_string(&mref_path)
                .map_err(|e| format!("cannot read {}: {e}", mref_path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", mref_path.display()))?;
        let t = calib.ok_or("--scale auto needs the calibration/bigint benchmark")?;
        (
            t / m.median_s,
            format!(
                "auto: calibration {:.2} ms here / {:.2} ms on the reference machine",
                t * 1e3,
                m.median_s * 1e3
            ),
        )
    } else {
        let f: f64 = args
            .scale
            .parse()
            .map_err(|_| format!("--scale: expected a number or `auto`, got {:?}", args.scale))?;
        if f <= 0.0 || !f.is_finite() {
            return Err("--scale must be positive".into());
        }
        (
            f,
            if f == 1.0 {
                "fixed: reference machine".to_string()
            } else {
                "fixed".to_string()
            },
        )
    };

    let report = compare(
        &baseline,
        &estimates,
        subset,
        args.tolerance,
        scale,
        &scale_source,
    );
    let command: Vec<String> = std::env::args()
        .enumerate()
        .map(|(i, a)| if i == 0 { "bench/compare".into() } else { a })
        .collect();
    let ctx = Context {
        date: date.clone(),
        machine: machine_description(),
        criterion_dir: crits
            .iter()
            .map(|crit| {
                crit.strip_prefix(&root)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| crit.display().to_string())
            })
            .collect::<Vec<_>>()
            .join("`, `"),
        n_runs: crits.len(),
        command: command.join(" "),
    };
    let md = render_markdown(&report, &baseline, &ctx);
    let out = args
        .out
        .unwrap_or_else(|| root.join("bench/results").join(format!("{date}.md")));
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&out, &md).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    if let Some(j) = &args.json {
        std::fs::write(j, serde_json::to_string_pretty(&report).unwrap() + "\n")
            .map_err(|e| format!("cannot write {}: {e}", j.display()))?;
    }

    // Console summary.
    for c in report.regressions() {
        println!(
            "REGRESSION {}/{}: {:.3} ms vs baseline {:.3} ms x {:.3} -> ratio {:.3} > {:.2}",
            c.metric.group(),
            c.case,
            c.new_s * 1e3,
            c.baseline_s * 1e3,
            report.scale,
            c.ratio,
            1.0 + report.tolerance
        );
    }
    for m in &report.missing {
        println!("MISSING {m}");
    }
    for c in &report.unknown_cases {
        println!("UNKNOWN CASE {c}");
    }
    if !report.informational.is_empty() {
        println!(
            "{} informational benchmarks (cases with no 1.1.0 baseline; not gated)",
            report.informational.len()
        );
    }
    for m in co_bench::Metric::ALL {
        if let Some(w) = report.worst(m) {
            println!("worst {}: {:.3} ({})", m.group(), w.ratio, w.case);
        }
    }
    let code = report.exit_code();
    println!(
        "{} checks, scale {:.3}: {} -> {}",
        report.checks.len(),
        report.scale,
        match code {
            0 => "PASS",
            1 => "FAIL",
            _ => "INCOMPLETE",
        },
        out.display()
    );
    Ok(code)
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("compare: {e}");
            ExitCode::from(2)
        }
    }
}
