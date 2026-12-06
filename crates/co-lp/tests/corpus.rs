//! Corpus tests (card E4 acceptance), against the golden corpus extracted from causaloptim
//! 1.1.0 (`corpus/cases/*.expected.json`, card F3):
//!
//! * for every non-error case with a `.cobound` file, the unmerged `P` equals 1.x `R` (without
//!   its normalisation row) and α equals 1.x `c0` **exactly**, rows matched by observable
//!   symbol and columns by the 1.x `q` name;
//! * the two 1.x path-completion failures (`iv_med_implicit`, `med_xleft_implicit`) compile,
//!   and give the same `P` and α as their explicitly nested equivalents;
//! * `OnlyR` agrees with the 1.x linearity verdict, except where it accepts strictly more
//!   (exactly those two cases);
//! * construction time is at most 1/5 of 1.x `create_causalmodel + create_linearcausalproblem`
//!   (`bench/baseline-1.1.0.json`).
//!
//! `CO_LP_UPDATE_REPORT=1 cargo test -p co-lp --release --test corpus` rewrites
//! `spec/reports/co-lp-corpus.md` (parity, `OnlyR` verdicts and the timing table).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use co_lp::{compile, CompileOptions, Compiled};
use co_model::Model;
use co_query::Rational;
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
}

fn load_cases() -> Vec<Case> {
    let dir = repo_root().join("corpus/cases");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("corpus/cases exists")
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
            let model = expected["model"]["cobound"]
                .as_str()
                .map(|f| Model::from_path(dir.join(f)).unwrap_or_else(|e| panic!("{id}: {e:?}")));
            Case {
                id,
                status,
                expected,
                model,
            }
        })
        .collect()
}

fn q(s: &Value) -> Rational {
    s.as_str().unwrap().parse().unwrap()
}

fn opts_unmerged() -> CompileOptions {
    CompileOptions {
        merge_columns: false,
        ..CompileOptions::default()
    }
}

/// Column index of every 1.x `q` name.
fn columns_by_name(c: &Compiled) -> HashMap<String, usize> {
    let mut m = HashMap::new();
    for t in 0..c.types.n_types {
        let prev = m.insert(c.name_1x(t), t);
        assert!(prev.is_none(), "duplicate 1.x name {}", c.name_1x(t));
    }
    m
}

/// Compare the unmerged P with 1.x `R` (minus the normalisation row). Returns a description of
/// the first difference.
fn compare_p(c: &Compiled, exp: &Value, r_key: &str) -> Result<(), String> {
    let p = &c.full.p;
    let symbols: Vec<String> = exp["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["symbol"].as_str().unwrap().to_string())
        .collect();
    let names: Vec<String> = exp["q_variables"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["name"].as_str().unwrap().to_string())
        .collect();
    let r_rows: Vec<&Value> = match r_key {
        "R" => exp["R"].as_array().unwrap().iter().collect(),
        _ => exp["R_matrix"]["rows"].as_array().unwrap().iter().collect(),
    };
    if r_rows.len() != symbols.len() + 1 {
        return Err(format!(
            "1.x R has {} rows for {} parameters",
            r_rows.len(),
            symbols.len()
        ));
    }
    let my_rows: HashMap<&str, usize> = p
        .rows
        .iter()
        .enumerate()
        .map(|(i, o)| (o.symbol.as_str(), i))
        .collect();
    if p.n_rows() != symbols.len() {
        return Err(format!("{} rows, 1.x has {}", p.n_rows(), symbols.len()));
    }
    let cols = columns_by_name(c);
    if cols.len() != names.len() {
        return Err(format!("{} columns, 1.x has {}", cols.len(), names.len()));
    }
    for (i, sym) in symbols.iter().enumerate() {
        let Some(&mi) = my_rows.get(sym.as_str()) else {
            return Err(format!("row {sym} missing"));
        };
        let row = r_rows[i + 1].as_array().unwrap();
        for (j, name) in names.iter().enumerate() {
            let Some(&mj) = cols.get(name) else {
                return Err(format!("column {name} missing"));
            };
            let want = row[j].as_str().unwrap();
            let got = p.get(mi, mj).to_string();
            if want != got {
                return Err(format!("P[{sym}, {name}] = {got}, 1.x has {want}"));
            }
        }
    }
    Ok(())
}

/// Compare α with 1.x `c0` (columns named by `exp_names`'s `q_variables`).
fn compare_alpha(c: &Compiled, exp_names: &Value, c0: &Value) -> Result<(), String> {
    let alpha = &c.full.objective.as_ref().ok_or("no objective")?.alpha;
    let names: Vec<&str> = exp_names["q_variables"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["name"].as_str().unwrap())
        .collect();
    let c0 = c0.as_array().unwrap();
    let cols = columns_by_name(c);
    if cols.len() != names.len() {
        return Err(format!("{} columns, 1.x has {}", cols.len(), names.len()));
    }
    for (j, name) in names.iter().enumerate() {
        let mj = *cols.get(*name).ok_or(format!("column {name} missing"))?;
        let want = q(&c0[j]);
        if alpha[mj] != want {
            return Err(format!("alpha[{name}] = {}, 1.x c0 = {want}", alpha[mj]));
        }
    }
    Ok(())
}

/// Median time of `compile` in seconds (each sample averages enough runs to take ~20 ms).
fn time_compile(m: &Model) -> f64 {
    let opts = CompileOptions::default();
    let once = || {
        let _ = compile(m, &opts);
    };
    once();
    let t0 = Instant::now();
    once();
    let single = t0.elapsed().as_secs_f64().max(1e-7);
    let reps = ((0.02 / single).ceil() as usize).clamp(1, 10_000);
    let mut samples: Vec<f64> = (0..5)
        .map(|_| {
            let t = Instant::now();
            for _ in 0..reps {
                once();
            }
            t.elapsed().as_secs_f64() / reps as f64
        })
        .collect();
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    samples[2]
}

/// Explicitly nested equivalent of each 1.x path-completion failure.
const IMPLICIT: [(&str, &str); 2] = [
    ("iv_med_implicit", "iv_med_explicit"),
    ("med_xleft_implicit", "med_xleft_explicit"),
];
/// Cases 1.x rejects because the objective is genuinely not linear.
const NONLINEAR: [&str; 2] = ["iv_treated_nonlinear", "iv_contaminated"];

#[test]
fn corpus_parity_only_r_and_timing() {
    let cases = load_cases();
    assert!(cases.len() >= 38, "corpus has {} cases", cases.len());
    let by_id: BTreeMap<&str, &Case> = cases.iter().map(|c| (c.id.as_str(), c)).collect();
    let bench: Value = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("bench/baseline-1.1.0.json")).unwrap(),
    )
    .unwrap();
    let mut failures = Vec::new();
    let mut table = String::new();
    let mut n_checked = 0;
    for case in &cases {
        // E6 cases use triage-specific references and have no F3 timing baseline;
        // the E5 harness checks these separately.
        if !case.expected["differential"].is_null() {
            continue;
        }
        let id = case.id.as_str();
        let Some(model) = &case.model else {
            writeln!(
                table,
                "| `{id}` | {} | no `.cobound` ({}) | | | | | | |",
                case.status,
                case.expected["model"]["cobound_note"]
                    .as_str()
                    .unwrap_or("not expressible")
                    .split('.')
                    .next()
                    .unwrap_or("")
            )
            .unwrap();
            continue;
        };
        let onex_linear = case.status == "ok";
        let res = compile(model, &opts_unmerged());
        let mut p_ok = "—".to_string();
        let mut a_ok = "—".to_string();
        let mut verdict_note = String::new();
        let only_r = match &res {
            Ok(c) => {
                n_checked += 1;
                let (p_res, a_res) = if onex_linear {
                    (
                        compare_p(c, &case.expected, "R"),
                        compare_alpha(c, &case.expected, &case.expected["c0"]),
                    )
                } else if let Some((_, ex)) = IMPLICIT.iter().find(|(i, _)| *i == id) {
                    let exp = &by_id[ex].expected;
                    (compare_p(c, exp, "R"), compare_alpha(c, exp, &exp["c0"]))
                } else {
                    (
                        Err("unexpected success".into()),
                        Err("unexpected success".into()),
                    )
                };
                for (what, r, slot) in [("P", p_res, &mut p_ok), ("alpha", a_res, &mut a_ok)] {
                    match r {
                        Ok(()) => *slot = "equal".into(),
                        Err(e) => {
                            *slot = format!("**differs**: {e}");
                            failures.push(format!("{id}: {what}: {e}"));
                        }
                    }
                }
                // the merged problem has the same objective values on the merged columns
                let cm = compile(model, &CompileOptions::default()).unwrap();
                assert_eq!(cm.full, c.full, "{id}: merging changed the full problem");
                true
            }
            Err(e) => {
                if !NONLINEAR.contains(&id) {
                    failures.push(format!("{id}: compile failed: {e}"));
                } else {
                    let d = e
                        .diagnostics
                        .iter()
                        .find(|d| d.code == "Q120")
                        .expect("Q120 diagnostic");
                    verdict_note = d.message.clone();
                }
                false
            }
        };
        let verdict = match (onex_linear, only_r) {
            (true, true) => "both linear".to_string(),
            (false, false) => format!("both reject; Q120: {verdict_note}"),
            (false, true) => {
                if IMPLICIT.iter().any(|(i, _)| *i == id) {
                    "**OnlyR accepts, 1.x rejects** (path completion, see path-completion.md)"
                        .to_string()
                } else {
                    failures.push(format!("{id}: OnlyR accepts a case 1.x rejects"));
                    "OnlyR accepts, 1.x rejects (UNEXPECTED)".to_string()
                }
            }
            (true, false) => {
                failures.push(format!("{id}: OnlyR rejects a case 1.x accepts"));
                "OnlyR rejects, 1.x accepts (UNEXPECTED)".to_string()
            }
        };
        // timing (the X1 observation-regime cases, whose reference data come from the 1.x
        // engine on an observation map built in R, have no 1.x baseline)
        let b = &bench["cases"][id];
        let x1_case = case.expected["reference"].is_string();
        let onex = b["create_causalmodel_s"].as_f64().unwrap_or(f64::NAN)
            + b["create_linearcausalproblem_s"]
                .as_f64()
                .unwrap_or(f64::NAN);
        let ours = time_compile(model);
        let ratio = ours / onex;
        if !x1_case && (ratio.is_nan() || ratio > 0.2) {
            failures.push(format!(
                "{id}: construction {ours:.6} s vs 1.x {onex:.3} s (ratio {ratio:.4} > 1/5)"
            ));
        }
        let (rows, cols) = match &res {
            Ok(c) => (c.full.p.n_rows().to_string(), c.full.n_cols().to_string()),
            Err(_) => ("—".into(), "—".into()),
        };
        let merged_cols = compile(model, &CompileOptions::default())
            .map(|c| c.problem().n_cols().to_string())
            .unwrap_or_else(|_| "—".into());
        writeln!(
            table,
            "| `{id}` | {} | {rows} × {cols} ({merged_cols}) | {p_ok} | {a_ok} | {verdict} | {:.0} | {:.3} | {:.5} |",
            case.status,
            onex * 1000.0,
            ours * 1000.0,
            ratio
        )
        .unwrap();
    }
    assert!(n_checked >= 34, "only {n_checked} cases compiled");

    if std::env::var_os("CO_LP_UPDATE_REPORT").is_some() {
        let mut report = String::new();
        report.push_str(REPORT_HEAD);
        report.push_str(
            "| case | 1.x status | P rows × columns (merged) | P vs 1.x `R` | α vs 1.x `c0` | OnlyR vs 1.x linearity | 1.x model+LP (ms) | co-lp compile (ms) | ratio |\n|---|---|---|---|---|---|---:|---:|---:|\n",
        );
        report.push_str(&table);
        report.push_str(REPORT_TAIL);
        std::fs::write(repo_root().join("spec/reports/co-lp-corpus.md"), report).unwrap();
    }
    assert!(
        failures.is_empty(),
        "corpus failures:\n{}",
        failures.join("\n")
    );
}

const REPORT_HEAD: &str = "# co-lp: corpus parity, OnlyR verdicts and construction time (card E4)

Generated by `CO_LP_UPDATE_REPORT=1 cargo test -p co-lp --release --test corpus` from the golden corpus
(`corpus/cases`, causaloptim 1.1.0) and the timing baseline `bench/baseline-1.1.0.json`. Do not edit by hand.

* **P vs 1.x `R`**: the unmerged `P` of co-lp equals the 1.x `R` matrix without its normalisation row, exactly,
  with rows matched by observable symbol (`spec/observable-naming.md`) and columns by the 1.x `q` name
  (`Compiled::name_1x`). For the two path-completion cases the reference is the explicitly nested case
  (`iv_med_explicit`, `med_xleft_explicit`; same graph).
* **α vs 1.x `c0`**: α of the query equals 1.x `c0` exactly (same matching). For the two path-completion cases
  the reference is the `c0` of the explicitly nested case.
* **OnlyR vs 1.x linearity**: the exact `OnlyR` decision of co-lp (extension A1) against the 1.x verdict
  (`check_linear_objective`, i.e. the case status). The only disagreements are the two path-completion cases,
  where OnlyR accepts strictly more; see `spec/reports/path-completion.md`.
* **Time**: 1.x = `create_causalmodel_s + create_linearcausalproblem_s` (median of 5, R 4.5.3); co-lp = one
  `compile()` call from the loaded model (parse and resolve the query and constraints, side checks, response
  types, OnlyR, `P`, α, `B`/`d`, column merging), median of 5 samples, release build, same machine. The
  acceptance bound is ratio ≤ 0.2. Column counts in parentheses are after column merging.

";

const REPORT_TAIL: &str = "
`interventional_direct` and `meas_error_outcome` have no corpus `.cobound` file (the 1.x models have latent
response variables / a latent outcome; the corpus is extracted from 1.x, which has no observation regimes), so
they are not compiled here. co-bounds runs them from fixtures that declare those variables and observe only
the others (the `marginal` observation regime of card X1).

The four observation-regime cases of card X1 (`iv_bivariate`, `iv_experimental_arm`, `iv_missing_cell`,
`iv_missing_x1_z1`) have no 1.x input syntax. Their `R` is the observation map built in R by
`corpus/tools/extract_x1.R` (table cells as sums of joint rows within a stratum, arm cells as the 1.x `c0` of
`p{O(V = v) = o}`); `P` and α are compared with it exactly as above. They have no 1.x timing baseline (ratio
NaN, not checked). The two outcome-dependent-sampling cases (`ods_*`, `selection` regime) are 1.x test-suite
models and are compared with 1.x directly.
";
