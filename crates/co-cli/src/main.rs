//! `causaloptim2`: command line interface.
//!
//! * `solve <file.cobound> [--format json|text] [--out FILE] [--certificates] [--backend
//!   auto|cdd|lrs] [--redundancy none|duplicates|full] [--hyperarc] [--prune|--no-prune] [--prune-budget N]
//!   [--omit-model|--include-model]`: symbolic bounds
//!   (bound-result JSON, `spec/bound-result.schema.json`, or readable text), optionally with
//!   exact validity and sharpness certificates (co-cert). JSON output embeds the full model
//!   (schema 1.4, `model` member, raw input preserved) by default when `--certificates` is
//!   given; `--include-model` forces it, `--omit-model` suppresses it.
//! * `verify <bounds.json> --model <file.cobound> [--format json|text]`: re-check the
//!   certificates of a bound result exactly (no LP solved).
//! * `check <file.cobound> [--format json|text]`: model validation, side assignment and the
//!   Conditions, `OnlyR` per probability, problem size; no vertex enumeration.
//! * `eval <bounds.json> --data <file.csv|file.json> [--exact] [--format json|text]`: bounds
//!   at data (probabilities, counts or individual rows), active terms, testable implications.
//! * `matrices <file.cobound> [--format json|csv] [--out PATH]`: every intermediate (D11).
//! * `covariates <file.cobound> --covariate S [--base FILE] [--levels N] [--data FILE]
//!   [--samples N] [--seed N] [--exact] [--format json|text] [--out FILE] [--average-out
//!   FILE]`: cm / ca / co for a discrete covariate with the validity and sharpness audits
//!   (co-cov, card V1). `eval` also evaluates the covariate-averaged bound results it writes.
//! * `export <bounds.json> --format latex|mathml|markdown|text|json|r|python|js|stan|julia
//!   [--out FILE] [--name NAME] [--prob P|Pr] [--notation full|subscript] [--env cases|align]
//!   [--standalone] [--uppercase] [--style report|1x] [--order X,Y,...] [--math]
//!   [--strip-data-certificates]`: documents and generated code (`co_bounds::export`).
//!   `--strip-data-certificates` removes only sharpness witnesses explicitly tagged as
//!   specific to one data point (`origin: "data"`); generic attained witnesses and validity
//!   certificates are kept.
//! * `gen [--seed N] [--count N] [--out-dir DIR] [--prefix F] [--min-vars N] [--max-vars N]`
//!   `[--max-levels N] [--max-q N] [--max-p N] [--max-all N] [--auto-sides]`
//!   `[--no-monotonicity] [--no-compat-1x] [--template T]`: random `.cobound` problems
//!   (`co-gen`), for differential and property testing.
//!
//! Exit status: 0 success; 1 the model or the bounds are rejected (diagnostics are printed);
//! 2 invalid command line; 3 an input file cannot be read or parsed.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use co_bounds::{
    eval, export, matrices, solve, text, AnyBoundResult, AutoBackend, BackendChoice, BoundResult,
    CddBackend, Redundancy, SolveOptions, ValueDetail,
};
use co_lp::{CompileOptions, Diagnostic};
use co_model::Model;
use serde_json::{json, Value};

/// Tight symbolic bounds on causal effects.
#[derive(Parser, Debug)]
#[command(
    name = "causaloptim2",
    version,
    about = "Tight symbolic bounds on causal effects"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Format {
    Json,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum MatrixFormat {
    Json,
    Csv,
}

/// `--backend`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum BackendArg {
    /// Pick per problem (the heuristic).
    Auto,
    /// cddlib (double description).
    #[value(alias = "cddlib")]
    Cdd,
    /// lrslib (reverse search).
    #[value(alias = "lrslib")]
    Lrs,
}

impl BackendArg {
    fn backend(self) -> AutoBackend {
        AutoBackend::new(match self {
            BackendArg::Auto => BackendChoice::Auto,
            BackendArg::Cdd => BackendChoice::Cdd,
            BackendArg::Lrs => BackendChoice::Lrs,
        })
    }
}

/// `--redundancy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum RedundancyArg {
    /// No redundancy removal.
    None,
    /// Drop duplicate rows (exact, no LP).
    Duplicates,
    /// Full redundancy removal with LPs (1.x `redundant = TRUE`).
    Full,
}

impl RedundancyArg {
    fn redundancy(self) -> Redundancy {
        match self {
            RedundancyArg::None => Redundancy::None,
            RedundancyArg::Duplicates => Redundancy::Duplicates,
            RedundancyArg::Full => Redundancy::Full,
        }
    }
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Compute symbolic lower and upper bounds for a .cobound model.
    Solve {
        /// The .cobound model.
        file: PathBuf,
        /// Output format.
        #[arg(long, value_enum, default_value_t = Format::Json)]
        format: Format,
        /// Write the result to this file instead of standard output.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Do not merge identical columns of the LP.
        #[arg(long)]
        no_merge: bool,
        /// Reduce the LP using hyperarc fibers (up to 10 million type/configuration pairs).
        #[arg(long)]
        hyperarc: bool,
        /// Enable exact dominance pruning of bound terms.
        #[arg(long, conflicts_with = "no_prune")]
        prune: bool,
        /// Disable dominance pruning of bound terms.
        #[arg(long, conflicts_with = "prune")]
        no_prune: bool,
        /// Maximum estimated rational LP matrix cells for dominance pruning.
        #[arg(long)]
        prune_budget: Option<u64>,
        /// Skip the observable constraints (V->H of the columns of P).
        #[arg(long)]
        no_observable_constraints: bool,
        /// Add exact validity and sharpness certificates (the `certificates` member).
        #[arg(long)]
        certificates: bool,
        /// Omit the embedded model from JSON output (the default with `--certificates` is to
        /// embed the full model, schema 1.4). Conflicts with `--include-model`.
        #[arg(long, conflicts_with = "include_model")]
        omit_model: bool,
        /// Embed the full model in JSON output (schema 1.4, raw input preserved), even without
        /// `--certificates`. Conflicts with `--omit-model`.
        #[arg(long, conflicts_with = "omit_model")]
        include_model: bool,
        /// Vertex-enumeration backend: `auto` picks cddlib or lrslib per dual polyhedron
        /// (spec/decisions/backend-selection.md); `lrs` needs a build with the `lrs` feature.
        #[arg(long, value_enum, default_value_t = BackendArg::Auto)]
        backend: BackendArg,
        /// Redundancy removal before vertex enumeration (`full` = 1.x `redundant = TRUE`).
        #[arg(long, value_enum, default_value_t = RedundancyArg::Duplicates)]
        redundancy: RedundancyArg,
    },
    /// Re-check the certificates of a bound result exactly against its model (no LP solved).
    Verify {
        /// A bound-result JSON file with certificates (from `solve --certificates`).
        bounds: PathBuf,
        /// The .cobound model, required only when it is not embedded in the result.
        #[arg(long)]
        model: Option<PathBuf>,
        /// Output format.
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Check a model: validation, sides, Conditions 1-4, OnlyR, size (no vertex enumeration).
    Check {
        /// The .cobound model.
        file: PathBuf,
        /// Output format.
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Evaluate a bound result at data: bounds, active terms, testable implications.
    Eval {
        /// A bound-result JSON file (from `solve`).
        bounds: PathBuf,
        /// Data: CSV (observable columns, or variable columns with an optional count/prob
        /// column) or JSON (`{"probabilities": ...}`, `{"counts": ...}`, `{"rows": ...}` or
        /// `{symbol: value}`).
        #[arg(long)]
        data: PathBuf,
        /// Print exact rationals instead of numbers.
        #[arg(long)]
        exact: bool,
        /// Tolerance for snapping JSON-number probabilities to the simplex.
        #[arg(long, default_value = "1e-9")]
        prob_tol: String,
        /// Output format.
        #[arg(long, value_enum, default_value_t = Format::Json)]
        format: Format,
    },
    /// Dump the intermediates (response types, P, alpha, dual H-representations and vertices,
    /// observable H-representation).
    Matrices {
        /// The .cobound model.
        file: PathBuf,
        /// Output format: one JSON document, or CSV files in a directory (needs --out).
        #[arg(long, value_enum, default_value_t = MatrixFormat::Json)]
        format: MatrixFormat,
        /// Output file (json) or directory (csv).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Generate random bounding problems (.cobound) for differential and property testing.
    Gen {
        /// Seed of the first problem; problem i of --count uses seed + i.
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// Number of problems.
        #[arg(long, default_value_t = 1)]
        count: u64,
        /// Write `<prefix><seed>.cobound` files and `index.jsonl` here (required when
        /// --count > 1; otherwise the problem goes to standard output).
        #[arg(long)]
        out_dir: Option<PathBuf>,
        /// File name prefix.
        #[arg(long, default_value = "gen-")]
        prefix: String,
        /// Minimum number of variables.
        #[arg(long, default_value_t = 2)]
        min_vars: usize,
        /// Maximum number of variables.
        #[arg(long, default_value_t = 6)]
        max_vars: usize,
        /// Maximum number of levels per variable.
        #[arg(long, default_value_t = 4)]
        max_levels: u32,
        /// Maximum number of right-side response types before restrictions (|q|).
        #[arg(long, default_value_t = 4096)]
        max_q: u64,
        /// Maximum number of observable cells (|p|).
        #[arg(long, default_value_t = 256)]
        max_p: u64,
        /// Maximum product over all variables of the number of response functions (bounds the
        /// run time of causaloptim 1.1.0, which enumerates the left side too; ignored with
        /// --no-compat-1x).
        #[arg(long, default_value_t = 16384)]
        max_all: u64,
        /// Omit `sides` (automatic side assignment).
        #[arg(long)]
        auto_sides: bool,
        /// No monotonicity restrictions.
        #[arg(long)]
        no_monotonicity: bool,
        /// Allow constructs causaloptim 1.1.0 cannot express.
        #[arg(long)]
        no_compat_1x: bool,
        /// Restrict the query templates (ate, cde, single, pns, joint, nested, sum, factual).
        #[arg(long = "template")]
        templates: Vec<String>,
    },
    /// Covariate analysis (Jonzon et al. 2025): the covariate-marginal bound cm, the symbolic
    /// covariate-averaged bound ca over a discrete covariate, and the covariate-optimal bound
    /// co of the S-augmented model (when admissible in 2.0), with validity and sharpness
    /// audits.
    Covariates {
        /// The model: the S-augmented model (covariate placed in the DAG), or the base model
        /// without the covariate (role ancillary; needs --levels).
        file: PathBuf,
        /// The covariate's name.
        #[arg(long)]
        covariate: String,
        /// The base model (without the covariate) for a placed covariate. Default: the
        /// S-augmented model with the covariate deleted (not a latent projection).
        #[arg(long)]
        base: Option<PathBuf>,
        /// Number of levels of the covariate (required for role ancillary).
        #[arg(long)]
        levels: Option<u32>,
        /// Data over the observed variables including the covariate: CSV (variable columns
        /// with an optional count/prob column) or JSON (`{"counts": ...}` or `{"rows": ...}`).
        #[arg(long)]
        data: Option<PathBuf>,
        /// Number of exact rational draws of P_V for the audits (role placed; 0: no audit).
        #[arg(long, default_value_t = 200)]
        samples: usize,
        /// Seed of the draws.
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Print exact rationals instead of numbers (JSON).
        #[arg(long)]
        exact: bool,
        /// Output format.
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
        /// Write the analysis to this file instead of standard output.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Also write the covariate-averaged bound ca as a bound-result document (schema 1.1).
        #[arg(long)]
        average_out: Option<PathBuf>,
    },
    /// Export a bound result: LaTeX, MathML, Markdown, text, JSON, or generated R, Python,
    /// JavaScript, Stan or Julia functions.
    Export {
        /// A bound-result JSON file (from `solve`).
        bounds: PathBuf,
        /// Output format.
        #[arg(long, value_enum)]
        format: ExportFormat,
        /// Write to this file instead of standard output.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Code: base name of the generated functions (NAME_lower, NAME_upper, NAME_check, NAME);
        /// not a reserved word or a builtin used by the generated code (e.g. `c`, `Math`).
        #[arg(long, default_value = "bounds")]
        name: String,
        /// Math: probability symbol (`P`, or `Pr` for \Pr).
        #[arg(long, default_value = "P")]
        prob: String,
        /// Math: observable notation, `full` (P(X = 1 | Z = 0)) or `subscript` (p_{1|0}).
        #[arg(long, value_enum, default_value_t = NotationArg::Full)]
        notation: NotationArg,
        /// LaTeX: layout.
        #[arg(long, value_enum, default_value_t = EnvArg::Cases)]
        env: EnvArg,
        /// LaTeX/MathML: a complete document instead of a fragment.
        #[arg(long)]
        standalone: bool,
        /// Documents: MAX/MIN instead of max/min.
        #[arg(long)]
        uppercase: bool,
        /// Text: `report`, or `1x` for affine causaloptim 1.x bounds (averages require report).
        #[arg(long, value_enum, default_value_t = StyleArg::Report)]
        style: StyleArg,
        /// Text, 1x style: variable order of the 1.x graph (digit order of the 1.x parameter
        /// names), e.g. `--order Z,X,Y`; default the order of model_used.sides.
        #[arg(long, value_delimiter = ',')]
        order: Vec<String>,
        /// Markdown: bounds as LaTeX math blocks.
        #[arg(long)]
        math: bool,
        /// Remove data-specific and untagged sharpness witnesses from the exported document.
        /// Tagged generic attained witnesses and validity certificates are kept.
        #[arg(long, visible_alias = "strip-data-specific-certificates")]
        strip_data_certificates: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum ExportFormat {
    Latex,
    Mathml,
    Markdown,
    Text,
    Json,
    R,
    Python,
    Js,
    Stan,
    Julia,
}

impl From<ExportFormat> for export::Format {
    fn from(f: ExportFormat) -> export::Format {
        match f {
            ExportFormat::Latex => export::Format::Latex,
            ExportFormat::Mathml => export::Format::Mathml,
            ExportFormat::Markdown => export::Format::Markdown,
            ExportFormat::Text => export::Format::Text,
            ExportFormat::Json => export::Format::Json,
            ExportFormat::R => export::Format::R,
            ExportFormat::Python => export::Format::Python,
            ExportFormat::Js => export::Format::Js,
            ExportFormat::Stan => export::Format::Stan,
            ExportFormat::Julia => export::Format::Julia,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum NotationArg {
    Full,
    Subscript,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum EnvArg {
    Cases,
    Align,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum StyleArg {
    Report,
    #[value(name = "1x")]
    OneX,
}

/// A failure: exit status and what to print.
enum Failure {
    /// Diagnostics from the engine (exit 1).
    Rejected(Vec<Diagnostic>, Format),
    /// I/O or input format (exit 3).
    Input(String),
    /// Invalid option value (exit 2).
    Usage(String),
}

fn severity(d: &Diagnostic) -> &'static str {
    match serde_json::to_value(d.severity)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .as_deref()
    {
        Some("error") => "error",
        Some("warning") => "warning",
        _ => "info",
    }
}

fn diag_text(d: &Diagnostic) -> String {
    let mut s = format!("{}[{}]", severity(d), d.code);
    if let Some(p) = &d.path {
        s.push_str(&format!(" {p}"));
    }
    s.push_str(&format!(": {}", d.message));
    if let Some(f) = &d.fix {
        s.push_str(&format!("\n  fix: {f}"));
    }
    s
}

fn print_warnings(diags: &[Diagnostic]) {
    for d in diags {
        eprintln!("{}", diag_text(d));
    }
}

fn load_model(path: &Path, format: Format) -> Result<Model, Failure> {
    Ok(load_model_with_raw(path, format)?.0)
}

/// Load a model together with its raw JSON value (the input document verbatim, so embedding
/// the model preserves `metadata`/`layout` exactly as given).
fn load_model_with_raw(path: &Path, format: Format) -> Result<(Model, Value), Failure> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| Failure::Input(format!("cannot read {}: {e}", path.display())))?;
    let raw = serde_json::from_str::<Value>(&text).unwrap_or(Value::Null);
    let model = Model::from_json_str(&text).map_err(|e| {
        Failure::Rejected(
            e.diagnostics
                .into_iter()
                .map(Diagnostic::from_model)
                .collect(),
            format,
        )
    })?;
    Ok((model, raw))
}

/// Bound-result schema version of a result with the full model embedded (schema 1.4).
const EMBEDDED_SCHEMA_VERSION: &str = "1.4.0";

/// Generic witnesses produced by `solve --certificates` are tagged `origin: "attained"`;
/// `certify_at` witnesses are tagged `origin: "data"`. Untagged witnesses are
/// conservatively treated as data-specific.
fn is_data_specific_witness(entry: &Value) -> bool {
    if entry.get("origin").and_then(Value::as_str) != Some("attained") {
        return true;
    }
    if entry.get("data_specific").and_then(Value::as_bool) == Some(true) {
        return true;
    }
    matches!(
        entry.get("method").and_then(Value::as_str),
        Some("at_data" | "certify_at" | "data" | "at")
    )
}

/// Tag every untagged sharpness witness of a solved result as generic (`origin: "attained"`),
/// so later stripping can tell it apart from a data-specific witness. Schema-compatible:
/// sharpness items allow additional properties.
fn tag_attained_witnesses(v: &mut Value) {
    if let Some(sharpness) = v
        .get_mut("certificates")
        .and_then(|c| c.get_mut("sharpness"))
        .and_then(Value::as_array_mut)
    {
        for entry in sharpness.iter_mut() {
            if entry.get("origin").is_none() {
                if let Some(obj) = entry.as_object_mut() {
                    obj.insert("origin".into(), Value::String("attained".into()));
                }
            }
        }
    }
}

/// Remove data-specific and untagged sharpness witnesses, retaining tagged generic ones.
fn strip_data_witnesses(v: &mut Value) {
    if let Some(sharpness) = v
        .get_mut("certificates")
        .and_then(|c| c.get_mut("sharpness"))
        .and_then(Value::as_array_mut)
    {
        sharpness.retain(|entry| !is_data_specific_witness(entry));
    }
}

fn write_out(out: Option<&Path>, text: &str) -> Result<(), Failure> {
    match out {
        Some(p) => std::fs::write(p, text)
            .map_err(|e| Failure::Input(format!("cannot write {}: {e}", p.display()))),
        None => {
            print!("{text}");
            Ok(())
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn cmd_solve(
    file: &Path,
    format: Format,
    out: Option<&Path>,
    no_merge: bool,
    hyperarc: bool,
    prune: bool,
    no_prune: bool,
    no_obs: bool,
    prune_budget: Option<u64>,
    certificates: bool,
    omit_model: bool,
    include_model: bool,
    backend: BackendArg,
    redundancy: RedundancyArg,
) -> Result<(), Failure> {
    let (model, raw_model) = load_model_with_raw(file, format)?;
    let defaults = SolveOptions::default();
    let opts = SolveOptions {
        compile: CompileOptions {
            merge_columns: !no_merge,
            ..CompileOptions::default()
        },
        observable_constraints: !no_obs,
        created: None,
        redundancy: redundancy.redundancy(),
        hyperarc_max_work: hyperarc.then_some(10_000_000),
        prune: if prune {
            true
        } else if no_prune {
            false
        } else {
            defaults.prune
        },
        prune_budget: prune_budget.unwrap_or(defaults.prune_budget),
    };
    let backend = backend.backend();
    let mut s =
        solve(&model, &opts, &backend).map_err(|e| Failure::Rejected(e.diagnostics, format))?;
    print_warnings(&s.diagnostics);
    if certificates {
        co_cert::attach_certificates(&mut s, &backend).map_err(|e| {
            Failure::Rejected(vec![Diagnostic::error(CERT_FAILED, e.to_string())], format)
        })?;
    }
    let text = match format {
        Format::Json => {
            // JSON output is built as a value so the embedded model (schema 1.4) is
            // preserved verbatim, including metadata/layout from the raw input.
            let mut v = serde_json::to_value(&s.result).expect("bound result serializes");
            if certificates {
                tag_attained_witnesses(&mut v);
            }
            let embed = if omit_model {
                false
            } else if include_model {
                true
            } else {
                certificates
            };
            if embed {
                if let Some(obj) = v.as_object_mut() {
                    obj.insert("model".into(), raw_model);
                    obj.insert(
                        "schema_version".into(),
                        Value::String(EMBEDDED_SCHEMA_VERSION.into()),
                    );
                }
            }
            let mut t = serde_json::to_string_pretty(&v).expect("json");
            t.push('\n');
            t
        }
        Format::Text => text::render(&s.result),
    };
    write_out(out, &text)
}

fn cmd_verify(bounds: &Path, model_path: Option<&Path>, format: Format) -> Result<(), Failure> {
    let btext = std::fs::read_to_string(bounds)
        .map_err(|e| Failure::Input(format!("cannot read {}: {e}", bounds.display())))?;
    let b = BoundResult::from_json_str(&btext).map_err(|e| Failure::Input(e.to_string()))?;
    let model = match model_path {
        Some(path) => load_model(path, format)?,
        None => Model::from_json_value(b.model.clone().ok_or_else(|| {
            Failure::Input("bounds contain no embedded model; provide --model".into())
        })?)
        .map_err(|e| Failure::Input(format!("invalid embedded model: {e}")))?,
    };
    if b.provenance.engine_version != env!("CARGO_PKG_VERSION") {
        eprintln!("warning[W401]: result engine version {} differs from running version {}; verifying anyway", b.provenance.engine_version, env!("CARGO_PKG_VERSION"));
    }
    let lp = co_cert::lp_of_result(&model, &b).map_err(|e| {
        Failure::Rejected(vec![Diagnostic::error(CERT_FAILED, e.to_string())], format)
    })?;
    match co_cert::verify_bound_result(&b, &lp) {
        Ok(r) => {
            match format {
                Format::Json => {
                    let v = json!({"ok": true, "terms": r.terms, "validity": r.validity,
                        "sharpness": r.sharpness, "unattained": r.unattained});
                    println!("{}", serde_json::to_string_pretty(&v).expect("json"));
                }
                Format::Text => println!(
                    "Certificates verified: {} terms with validity certificates ({} checked), {} sharpness witnesses{}.",
                    r.terms,
                    r.validity,
                    r.sharpness,
                    if r.unattained > 0 {
                        format!(", {} terms attained nowhere (not certified)", r.unattained)
                    } else {
                        String::new()
                    }
                ),
            }
            Ok(())
        }
        Err(problems) => Err(Failure::Rejected(
            problems
                .into_iter()
                .map(|p| Diagnostic::error(CERT_FAILED, p))
                .collect(),
            format,
        )),
    }
}

/// Diagnostic code of a certificate failure (`C401`: a certificate could not be produced or
/// does not verify).
const CERT_FAILED: &str = "C401";

/// The relaxation report as text (card X3): the label, what was relaxed, and why.
fn relaxation_text(r: &co_model::RelaxationReport) -> String {
    use std::fmt::Write as _;
    let mut s = String::new();
    let _ = writeln!(s, "Guarantee: {}", r.summary);
    if !r.relaxed() {
        let _ = writeln!(
            s,
            "Relaxation: none (the model used is the drawn model; Conditions 1-4 hold as drawn)."
        );
    } else {
        let _ = writeln!(s, "Relaxation (model used vs model drawn):");
        if !r.enlarged_by.is_empty() {
            let _ = writeln!(
                s,
                "  outcome side enlarged by {} (smallest admissible outcome side {{{}}})",
                r.enlarged_by.join(", "),
                r.automatic_right.as_deref().unwrap_or(&[]).join(", ")
            );
        }
        for a in &r.added_confounding {
            let side = match a.side {
                co_model::Side::Left => "conditioning",
                co_model::Side::Right => "outcome",
            };
            let _ = writeln!(
                s,
                "  added confounding ({side} side): {{{}}}",
                a.members.join(", ")
            );
        }
        for d in &r.dropped_assumptions {
            let _ = writeln!(s, "  assumption not used: {}", d.statement);
        }
    }
    for it in &r.reasons {
        let _ = writeln!(
            s,
            "  reason [{}]: {}{}",
            it.code,
            it.message,
            it.theorem
                .as_deref()
                .map_or(String::new(), |t| format!(" ({t})"))
        );
    }
    for it in &r.notes {
        let _ = writeln!(
            s,
            "  note [{}]: {}{}",
            it.code,
            it.message,
            it.theorem
                .as_deref()
                .map_or(String::new(), |t| format!(" ({t})"))
        );
    }
    s
}

fn cmd_check(file: &Path, format: Format) -> Result<(), Failure> {
    let model = load_model(file, format)?;
    let c = co_lp::compile(&model, &CompileOptions::default())
        .map_err(|e| Failure::Rejected(e.diagnostics, format))?;
    let size = model.size_estimate(&c.sides.right);
    let problem = c.problem();
    let report = json!({
        "ok": true,
        "sides": c.model_used.sides,
        "side_origin": c.sides.origin,
        "model_used": c.model_used,
        "query_expanded": c.query_expanded,
        "constraints_expanded": c.constraints_expanded,
        "only_r": c.only_r,
        "sharpness_reasons": c.sharpness_reasons,
        "relaxation": c.relaxation,
        "size": {
            "estimate": size,
            "n_response_types": c.types.n_types,
            "n_columns_merged": problem.n_cols(),
            "n_observables": problem.p.n_rows(),
            "n_structural_zeros": c.structural_zeros.len(),
        },
        "diagnostics": c.diagnostics,
    });
    match format {
        Format::Json => {
            println!("{}", serde_json::to_string_pretty(&report).expect("json"));
        }
        Format::Text => {
            println!("Model OK: {}", file.display());
            println!(
                "Sides: left {{{}}}, right {{{}}} ({})",
                c.model_used.sides.left.join(", "),
                c.model_used.sides.right.join(", "),
                report["side_origin"].as_str().unwrap_or("")
            );
            if let Some(q) = &c.query_expanded {
                println!("Query (expanded): {q}");
            }
            for p in &c.only_r {
                println!(
                    "OnlyR {} term {}: {} ({})",
                    p.path,
                    p.term,
                    if p.check.holds { "holds" } else { "fails" },
                    p.expanded
                );
            }
            println!(
                "Size: {} response types ({} after merging), {} observables; estimate before pruning {}",
                c.types.n_types,
                problem.n_cols(),
                problem.p.n_rows(),
                report["size"]["estimate"]["n_response_types"]
            );
            println!("Sharpness reasons: {}", c.sharpness_reasons.join(", "));
            print!("{}", relaxation_text(&c.relaxation));
            for d in &c.diagnostics {
                println!("{}", diag_text(d));
            }
        }
    }
    Ok(())
}

fn number_scenarios(v: &Value) -> Vec<bool> {
    if v.get("counts").is_some() || v.get("rows").is_some() {
        return vec![false];
    }
    if let Some(p) = v.get("probabilities") {
        return number_scenarios(p);
    }
    match v {
        Value::Object(m) => vec![m.values().any(Value::is_number)],
        Value::Array(a) => a
            .iter()
            .map(|item| {
                item.as_object()
                    .is_some_and(|m| m.values().any(Value::is_number))
            })
            .collect(),
        _ => vec![],
    }
}

fn cli_tolerance(s: &str) -> Result<co_bounds::num::Q, Failure> {
    let tol = co_bounds::num::parse_lenient(s).map_err(Failure::Input)?;
    if tol < co_bounds::num::zero() {
        return Err(Failure::Input("prob-tol must be nonnegative".into()));
    }
    Ok(tol)
}

fn cmd_eval(
    bounds: &Path,
    data: &Path,
    exact: bool,
    format: Format,
    prob_tol: &str,
) -> Result<(), Failure> {
    let btext = std::fs::read_to_string(bounds)
        .map_err(|e| Failure::Input(format!("cannot read {}: {e}", bounds.display())))?;
    let any = AnyBoundResult::from_json_any(&btext).map_err(|e| Failure::Input(e.to_string()))?;
    let b = match any.into_affine() {
        Ok(b) => b,
        Err(avg) => return cmd_eval_average(&avg, data, exact, format, prob_tol),
    };
    let dtext = std::fs::read_to_string(data)
        .map_err(|e| Failure::Input(format!("cannot read {}: {e}", data.display())))?;
    let is_json = data
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        || dtext.trim_start().starts_with(['{', '[']);
    let mut parameters = None;
    let mut numbers = Vec::new();
    let mut dists = if is_json {
        let v: Value = serde_json::from_str(&dtext)
            .map_err(|e| Failure::Input(format!("{}: {e}", data.display())))?;
        numbers = number_scenarios(&v);
        if b.joint_domain.is_some() {
            let obj = v.get("parameters").and_then(Value::as_object).ok_or_else(|| Failure::Input("parameterized evaluation requires a JSON object with `probabilities` and `parameters`".into()))?;
            let mut values = std::collections::BTreeMap::new();
            for (name, value) in obj {
                let raw = match value { Value::String(s) => s.clone(), Value::Number(n) => n.to_string(), _ => return Err(Failure::Input(format!("parameter {name} must be a rational string or number"))) };
                let x = co_bounds::num::parse_lenient(&raw).map_err(Failure::Input)?;
                values.insert(name.clone(), x);
            }
            parameters = Some(values);
        }
        eval::distributions_from_json(&b, &v)
    } else {
        eval::distributions_from_csv(&b, &dtext)
    }
    .map_err(|e| Failure::Input(format!("{}: {e}", data.display())))?;
    let tol = cli_tolerance(prob_tol)?;
    let mut change = co_bounds::num::zero();
    for (i, p) in dists.iter_mut().enumerate() {
        if numbers.get(i).copied().unwrap_or(false) {
            change = change.max(eval::snap_probabilities(&b, p, &tol).map_err(Failure::Input)?);
        }
    }
    if change != co_bounds::num::zero() {
        eprintln!(
            "warning[W402]: probabilities rescaled to the simplex (max change {})",
            co_bounds::num::to_string(&change)
        );
    }
    let mut rows = Vec::with_capacity(dists.len());
    for p in &dists {
        rows.push(
            match &parameters {
                Some(theta) => eval::evaluate_with_parameters(&b, p, theta),
                None => eval::evaluate(&b, p),
            }
            .map_err(|e| Failure::Input(format!("{}: {e}", data.display())))?,
        );
    }
    match format {
        Format::Json => {
            let v = json!({"rows": rows.iter().map(|r| r.to_json(exact)).collect::<Vec<_>>()});
            println!("{}", serde_json::to_string_pretty(&v).expect("json"));
        }
        Format::Text => {
            for (i, r) in rows.iter().enumerate() {
                let n = |q: &co_bounds::num::Q| {
                    if exact {
                        co_bounds::num::to_string(q)
                    } else {
                        format!("{:.6}", co_bounds::num::to_f64(q))
                    }
                };
                println!(
                    "row {i}: [{}, {}]  lower term {:?}, upper term {:?}{}",
                    n(&r.lower),
                    n(&r.upper),
                    r.lower_active,
                    r.upper_active,
                    if r.valid {
                        String::new()
                    } else {
                        format!(
                            "  INVALID: observable constraints {:?}; probability errors {:?}",
                            r.violations, r.probability_violations
                        )
                    }
                );
            }
        }
    }
    Ok(())
}

/// `eval` of a bound result with covariate-averaged bounds (kind `average`, schema 1.1).
fn cmd_eval_average(
    b: &AnyBoundResult,
    data: &Path,
    exact: bool,
    format: Format,
    prob_tol: &str,
) -> Result<(), Failure> {
    let dtext = std::fs::read_to_string(data)
        .map_err(|e| Failure::Input(format!("cannot read {}: {e}", data.display())))?;
    let is_json = data
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        || dtext.trim_start().starts_with(['{', '[']);
    let mut numbers = Vec::new();
    let mut dists = if is_json {
        let v: Value = serde_json::from_str(&dtext)
            .map_err(|e| Failure::Input(format!("{}: {e}", data.display())))?;
        numbers = number_scenarios(&v);
        eval::distributions_from_json(b, &v)
    } else {
        eval::distributions_from_csv(b, &dtext)
    }
    .map_err(|e| Failure::Input(format!("{}: {e}", data.display())))?;
    let tol = cli_tolerance(prob_tol)?;
    let mut change = co_bounds::num::zero();
    for (i, p) in dists.iter_mut().enumerate() {
        if numbers.get(i).copied().unwrap_or(false) {
            change = change.max(eval::snap_probabilities(b, p, &tol).map_err(Failure::Input)?);
        }
    }
    if change != co_bounds::num::zero() {
        eprintln!(
            "warning[W402]: probabilities rescaled to the simplex (max change {})",
            co_bounds::num::to_string(&change)
        );
    }
    let mut rows = Vec::with_capacity(dists.len());
    for p in &dists {
        rows.push(
            eval::evaluate_any(b, p)
                .map_err(|e| Failure::Input(format!("{}: {e}", data.display())))?,
        );
    }
    match format {
        Format::Json => {
            let v = json!({"rows": rows.iter().map(|r| r.to_json(exact)).collect::<Vec<_>>()});
            println!("{}", serde_json::to_string_pretty(&v).expect("json"));
        }
        Format::Text => {
            let n = |q: &co_bounds::num::Q| {
                if exact {
                    co_bounds::num::to_string(q)
                } else {
                    format!("{:.6}", co_bounds::num::to_f64(q))
                }
            };
            for (i, r) in rows.iter().enumerate() {
                println!(
                    "row {i}: [{}, {}]{}",
                    n(&r.lower.value),
                    n(&r.upper.value),
                    if r.valid {
                        String::new()
                    } else {
                        format!(
                            "  INVALID: observable constraints {:?}; probability errors {:?}",
                            r.violations, r.probability_violations
                        )
                    }
                );
                if let (ValueDetail::Average(lo), ValueDetail::Average(up)) =
                    (&r.lower.detail, &r.upper.detail)
                {
                    for (l, u) in lo.iter().zip(up) {
                        println!(
                            "  stratum {}: weight {}, conditional bounds {}",
                            l.level,
                            n(&l.weight),
                            match (&l.value, &u.value) {
                                (Some(a), Some(b)) => format!("[{}, {}]", n(&a.value), n(&b.value)),
                                _ => "not evaluated (weight 0)".into(),
                            }
                        );
                    }
                }
            }
        }
    }
    Ok(())
}

fn cmd_export(
    bounds: &Path,
    format: export::Format,
    opts: &export::ExportOptions,
    strip_data_certificates: bool,
    out: Option<&Path>,
) -> Result<(), Failure> {
    let btext = std::fs::read_to_string(bounds)
        .map_err(|e| Failure::Input(format!("cannot read {}: {e}", bounds.display())))?;
    let mut b = AnyBoundResult::from_json_any(&btext).map_err(|e| Failure::Input(e.to_string()))?;
    if strip_data_certificates {
        if let Some(certificates) = &mut b.certificates {
            let mut container = json!({"certificates": certificates});
            strip_data_witnesses(&mut container);
            *certificates = container["certificates"].clone();
        }
    }
    let r = export::export_any(&b, format, opts).map_err(|e| Failure::Usage(e.to_string()))?;
    write_out(out, &r.text)
}

fn cmd_matrices(file: &Path, format: MatrixFormat, out: Option<&Path>) -> Result<(), Failure> {
    let model = load_model(file, Format::Text)?;
    let s = solve(&model, &SolveOptions::default(), &AutoBackend::default())
        .map_err(|e| Failure::Rejected(e.diagnostics, Format::Text))?;
    match format {
        MatrixFormat::Json => {
            let mut t = serde_json::to_string_pretty(&matrices::to_json(&s)).expect("json");
            t.push('\n');
            write_out(out, &t)
        }
        MatrixFormat::Csv => {
            let dir =
                out.ok_or_else(|| Failure::Input("--format csv needs --out DIRECTORY".into()))?;
            std::fs::create_dir_all(dir)
                .map_err(|e| Failure::Input(format!("cannot create {}: {e}", dir.display())))?;
            for (name, content) in matrices::to_csv(&s) {
                let p = dir.join(&name);
                std::fs::write(&p, content)
                    .map_err(|e| Failure::Input(format!("cannot write {}: {e}", p.display())))?;
            }
            Ok(())
        }
    }
}

fn cmd_gen(
    seed: u64,
    count: u64,
    out_dir: Option<&Path>,
    prefix: &str,
    opts: &co_gen::GenOptions,
) -> Result<(), Failure> {
    if !(2..=6).contains(&opts.min_vars)
        || !(opts.min_vars..=6).contains(&opts.max_vars)
        || !(2..=4).contains(&opts.max_levels)
        || !(4..=4096).contains(&opts.max_q)
        || opts.max_p < (1u128 << opts.min_vars)
        || (opts.compat_1x && opts.max_all < 4)
    {
        return Err(Failure::Input("infeasible generator options: require 2 <= min-vars <= max-vars <= 6, 2 <= max-levels <= 4, 4 <= max-q <= 4096, max-p >= 2^min-vars, and max-all >= 4 in 1.x mode".into()));
    }
    if count == 0 || seed.checked_add(count - 1).is_none() {
        return Err(Failure::Input(
            "generator count must be nonzero and its seed range must fit in u64".into(),
        ));
    }
    let generate = |s| -> Result<co_gen::Problem, Failure> {
        let p = co_gen::from_seed(s, opts);
        if p.n() < opts.min_vars
            || p.n() > opts.max_vars
            || p.n_observables() > opts.max_p
            || p.n_response_types() > opts.max_q
            || (!opts.templates.is_empty() && !opts.templates.contains(&p.template))
        {
            return Err(Failure::Input(format!(
                "seed {s}: generator could not satisfy the requested limits or templates"
            )));
        }
        Ok(p)
    };
    let Some(dir) = out_dir else {
        if count != 1 {
            return Err(Failure::Input(
                "--count > 1 needs --out-dir DIRECTORY".into(),
            ));
        }
        let p = generate(seed)?;
        let title = format!("co-gen seed {seed}");
        print!(
            "{}",
            p.to_json_string(&title, co_gen::seed_metadata(seed, &p, opts))
        );
        return Ok(());
    };
    std::fs::create_dir_all(dir)
        .map_err(|e| Failure::Input(format!("cannot create {}: {e}", dir.display())))?;
    let mut index = String::new();
    for offset in 0..count {
        let s = seed + offset;
        let p = generate(s)?;
        let name = format!("{prefix}{s}.cobound");
        let title = format!("co-gen seed {s}");
        let path = dir.join(&name);
        std::fs::write(
            &path,
            p.to_json_string(&title, co_gen::seed_metadata(s, &p, opts)),
        )
        .map_err(|e| Failure::Input(format!("cannot write {}: {e}", path.display())))?;
        index.push_str(
            &json!({
                "file": name,
                "seed": s,
                "template": p.template.name(),
                "n_vars": p.n(),
                "n_edges": p.n_edges(),
                "n_q": p.n_response_types().to_string(),
                "n_p": p.n_observables().to_string(),
                "n_constraints": p.constraints.len() + p.monotone_edges.len(),
                "query": p.query,
            })
            .to_string(),
        );
        index.push('\n');
    }
    let ip = dir.join("index.jsonl");
    std::fs::write(&ip, index)
        .map_err(|e| Failure::Input(format!("cannot write {}: {e}", ip.display())))
}

#[allow(clippy::too_many_arguments)]
fn cmd_covariates(
    file: &Path,
    covariate: &str,
    base: Option<&Path>,
    levels: Option<u32>,
    data: Option<&Path>,
    samples: usize,
    seed: u64,
    exact: bool,
    format: Format,
    out: Option<&Path>,
    average_out: Option<&Path>,
) -> Result<(), Failure> {
    let model = load_model(file, format)?;
    let base_model = match base {
        Some(p) => Some(load_model(p, format)?),
        None => None,
    };
    let joint = match data {
        None => None,
        Some(path) => {
            let dtext = std::fs::read_to_string(path)
                .map_err(|e| Failure::Input(format!("cannot read {}: {e}", path.display())))?;
            let is_json = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                || dtext.trim_start().starts_with(['{', '[']);
            let table = if is_json {
                let v: Value = serde_json::from_str(&dtext)
                    .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
                eval::count_table_from_json(&v).unwrap_or_else(|| {
                    Err("expected {\"counts\": {...}} or {\"rows\": {...}} over the observed variables".into())
                })
            } else {
                eval::count_table_from_csv(&dtext)
            }
            .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
            Some(
                co_cov::Joint::from_table(&table)
                    .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?,
            )
        }
    };
    let placed = model.id(covariate).is_some();
    if !placed && base_model.is_some() {
        return Err(Failure::Input(format!(
            "--base is for a covariate placed in the DAG, but {} has no variable {covariate}",
            file.display()
        )));
    }
    let req = co_cov::CovariateRequest {
        base: if placed {
            base_model.as_ref()
        } else {
            Some(&model)
        },
        augmented: placed.then_some(&model),
        covariate,
        levels,
        data: joint.as_ref(),
    };
    let opts = co_cov::CovariateOptions {
        samples,
        seed,
        ..co_cov::CovariateOptions::default()
    };
    let a = co_cov::covariate_bounds(&req, &opts, &CddBackend)
        .map_err(|e| Failure::Rejected(e.diagnostics(), format))?;
    print_warnings(&a.cm.diagnostics);
    if let Some(p) = average_out {
        std::fs::write(p, a.ca.to_json_pretty())
            .map_err(|e| Failure::Input(format!("cannot write {}: {e}", p.display())))?;
    }
    let text = match format {
        Format::Json => {
            let mut t = serde_json::to_string_pretty(&a.to_json(exact)).expect("json");
            t.push('\n');
            t
        }
        Format::Text => a.to_text(),
    };
    write_out(out, &text)
}

fn run(cli: Cli) -> Result<(), Failure> {
    match cli.command {
        Command::Gen {
            seed,
            count,
            out_dir,
            prefix,
            min_vars,
            max_vars,
            max_levels,
            max_q,
            max_p,
            max_all,
            auto_sides,
            no_monotonicity,
            no_compat_1x,
            templates,
        } => {
            let mut ts = Vec::new();
            for t in &templates {
                ts.push(co_gen::Template::from_name(t).ok_or_else(|| {
                    Failure::Input(format!(
                        "unknown template {t:?} (ate, cde, single, pns, joint, nested, sum, factual)"
                    ))
                })?);
            }
            let opts = co_gen::GenOptions {
                min_vars,
                max_vars,
                max_levels,
                max_q: max_q as u128,
                max_p: max_p as u128,
                max_all: max_all as u128,
                sides: if auto_sides {
                    co_gen::SidesMode::Automatic
                } else {
                    co_gen::SidesMode::Explicit
                },
                monotonicity: !no_monotonicity,
                templates: if ts.is_empty() {
                    co_gen::Template::ALL.to_vec()
                } else {
                    ts
                },
                compat_1x: !no_compat_1x,
            };
            cmd_gen(seed, count, out_dir.as_deref(), &prefix, &opts)
        }
        Command::Export {
            bounds,
            format,
            out,
            name,
            prob,
            notation,
            env,
            standalone,
            uppercase,
            style,
            order,
            math,
            strip_data_certificates,
        } => {
            let opts = export::ExportOptions {
                name,
                prob,
                notation: match notation {
                    NotationArg::Full => export::Notation::Full,
                    NotationArg::Subscript => export::Notation::Subscript,
                },
                env: match env {
                    EnvArg::Cases => export::Layout::Cases,
                    EnvArg::Align => export::Layout::Align,
                },
                standalone,
                uppercase,
                style: match style {
                    StyleArg::Report => export::TextStyle::Report,
                    StyleArg::OneX => export::TextStyle::Causaloptim1x,
                },
                order,
                math,
            };
            cmd_export(
                &bounds,
                format.into(),
                &opts,
                strip_data_certificates,
                out.as_deref(),
            )
        }
        Command::Solve {
            file,
            format,
            out,
            no_merge,
            hyperarc,
            prune,
            no_prune,
            no_observable_constraints,
            prune_budget,
            certificates,
            omit_model,
            include_model,
            backend,
            redundancy,
        } => cmd_solve(
            &file,
            format,
            out.as_deref(),
            no_merge,
            hyperarc,
            prune,
            no_prune,
            no_observable_constraints,
            prune_budget,
            certificates,
            omit_model,
            include_model,
            backend,
            redundancy,
        ),
        Command::Verify {
            bounds,
            model,
            format,
        } => cmd_verify(&bounds, model.as_deref(), format),
        Command::Check { file, format } => cmd_check(&file, format),
        Command::Eval {
            bounds,
            data,
            exact,
            prob_tol,
            format,
        } => cmd_eval(&bounds, &data, exact, format, &prob_tol),
        Command::Matrices { file, format, out } => cmd_matrices(&file, format, out.as_deref()),
        Command::Covariates {
            file,
            covariate,
            base,
            levels,
            data,
            samples,
            seed,
            exact,
            format,
            out,
            average_out,
        } => cmd_covariates(
            &file,
            &covariate,
            base.as_deref(),
            levels,
            data.as_deref(),
            samples,
            seed,
            exact,
            format,
            out.as_deref(),
            average_out.as_deref(),
        ),
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Rejected(diags, format)) => {
            match format {
                Format::Json => {
                    let v = json!({"ok": false, "diagnostics": diags});
                    println!("{}", serde_json::to_string_pretty(&v).expect("json"));
                }
                Format::Text => {
                    for d in &diags {
                        eprintln!("{}", diag_text(d));
                    }
                }
            }
            ExitCode::from(1)
        }
        Err(Failure::Input(msg)) => {
            eprintln!("error: {msg}");
            ExitCode::from(3)
        }
        Err(Failure::Usage(msg)) => {
            eprintln!("error: {msg}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn version_flag_reports_package_version() {
        let err = Cli::command()
            .try_get_matches_from(["causaloptim2", "--version"])
            .unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::DisplayVersion);
        assert_eq!(err.to_string().trim(), "causaloptim2 0.1.0");
    }

    #[test]
    fn command_definition_is_consistent() {
        Cli::command().debug_assert();
    }
}
