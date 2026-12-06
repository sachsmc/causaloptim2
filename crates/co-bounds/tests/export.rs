//! Exporters (card B1): generated code executed in its language, LaTeX compiled, MathML parsed,
//! golden snapshots (Stan is not installed; `CO_STANC=/path/to/stanc` also type-checks them).
//!
//! * `generated_code_matches_exact_evaluation`: for 10 corpus cases the R, Python (NumPy),
//!   JavaScript and Julia code, run by `Rscript`, `python3`, `node` and `julia`, equals the exact
//!   rational evaluation of the bounds at every stored sample point to 1e-12, and the generated
//!   `_check` agrees with the exact testable implications.
//! * `text_1x_works_with_causaloptim_interpret_bounds`: the 1.x text style through 1.x
//!   `interpret_bounds()`.
//! * `latex_compiles_with_pdflatex`, `mathml_is_well_formed`, `golden_snapshots`.
//!
//! Interpreters: `CO_RSCRIPT` (default `Rscript`), `CO_PYTHON` (default `<repo>/.venv/bin/python`,
//! then `python3`; needs NumPy), `CO_NODE` (default the newest `~/.nvm/versions/node/*/bin/node`,
//! then `node`), `CO_JULIA` (default `julia`), `CO_PDFLATEX` (default `pdflatex`). A missing
//! interpreter skips that language with a message, unless `CO_EXPORT_REQUIRE_TOOLS=1`.
//! `UPDATE_GOLDEN=1` rewrites the golden files.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use co_bounds::export::{export, export_any, ExportOptions, Format, Layout, Notation, TextStyle};
use co_bounds::num::{self, Q};
use co_bounds::{solve, BoundResult, CddBackend, SolveOptions};
use co_model::Model;
use serde_json::Value;

#[test]
fn average_exports_and_executes_empty_stratum() {
    let json = std::fs::read_to_string(
        repo_root().join("spec/examples/balke-pearl-covariate-average.bound.json"),
    )
    .unwrap();
    let b = co_bounds::AnyBoundResult::from_json_any(&json).unwrap();
    let dir = work_dir("export_average");
    let mut p = BTreeMap::new();
    let mut csv = b.observables.symbols().collect::<Vec<_>>().join(",");
    csv.push('\n');
    let mut values = Vec::new();
    for (s, o) in &b.observables.0 {
        if o.given.get("S") == Some(&0) {
            values.push("NaN".to_string());
        } else {
            let q = if s == "p_S_0" {
                Q::from_integer(0.into())
            } else if s == "p_S_1" {
                Q::from_integer(1.into())
            } else {
                Q::new(1.into(), 4.into())
            };
            values.push(num::to_f64(&q).to_string());
            p.insert(s.clone(), q);
        }
    }
    csv.push_str(&values.join(","));
    csv.push('\n');
    let p2: BTreeMap<String, Q> = b
        .observables
        .symbols()
        .map(|s| {
            (
                s.to_string(),
                if s == "p_S_0" || s == "p_S_1" {
                    Q::new(1.into(), 2.into())
                } else {
                    Q::new(1.into(), 4.into())
                },
            )
        })
        .collect();
    csv.push_str(
        &b.observables
            .symbols()
            .map(|s| num::to_f64(&p2[s]).to_string())
            .collect::<Vec<_>>()
            .join(","),
    );
    csv.push('\n');
    std::fs::write(dir.join("bounds.csv"), csv).unwrap();
    let exact = [
        co_bounds::eval::evaluate_any(&b, &p).unwrap(),
        co_bounds::eval::evaluate_any(&b, &p2).unwrap(),
    ];
    for f in Format::ALL {
        let e = export_any(&b, f, &ExportOptions::default()).unwrap();
        assert!(!e.text.contains("91827364"), "{f}: placeholder escaped");
        let path = manifest().join(format!("tests/golden/export/average.{}", f.extension()));
        let got = e.text.replace(
            &format!("exported by causaloptim2 {}", env!("CARGO_PKG_VERSION")),
            "exported by causaloptim2 VERSION",
        );
        if std::env::var("UPDATE_GOLDEN").is_ok_and(|v| v == "1") {
            std::fs::write(&path, &got).unwrap();
        } else {
            assert_eq!(std::fs::read_to_string(path).unwrap(), got, "{f}");
        }
        std::fs::write(dir.join(e.filename), e.text).unwrap();
    }
    let entries = p
        .iter()
        .map(|(k, v)| (k, num::to_f64(v)))
        .collect::<Vec<_>>();
    let json_p = serde_json::to_string(
        &entries
            .iter()
            .map(|(k, v)| (k.as_str(), *v))
            .collect::<BTreeMap<_, _>>(),
    )
    .unwrap();
    let lo = num::to_f64(&exact[0].lower.value);
    let up = num::to_f64(&exact[0].upper.value);
    if let Some(py) = python() {
        let script = format!("import importlib.util,json,numpy as np; s=importlib.util.spec_from_file_location('b',r'{}/bounds.py'); m=importlib.util.module_from_spec(s); s.loader.exec_module(m); p=json.loads({:?}); r=m.bounds(p); assert abs(r['lower']-({lo}))<1e-12 and abs(r['upper']-({up}))<1e-12 and r['valid']", dir.display(), json_p);
        run_ok(
            Command::new(py).args(["-c", &script]),
            "python omitted columns",
        );
    }
    if let Some(js) = node() {
        let script = format!("const m=require({:?}); const p={json_p}; for (const r of [m.bounds(p),m.bounds([p])[0],m.bounds(Object.fromEntries(Object.entries(p).map(([k,v])=>[k,[v]])))]) {{ let l=Array.isArray(r.lower)?r.lower[0]:r.lower, u=Array.isArray(r.upper)?r.upper[0]:r.upper, v=Array.isArray(r.valid)?r.valid[0]:r.valid; if(!Number.isFinite(l) || !Number.isFinite(u) || Math.abs(l-({lo}))>1e-12 || Math.abs(u-({up}))>1e-12 || !v) throw Error(JSON.stringify(r)); }}", dir.join("bounds.js").to_str().unwrap());
        run_ok(Command::new(js).args(["-e", &script]), "js omitted columns");
    }
    if let Some(r) = tool("CO_RSCRIPT", vec!["Rscript".into()], &["--version"]) {
        let items = entries
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(",");
        let script = format!("source({:?}); p=list({items}); r=bounds(p); stopifnot(abs(r$lower-({lo}))<1e-12, abs(r$upper-({up}))<1e-12, r$valid)", dir.join("bounds.R").to_str().unwrap());
        run_ok(Command::new(r).args(["-e", &script]), "R omitted columns");
    }
    if let Some(j) = julia() {
        let items = entries
            .iter()
            .map(|(k, v)| format!("\"{k}\" => {v}"))
            .collect::<Vec<_>>()
            .join(",");
        let script = format!("include({:?}); p=Dict({items}); r=bounds(p); @assert abs(r.lower-({lo}))<1e-12 && abs(r.upper-({up}))<1e-12 && r.valid", dir.join("bounds.jl").to_str().unwrap());
        run_ok(
            Command::new(j).args(["--startup-file=no", "-e", &script]),
            "Julia omitted columns",
        );
    }
    let b_affine =
        BoundResult::from_json_str(include_str!("data/export/iv_ate.bounds.json")).unwrap();
    for f in Format::ALL {
        assert_eq!(
            export_any(&b_affine.to_any(), f, &ExportOptions::default()).unwrap(),
            export(&b_affine, f, &ExportOptions::default()).unwrap()
        );
    }
    let one_x = ExportOptions {
        style: TextStyle::Causaloptim1x,
        ..ExportOptions::default()
    };
    let err = export_any(&b, Format::Text, &one_x)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("cannot represent averaged bounds") && err.contains("--style report"),
        "{err}"
    );
    assert_eq!(
        export_any(&b_affine.to_any(), Format::Text, &one_x).unwrap(),
        export(&b_affine, Format::Text, &one_x).unwrap()
    );
    // The text style option must not block other export formats.
    assert!(export_any(&b, Format::Json, &one_x).is_ok());
    let html = dir.join("standalone.html");
    std::fs::write(
        &html,
        export_any(
            &b,
            Format::Mathml,
            &ExportOptions {
                standalone: true,
                ..ExportOptions::default()
            },
        )
        .unwrap()
        .text,
    )
    .unwrap();
    if let Some(py) = tool("CO_PYTHON3", vec!["python3".into()], &["--version"]) {
        run_ok(
            Command::new(py)
                .arg(manifest().join("tests/codegen/check_xml.py"))
                .arg(&html),
            "average MathML",
        );
    }
    if let Some(pdflatex) = tool("CO_PDFLATEX", vec!["pdflatex".into()], &["--version"]) {
        let tex = dir.join("standalone.tex");
        std::fs::write(
            &tex,
            export_any(
                &b,
                Format::Latex,
                &ExportOptions {
                    standalone: true,
                    ..ExportOptions::default()
                },
            )
            .unwrap()
            .text,
        )
        .unwrap();
        run_ok(
            Command::new(pdflatex)
                .args(["-interaction=nonstopmode", "-halt-on-error"])
                .arg(format!("-output-directory={}", dir.display()))
                .arg(tex),
            "average LaTeX",
        );
    }
    if let Ok(stanc) = std::env::var("CO_STANC") {
        run_ok(
            Command::new(stanc)
                .args(["--warn-pedantic", "--o", "/dev/null"])
                .arg(dir.join("bounds.stan")),
            "average Stan",
        );
    }
    for (ext, driver, prog) in [
        (
            "R",
            "driver.R",
            tool("CO_RSCRIPT", vec!["Rscript".into()], &["--version"]),
        ),
        ("py", "driver.py", python()),
        ("js", "driver.js", node()),
        ("jl", "driver.jl", julia()),
    ] {
        let Some(prog) = prog else {
            missing(ext);
            continue;
        };
        let mut cmd = Command::new(prog);
        if ext == "jl" {
            cmd.arg("--startup-file=no");
        }
        run_ok(
            cmd.arg(manifest().join("tests/codegen").join(driver))
                .arg(&dir)
                .arg("bounds"),
            ext,
        );
        let out = std::fs::read_to_string(dir.join(format!("bounds.{ext}.out"))).unwrap();
        let rows: Vec<_> = out.lines().collect();
        assert_eq!(rows.len(), exact.len());
        for (row, exact) in rows.iter().zip(&exact) {
            let row: Vec<_> = row.split(',').collect();
            assert!(
                (row[0].parse::<f64>().unwrap() - num::to_f64(&exact.lower.value)).abs() < 1e-12,
                "{ext}: {out}"
            );
            assert!(
                (row[1].parse::<f64>().unwrap() - num::to_f64(&exact.upper.value)).abs() < 1e-12,
                "{ext}: {out}"
            );
            assert_eq!(row[2] == "1", exact.valid, "{ext}: {out}");
        }
    }
}

/// The 10 corpus cases: binary and ternary variables, 1–112 terms, conditional and joint
/// observables, constraints, testable implications with and without equalities.
const CASES: [&str; 10] = [
    "iv_ate",
    "iv_z4",
    "iv_y3_true",
    "mr_ternary_iv",
    "med_nde",
    "iv_med_explicit",
    "ods_iv",
    "iv_monotone",
    "confounded_x3_2v1",
    "unconfounded_xy",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn work_dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Case {
    id: String,
    result: BoundResult,
    /// Points (symbol → exact value) from `sample_points` and `extra_points`.
    points: Vec<BTreeMap<String, Q>>,
    expected: Value,
}

fn load(id: &str) -> Case {
    let dir = repo_root().join("corpus/cases");
    let expected: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(format!("{id}.expected.json"))).unwrap(),
    )
    .unwrap();
    let model = Model::from_path(dir.join(format!("{id}.cobound"))).unwrap();
    let s = solve(&model, &SolveOptions::default(), &CddBackend).unwrap();
    let params: Vec<String> = expected["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["symbol"].as_str().unwrap().to_string())
        .collect();
    let pts = expected["sample_points"].as_array().unwrap().iter().chain(
        expected["extra_points"]
            .as_array()
            .map_or(&[][..], |v| v.as_slice())
            .iter(),
    );
    let mut points: Vec<BTreeMap<String, Q>> = pts
        .map(|pt| {
            params
                .iter()
                .cloned()
                .zip(
                    pt["p"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| num::parse_canonical(v.as_str().unwrap()).unwrap()),
                )
                .collect()
        })
        .collect();
    points.extend(synthetic_points(&s.result, 10));
    Case {
        id: id.to_string(),
        result: s.result,
        points,
        expected,
    }
}

/// `n` pseudo-random distributions that ignore the model (so many violate its testable
/// implications): exact rationals, normalised within each conditioning cell.
fn synthetic_points(r: &BoundResult, n: usize) -> Vec<BTreeMap<String, Q>> {
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % 997 + 1
    };
    let mut groups: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for (s, o) in &r.observables.0 {
        groups
            .entry(format!("{:?} {:?}", o.given, o.intervention))
            .or_default()
            .push(s.as_str());
    }
    (0..n)
        .map(|_| {
            let mut p = BTreeMap::new();
            for syms in groups.values() {
                let w: Vec<u64> = syms.iter().map(|_| next() * next()).collect();
                let total: u64 = w.iter().sum();
                for (s, wi) in syms.iter().zip(w) {
                    p.insert(
                        s.to_string(),
                        Q::new((wi as i64).into(), (total as i64).into()),
                    );
                }
            }
            p
        })
        .collect()
}

/// Exact (lower, upper, testable implications hold) at every point.
fn exact(c: &Case) -> Vec<(Q, Q, bool)> {
    c.points
        .iter()
        .map(|p| {
            let get = |s: &str| p.get(s).cloned();
            let lo = c.result.lower.eval(&get).unwrap().value;
            let up = c.result.upper.eval(&get).unwrap().value;
            let ok = c
                .result
                .observable_constraints
                .iter()
                .all(|k| k.holds(&get).unwrap());
            (lo, up, ok)
        })
        .collect()
}

/// The points as CSV with the given column names, one column per observable of the result.
fn points_csv(c: &Case, rename: &dyn Fn(&str) -> String) -> String {
    let syms: Vec<&str> = c.result.observables.symbols().collect();
    let mut s = syms.iter().map(|x| rename(x)).collect::<Vec<_>>().join(",");
    s.push('\n');
    for p in &c.points {
        let row: Vec<String> = syms
            .iter()
            .map(|x| {
                let q = p
                    .get(*x)
                    .unwrap_or_else(|| panic!("{}: no sample value for {x}", c.id));
                format!("{:?}", num::to_f64(q))
            })
            .collect();
        s.push_str(&row.join(","));
        s.push('\n');
    }
    s
}

fn require_tools() -> bool {
    std::env::var("CO_EXPORT_REQUIRE_TOOLS").is_ok_and(|v| v == "1")
}

/// Runs `prog --version`-like probe; true if it starts.
fn runs(prog: &Path, args: &[&str]) -> bool {
    match Command::new(prog).args(args).output() {
        Ok(o) => {
            if !o.status.success() {
                eprintln!(
                    "probe {} failed: {}",
                    prog.display(),
                    String::from_utf8_lossy(&o.stderr)
                );
            }
            o.status.success()
        }
        Err(e) => {
            eprintln!("probe {} failed: {e}", prog.display());
            false
        }
    }
}

fn tool(env: &str, candidates: Vec<PathBuf>, probe: &[&str]) -> Option<PathBuf> {
    if let Ok(p) = std::env::var(env) {
        return Some(PathBuf::from(p));
    }
    // twice: launchers such as juliaup occasionally fail on a first call
    candidates
        .into_iter()
        .find(|c| runs(c, probe) || runs(c, probe))
}

fn julia() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = vec!["julia".into()];
    if let Some(home) = std::env::var_os("HOME") {
        c.push(Path::new(&home).join(".juliaup/bin/julia"));
    }
    tool("CO_JULIA", c, &["--version"])
}

fn python() -> Option<PathBuf> {
    tool(
        "CO_PYTHON",
        vec![repo_root().join(".venv/bin/python"), "python3".into()],
        &["-c", "import numpy"],
    )
}

fn node() -> Option<PathBuf> {
    let mut c = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        let nvm = Path::new(&home).join(".nvm/versions/node");
        if let Ok(rd) = std::fs::read_dir(&nvm) {
            let mut v: Vec<(Vec<u64>, PathBuf)> = rd
                .filter_map(|e| e.ok())
                .filter_map(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    let ver: Vec<u64> = n
                        .trim_start_matches('v')
                        .split('.')
                        .filter_map(|x| x.parse().ok())
                        .collect();
                    (!ver.is_empty()).then(|| (ver, e.path().join("bin/node")))
                })
                .collect();
            v.sort();
            c.extend(v.into_iter().rev().map(|(_, p)| p));
        }
    }
    c.push("node".into());
    tool("CO_NODE", c, &["--version"])
}

fn version(prog: &Path, arg: &str) -> String {
    Command::new(prog)
        .arg(arg)
        .output()
        .map(|o| {
            let s = String::from_utf8_lossy(&o.stdout).to_string()
                + &String::from_utf8_lossy(&o.stderr);
            s.lines().next().unwrap_or("").trim().to_string()
        })
        .unwrap_or_default()
}

fn missing(what: &str) {
    if require_tools() {
        panic!("{what} not found and CO_EXPORT_REQUIRE_TOOLS=1");
    }
    eprintln!("SKIPPED: {what} not found (set CO_EXPORT_REQUIRE_TOOLS=1 to fail instead)");
}

fn run_ok(cmd: &mut Command, what: &str) {
    let out = cmd.output().unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(
        out.status.success(),
        "{what} failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Parse a driver output (`lower,upper[,valid]` per row) and compare with the exact values.
fn compare(c: &Case, out: &Path, lang: &str, with_valid: bool, ex: &[(Q, Q, bool)]) -> f64 {
    let text = std::fs::read_to_string(out).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    let rows: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(rows.len(), ex.len(), "{lang} {}: row count", c.id);
    let mut worst = 0f64;
    for (i, (row, (lo, up, ok))) in rows.iter().zip(ex).enumerate() {
        let f: Vec<&str> = row.split(',').collect();
        let l: f64 = f[0].parse().unwrap();
        let u: f64 = f[1].parse().unwrap();
        let dl = (l - num::to_f64(lo)).abs();
        let du = (u - num::to_f64(up)).abs();
        assert!(
            dl <= 1e-12 && du <= 1e-12,
            "{lang} {} point {i}: [{l}, {u}] vs exact [{}, {}]",
            c.id,
            num::to_string(lo),
            num::to_string(up)
        );
        worst = worst.max(dl).max(du);
        if with_valid {
            assert_eq!(f[2] == "1", *ok, "{lang} {} point {i}: check verdict", c.id);
        }
    }
    worst
}

#[test]
fn generated_code_matches_exact_evaluation() {
    let dir = work_dir("export_codegen");
    let cases: Vec<Case> = CASES.iter().map(|c| load(c)).collect();
    let mut n_points = 0;
    let mut n_invalid = 0;
    for c in &cases {
        n_invalid += exact(c).iter().filter(|x| !x.2).count();
        std::fs::write(
            dir.join(format!("{}.csv", c.id)),
            points_csv(c, &|s| s.to_string()),
        )
        .unwrap();
        let opts = ExportOptions {
            name: c.id.clone(),
            ..ExportOptions::default()
        };
        for f in [Format::R, Format::Python, Format::Js, Format::Julia] {
            let e = export(&c.result, f, &opts).unwrap();
            assert_eq!(e.filename, format!("{}.{}", c.id, f.extension()));
            // provenance and dictionary in the comments
            assert!(e.text.contains(&c.result.provenance.model_hash));
            for (s, o) in &c.result.observables.0 {
                assert!(e.text.contains(&format!("{s}  ")) || e.text.contains(&format!("{s} ")));
                assert!(e.text.contains(&o.display_form()), "{f} {}: {s}", c.id);
            }
            std::fs::write(dir.join(&e.filename), e.text).unwrap();
        }
        n_points += c.points.len();
    }
    let drivers = manifest().join("tests/codegen");
    let ids: Vec<&str> = cases.iter().map(|c| c.id.as_str()).collect();
    let mut ran = Vec::new();
    let langs: [(&str, &str, Option<PathBuf>, &str); 4] = [
        (
            "R",
            "driver.R",
            tool("CO_RSCRIPT", vec!["Rscript".into()], &["--version"]),
            "--version",
        ),
        ("py", "driver.py", python(), "--version"),
        ("js", "driver.js", node(), "--version"),
        ("jl", "driver.jl", julia(), "--version"),
    ];
    for (ext, driver, prog, varg) in langs {
        let Some(prog) = prog else {
            missing(&format!("interpreter for {ext}"));
            continue;
        };
        let mut cmd = Command::new(&prog);
        if ext == "jl" {
            cmd.arg("--startup-file=no");
        }
        run_ok(
            cmd.arg(drivers.join(driver)).arg(&dir).args(&ids),
            &format!("{} {driver}", prog.display()),
        );
        let mut worst = 0f64;
        for c in &cases {
            let ex = exact(c);
            worst = worst.max(compare(
                c,
                &dir.join(format!("{}.{ext}.out", c.id)),
                ext,
                true,
                &ex,
            ));
        }
        ran.push(format!(
            "{ext} ({}: max |error| {worst:.1e})",
            version(&prog, varg)
        ));
    }
    eprintln!(
        "generated code checked on {} cases, {n_points} points ({n_invalid} violate the testable implications): {}",
        cases.len(),
        ran.join("; ")
    );
    assert!(
        n_invalid >= 20,
        "too few points exercise the _check functions"
    );
}

#[test]
fn text_1x_names_match_the_corpus_and_interpret_bounds() {
    let dir = work_dir("export_1x");
    let mut ids = Vec::new();
    let cases: Vec<Case> = CASES.iter().map(|c| load(c)).collect();
    for c in &cases {
        // the 1.x variable order (graph vertex order) recorded by the corpus extractor
        let order: Vec<String> = ["rightvars", "condvars"]
            .iter()
            .flat_map(|k| c.expected[*k].as_array().unwrap().iter())
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        // the 1.x names equal those recorded by the corpus extractor
        let names = co_bounds::export::text::name_1x(&c.result, &order)
            .unwrap_or_else(|| panic!("{}: 1.x names undefined", c.id));
        let corpus: BTreeMap<&str, &str> = c.expected["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["symbol"].as_str().unwrap(),
                    p["name_1x"].as_str().unwrap(),
                )
            })
            .collect();
        for (s, n) in &names {
            assert_eq!(corpus.get(s.as_str()), Some(&n.as_str()), "{}: {s}", c.id);
        }
        let t = export(
            &c.result,
            Format::Text,
            &ExportOptions {
                style: TextStyle::Causaloptim1x,
                order: order.clone(),
                ..ExportOptions::default()
            },
        )
        .unwrap();
        assert!(t.text.starts_with("\nMAX {\n  ") && t.text.contains("\n}\n\nMIN {\n  "));
        std::fs::write(dir.join(format!("{}.1x.txt", c.id)), &t.text).unwrap();
        let rename = |s: &str| names.iter().find(|(k, _)| k == s).unwrap().1.clone();
        std::fs::write(dir.join(format!("{}.1x.csv", c.id)), points_csv(c, &rename)).unwrap();
        ids.push(c.id.clone());
    }
    let Some(rs) = tool("CO_RSCRIPT", vec!["Rscript".into()], &["--version"]) else {
        missing("Rscript");
        return;
    };
    let has_1x = Command::new(&rs)
        .arg(manifest().join("tests/codegen/has_causaloptim.R"))
        .output()
        .is_ok_and(|o| o.status.success());
    if !has_1x {
        missing("R package causaloptim (1.x)");
        return;
    }
    run_ok(
        Command::new(&rs)
            .arg(manifest().join("tests/codegen/driver_1x.R"))
            .arg(&dir)
            .args(&ids),
        "driver_1x.R",
    );
    for c in &cases {
        compare(
            c,
            &dir.join(format!("{}.1x.out", c.id)),
            "1x",
            false,
            &exact(c),
        );
    }
}

fn latex_variants() -> Vec<ExportOptions> {
    let mut v = Vec::new();
    for env in [Layout::Cases, Layout::Align] {
        for (prob, notation) in [("P", Notation::Full), ("Pr", Notation::Subscript)] {
            v.push(ExportOptions {
                prob: prob.into(),
                notation,
                env,
                ..ExportOptions::default()
            });
        }
    }
    v.push(ExportOptions {
        prob: "Pr".into(),
        uppercase: true,
        ..ExportOptions::default()
    });
    v
}

#[test]
fn latex_compiles_with_pdflatex() {
    let dir = work_dir("export_latex");
    let cases: Vec<Case> = CASES.iter().map(|c| load(c)).collect();
    let variants = latex_variants();
    let mut docs = Vec::new();
    // one standalone document per case (variants rotate)
    for (i, c) in cases.iter().enumerate() {
        let o = ExportOptions {
            standalone: true,
            ..variants[i % variants.len()].clone()
        };
        let e = export(&c.result, Format::Latex, &o).unwrap();
        assert!(e.text.contains(&c.result.provenance.model_hash));
        let p = dir.join(format!("{}.tex", c.id));
        std::fs::write(&p, e.text).unwrap();
        docs.push(p);
    }
    // every variant of every case as fragments in one document per variant
    for (k, o) in variants.iter().enumerate() {
        let mut body = String::from(
            "\\documentclass{article}\n\\usepackage{amsmath}\n\\usepackage[margin=1.5cm]{geometry}\n\\allowdisplaybreaks\n\\begin{document}\n",
        );
        for c in &cases {
            body.push_str(&format!("\\section*{{{}}}\n", c.id.replace('_', "\\_")));
            body.push_str(&export(&c.result, Format::Latex, o).unwrap().text);
        }
        body.push_str("\\end{document}\n");
        let p = dir.join(format!("fragments_{k}.tex"));
        std::fs::write(&p, body).unwrap();
        docs.push(p);
    }
    let Some(pdflatex) = tool("CO_PDFLATEX", vec!["pdflatex".into()], &["--version"]) else {
        missing("pdflatex");
        return;
    };
    for d in &docs {
        run_ok(
            Command::new(&pdflatex)
                .args(["-interaction=nonstopmode", "-halt-on-error"])
                .arg(format!("-output-directory={}", dir.display()))
                .arg(d),
            &format!("pdflatex {}", d.display()),
        );
        assert!(d.with_extension("pdf").exists());
    }
    eprintln!("pdflatex compiled {} documents", docs.len());
}

#[test]
fn mathml_is_well_formed() {
    let dir = work_dir("export_mathml");
    let mut files = Vec::new();
    for id in [
        "iv_ate",
        "iv_y3_true",
        "ods_iv",
        "unconfounded_xy",
        "iv_monotone",
    ] {
        let c = load(id);
        for (k, (notation, standalone)) in [
            (Notation::Full, false),
            (Notation::Subscript, false),
            (Notation::Full, true),
            (Notation::Subscript, true),
        ]
        .into_iter()
        .enumerate()
        {
            let o = ExportOptions {
                notation,
                standalone,
                prob: if k % 2 == 0 { "P".into() } else { "Pr".into() },
                ..ExportOptions::default()
            };
            let e = export(&c.result, Format::Mathml, &o).unwrap();
            let p = dir.join(format!("{id}_{k}.html"));
            std::fs::write(&p, e.text).unwrap();
            files.push(p);
        }
    }
    let Some(py) = tool("CO_PYTHON3", vec!["python3".into()], &["--version"]) else {
        missing("python3");
        return;
    };
    run_ok(
        Command::new(py)
            .arg(manifest().join("tests/codegen/check_xml.py"))
            .args(&files),
        "check_xml.py",
    );
}

/// Golden snapshots: every format of `tests/data/export/<case>.bounds.json` (Stan for every
/// golden case). The exporter version is replaced by `VERSION`.
#[test]
fn golden_snapshots() {
    let gdir = manifest().join("tests/golden/export");
    let update = std::env::var("UPDATE_GOLDEN").is_ok_and(|v| v == "1");
    if update {
        std::fs::create_dir_all(&gdir).unwrap();
    }
    let ver = format!("exported by causaloptim2 {}", env!("CARGO_PKG_VERSION"));
    let mut jobs: Vec<(String, Format, ExportOptions)> = Vec::new();
    for case in ["iv_ate", "iv_monotone", "med_nde", "iv_y3_true"] {
        jobs.push((
            format!("{case}.stan"),
            Format::Stan,
            ExportOptions::default(),
        ));
    }
    let iv = "iv_ate".to_string();
    for f in Format::ALL {
        if f != Format::Stan && f != Format::Json {
            jobs.push((
                format!("{iv}.{}", f.extension()),
                f,
                ExportOptions::default(),
            ));
        }
    }
    jobs.push((
        format!("{iv}.subscript-align-Pr.tex"),
        Format::Latex,
        ExportOptions {
            prob: "Pr".into(),
            notation: Notation::Subscript,
            env: Layout::Align,
            ..ExportOptions::default()
        },
    ));
    jobs.push((
        format!("{iv}.1x.txt"),
        Format::Text,
        ExportOptions {
            style: TextStyle::Causaloptim1x,
            ..ExportOptions::default()
        },
    ));
    jobs.push((
        format!("{iv}.math.md"),
        Format::Markdown,
        ExportOptions {
            math: true,
            ..ExportOptions::default()
        },
    ));
    let mut stale = Vec::new();
    let mut stan_files = Vec::new();
    for (file, f, o) in &jobs {
        let case = file.split('.').next().unwrap();
        let json = std::fs::read_to_string(
            manifest().join(format!("tests/data/export/{case}.bounds.json")),
        )
        .unwrap();
        let b = BoundResult::from_json_str(&json).unwrap();
        let got = export(&b, *f, o)
            .unwrap()
            .text
            .replace(&ver, "exported by causaloptim2 VERSION");
        let path = gdir.join(file);
        if update {
            std::fs::write(&path, &got).unwrap();
        } else {
            let want = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e} (UPDATE_GOLDEN=1 creates it)", path.display()));
            if want != got {
                stale.push(file.clone());
            }
        }
        if *f == Format::Stan {
            stan_files.push(path);
        }
    }
    assert!(
        stale.is_empty(),
        "golden files differ (inspect, then UPDATE_GOLDEN=1): {stale:?}"
    );
    // Optional: type-check the Stan snapshots with stanc3.
    if let Ok(stanc) = std::env::var("CO_STANC") {
        for p in &stan_files {
            run_ok(
                Command::new(&stanc)
                    .args(["--warn-pedantic", "--o", "/dev/null"])
                    .arg(p),
                &format!("stanc {}", p.display()),
            );
        }
        eprintln!("stanc accepted {} Stan files", stan_files.len());
    }
}

/// Stan output of all 10 cases is accepted by stanc3 when `CO_STANC` is set.
#[test]
fn stan_type_checks_when_stanc_is_available() {
    let Ok(stanc) = std::env::var("CO_STANC") else {
        eprintln!("SKIPPED: CO_STANC not set (Stan is checked by golden snapshots)");
        return;
    };
    let dir = work_dir("export_stan");
    for id in CASES {
        let c = load(id);
        let e = export(
            &c.result,
            Format::Stan,
            &ExportOptions {
                name: id.into(),
                ..ExportOptions::default()
            },
        )
        .unwrap();
        let p = dir.join(e.filename);
        std::fs::write(&p, e.text).unwrap();
        run_ok(
            Command::new(&stanc)
                .args(["--warn-pedantic", "--o", "/dev/null"])
                .arg(&p),
            &format!("stanc {}", p.display()),
        );
    }
}

/// Base names equal to the local variables and argument labels of the generated code (the
/// `known` lists of the `free_identifiers_are_rejected` unit test in `src/export/code.rs`).
const AWKWARD_NAMES: [&str; 23] = [
    "tol",
    "ok",
    "args",
    "dots",
    "missing",
    "n",
    "collapse",
    "valid",
    "observables",
    "column",
    "k",
    "shape",
    "out",
    "dtype",
    "numpy",
    "p",
    "v",
    "one",
    "isCol",
    "cols",
    "i",
    "r",
    "of",
];

/// Base names that would mask a builtin the generated code calls are rejected (R `c`/`list`,
/// JavaScript `Math`, Python/Julia `float`, ...), and every other awkward name (one equal to
/// a local variable of the generated code) gives working code: the generated R, Python,
/// JavaScript and Julia are run under each such name and compared with exact evaluation (and
/// the Stan output is type-checked when `CO_STANC` is set).
#[test]
fn generated_code_with_awkward_names() {
    let codes = [
        Format::R,
        Format::Python,
        Format::Js,
        Format::Stan,
        Format::Julia,
    ];
    let b = load("iv_ate").result;
    for bad in [
        "c",
        "list",
        "Math",
        "float",
        "pmax",
        "rep_len",
        "Object",
        "TypeError",
        "KeyError",
        "Symbol",
        "isa",
        "include",
    ] {
        for f in codes {
            let e = export(
                &b,
                f,
                &ExportOptions {
                    name: bad.into(),
                    ..ExportOptions::default()
                },
            );
            assert!(e.is_err(), "{bad} accepted for {f}");
        }
    }
    let dir = work_dir("export_awkward");
    let cases: Vec<Case> = CASES.iter().map(|c| load(c)).collect();
    // name i uses corpus case i mod 10
    let pairs: Vec<(&str, &Case)> = AWKWARD_NAMES
        .iter()
        .enumerate()
        .map(|(i, n)| (*n, &cases[i % cases.len()]))
        .collect();
    let mut stan_rejected = Vec::new();
    for (name, c) in &pairs {
        std::fs::write(
            dir.join(format!("{name}.csv")),
            points_csv(c, &|s| s.to_string()),
        )
        .unwrap();
        let opts = ExportOptions {
            name: name.to_string(),
            ..ExportOptions::default()
        };
        for f in codes {
            match export(&c.result, f, &opts) {
                Ok(e) => std::fs::write(dir.join(&e.filename), e.text).unwrap(),
                // e.g. `cols`: fine elsewhere, a Stan Math function
                Err(e) if f == Format::Stan && e.to_string().contains("Stan Math library") => {
                    stan_rejected.push(*name)
                }
                Err(e) => panic!("{name} {f}: {e}"),
            }
        }
    }
    let names: Vec<&str> = pairs.iter().map(|p| p.0).collect();
    let drivers = manifest().join("tests/codegen");
    let langs: [(&str, &str, Option<PathBuf>); 4] = [
        (
            "R",
            "driver.R",
            tool("CO_RSCRIPT", vec!["Rscript".into()], &["--version"]),
        ),
        ("py", "driver.py", python()),
        ("js", "driver.js", node()),
        ("jl", "driver.jl", julia()),
    ];
    let mut ran = Vec::new();
    for (ext, driver, prog) in langs {
        let Some(prog) = prog else {
            missing(&format!("interpreter for {ext}"));
            continue;
        };
        let mut cmd = Command::new(&prog);
        if ext == "jl" {
            cmd.arg("--startup-file=no");
        }
        run_ok(
            cmd.arg(drivers.join(driver)).arg(&dir).args(&names),
            &format!("{} {driver} (awkward names)", prog.display()),
        );
        for (name, c) in &pairs {
            compare(
                c,
                &dir.join(format!("{name}.{ext}.out")),
                &format!("{ext} as {name}"),
                true,
                &exact(c),
            );
        }
        ran.push(ext);
    }
    if let Ok(stanc) = std::env::var("CO_STANC") {
        for name in names.iter().filter(|n| !stan_rejected.contains(*n)) {
            run_ok(
                Command::new(&stanc)
                    .args(["--warn-pedantic", "--o", "/dev/null"])
                    .arg(dir.join(format!("{name}.stan"))),
                &format!("stanc {name}.stan"),
            );
        }
        ran.push("stan");
    }
    eprintln!(
        "awkward base names: {} names run in {}",
        names.len(),
        ran.join(", ")
    );
}

/// The card X1 observation-regime cases: interventional observables (`do`, experimental arms),
/// marginal tables and missing cells go through every exporter. The generated code is run and
/// compared with exact evaluation, LaTeX is compiled and MathML parsed.
#[test]
fn observation_regime_cases_export() {
    const X1: [&str; 4] = [
        "iv_experimental_arm",
        "iv_bivariate",
        "iv_missing_cell",
        "iv_missing_x1_z1",
    ];
    let dir = work_dir("export_x1");
    let cases: Vec<Case> = X1.iter().map(|c| load(c)).collect();
    let arm = &cases[0];
    let (do_sym, do_obs) = arm
        .result
        .observables
        .0
        .iter()
        .find(|(_, o)| !o.intervention.is_empty())
        .expect("the arm case has an interventional observable");
    assert!(do_sym.contains("__do_"), "{do_sym}");
    // every format renders the intervention
    let full = ExportOptions::default();
    let latex = export(&arm.result, Format::Latex, &full).unwrap().text;
    assert!(latex.contains("\\mathrm{do}("), "{latex}");
    let sub = ExportOptions {
        notation: Notation::Subscript,
        ..ExportOptions::default()
    };
    let latex_sub = export(&arm.result, Format::Latex, &sub).unwrap().text;
    assert!(latex_sub.contains("\\mid \\mathrm{do}("), "{latex_sub}");
    let mathml = export(&arm.result, Format::Mathml, &full).unwrap().text;
    assert!(mathml.contains("<mi mathvariant=\"normal\">do</mi>"));
    let md = export(&arm.result, Format::Markdown, &full).unwrap().text;
    assert!(
        md.contains(&do_obs.display_form().replace('|', "\\|")),
        "{md}"
    );
    assert!(md.contains("| do("), "{md}");
    let text = export(&arm.result, Format::Text, &full).unwrap().text;
    assert!(text.contains(&do_obs.display_form()), "{text}");
    // the 1.x names cannot express an intervention: identifier symbols are kept
    assert!(co_bounds::export::text::name_1x(&arm.result, &[]).is_none());
    let t1x = export(
        &arm.result,
        Format::Text,
        &ExportOptions {
            style: TextStyle::Causaloptim1x,
            ..ExportOptions::default()
        },
    )
    .unwrap()
    .text;
    assert!(t1x.contains(do_sym.as_str()), "{t1x}");
    let json = export(&arm.result, Format::Json, &full).unwrap().text;
    assert_eq!(BoundResult::from_json_str(&json).unwrap(), arm.result);
    // generated code: R, Python, JavaScript and Julia equal exact evaluation
    let mut files = Vec::new();
    for c in &cases {
        std::fs::write(
            dir.join(format!("{}.csv", c.id)),
            points_csv(c, &|s| s.to_string()),
        )
        .unwrap();
        let opts = ExportOptions {
            name: c.id.clone(),
            ..ExportOptions::default()
        };
        for f in [
            Format::R,
            Format::Python,
            Format::Js,
            Format::Julia,
            Format::Stan,
        ] {
            let e = export(&c.result, f, &opts).unwrap();
            for (s, o) in &c.result.observables.0 {
                assert!(e.text.contains(s.as_str()), "{f} {}: {s}", c.id);
                assert!(e.text.contains(&o.display_form()), "{f} {}: {s}", c.id);
            }
            std::fs::write(dir.join(&e.filename), e.text).unwrap();
        }
        for (k, o) in latex_variants().into_iter().enumerate() {
            let e = export(
                &c.result,
                Format::Latex,
                &ExportOptions {
                    standalone: true,
                    ..o
                },
            )
            .unwrap();
            let p = dir.join(format!("{}_{k}.tex", c.id));
            std::fs::write(&p, e.text).unwrap();
            files.push(p);
        }
    }
    let ids: Vec<&str> = cases.iter().map(|c| c.id.as_str()).collect();
    let drivers = manifest().join("tests/codegen");
    let langs: [(&str, &str, Option<PathBuf>); 4] = [
        (
            "R",
            "driver.R",
            tool("CO_RSCRIPT", vec!["Rscript".into()], &["--version"]),
        ),
        ("py", "driver.py", python()),
        ("js", "driver.js", node()),
        ("jl", "driver.jl", julia()),
    ];
    let mut ran = Vec::new();
    for (ext, driver, prog) in langs {
        let Some(prog) = prog else {
            missing(&format!("interpreter for {ext}"));
            continue;
        };
        let mut cmd = Command::new(&prog);
        if ext == "jl" {
            cmd.arg("--startup-file=no");
        }
        run_ok(
            cmd.arg(drivers.join(driver)).arg(&dir).args(&ids),
            &format!("{} {driver} (X1 cases)", prog.display()),
        );
        for c in &cases {
            compare(
                c,
                &dir.join(format!("{}.{ext}.out", c.id)),
                ext,
                true,
                &exact(c),
            );
        }
        ran.push(ext);
    }
    if let Some(pdflatex) = tool("CO_PDFLATEX", vec!["pdflatex".into()], &["--version"]) {
        for d in &files {
            run_ok(
                Command::new(&pdflatex)
                    .args(["-interaction=nonstopmode", "-halt-on-error"])
                    .arg(format!("-output-directory={}", dir.display()))
                    .arg(d),
                &format!("pdflatex {}", d.display()),
            );
        }
        ran.push("pdflatex");
    } else {
        missing("pdflatex");
    }
    let mut html = Vec::new();
    for c in &cases {
        for (k, notation) in [Notation::Full, Notation::Subscript]
            .into_iter()
            .enumerate()
        {
            let e = export(
                &c.result,
                Format::Mathml,
                &ExportOptions {
                    notation,
                    standalone: true,
                    ..ExportOptions::default()
                },
            )
            .unwrap();
            let p = dir.join(format!("{}_{k}.html", c.id));
            std::fs::write(&p, e.text).unwrap();
            html.push(p);
        }
    }
    if let Some(py) = tool("CO_PYTHON3", vec!["python3".into()], &["--version"]) {
        run_ok(
            Command::new(py)
                .arg(manifest().join("tests/codegen/check_xml.py"))
                .args(&html),
            "check_xml.py",
        );
        ran.push("mathml");
    }
    eprintln!("X1 cases exported and checked: {}", ran.join(", "));
}
