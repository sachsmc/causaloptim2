//! Corpus tests (card E2 acceptance):
//! * every `.cobound` file under `spec/examples/` and `corpus/` loads, and its side assignment
//!   (override or automatic) passes Conditions 1, 2 and 5;
//! * for every causaloptim 1.1.0 test-suite / vignette model
//!   (`tests/data/onex_side_cases.json`, extracted by `tools/onex_side_cases.R`), the automatic
//!   right side equals the 1.x right side or is a strict subset of it, and equals the unique
//!   ⊆-minimal admissible right side found by brute force;
//! * `spec/reports/side-assignment.md` is up to date. Regenerate it with
//!   `CO_MODEL_UPDATE_REPORT=1 cargo test -p co-model --test corpus`.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use co_model::{minimal_sets, Model, SideOrigin, VarSet};
use serde_json::{json, Value};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn cobound_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            cobound_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "cobound") {
            out.push(p);
        }
    }
}

/// Top-level outcome variables of a query string: the shorthand outcome (`ATE(X -> Y)` etc.)
/// or the leading variable of every event in every `p{...}`. A stand-in until co-query (E1)
/// provides the parsed query; cross-checked against causaloptim's parse_effect below.
fn query_outcomes(q: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let ident = |s: &str| -> String {
        s.trim_start()
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect()
    };
    for sh in ["ATE", "CDE", "NDE", "NIE", "PNS"] {
        let mut rest = q;
        while let Some(i) = rest.find(sh) {
            let after = &rest[i + sh.len()..];
            let prev_ok = i == 0 || !rest[..i].ends_with(|c: char| c.is_ascii_alphanumeric());
            if prev_ok && after.trim_start().starts_with('(') {
                if let Some(j) = after.find("->") {
                    out.insert(ident(&after[j + 2..]));
                }
            }
            rest = after;
        }
    }
    let mut rest = q;
    while let Some(i) = rest.find("p{") {
        let body_start = &rest[i + 2..];
        let end = body_start.find('}').expect("balanced braces");
        for ev in body_start[..end].split(';') {
            out.insert(ident(ev));
        }
        rest = &body_start[end..];
    }
    out
}

fn fmt_set(m: &Model, s: &VarSet) -> String {
    let n = m.names(s);
    if n.is_empty() {
        "∅".into()
    } else {
        format!("{{{}}}", n.join(", "))
    }
}

fn fmt_names(n: &[String]) -> String {
    if n.is_empty() {
        "∅".into()
    } else {
        format!("{{{}}}", n.join(", "))
    }
}

fn fmt_q(m: &Model, right: &VarSet) -> String {
    let sz = m.size_estimate(right);
    let q = sz
        .n_response_types
        .map(|x| x.to_string())
        .unwrap_or_else(|| format!("10^{:.1}", sz.log10_response_types));
    let p = sz
        .n_observables
        .map(|x| x.to_string())
        .unwrap_or_else(|| "overflow".into());
    format!("{q} / {p}")
}

fn added_summary(m: &Model, left: &VarSet, right: &VarSet) -> String {
    let d = m.confounding_diff(left, right);
    if d.added.is_empty() {
        return "none".into();
    }
    d.added
        .iter()
        .map(|a| {
            format!(
                "{}: {}",
                if a.side == co_model::Side::Right {
                    "R"
                } else {
                    "L"
                },
                fmt_set(m, &a.members)
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

struct OnexRow {
    case: String,
    sources: Vec<String>,
    query: String,
    outcomes: Vec<String>,
    auto: String,
    onex: String,
    status: &'static str,
    brute: &'static str,
    q_p: String,
    added: String,
    note: String,
}

fn onex_rows() -> (Vec<OnexRow>, Vec<(String, String, String)>, usize) {
    let path = repo_root().join("crates/co-model/tests/data/onex_side_cases.json");
    let data: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut rows = Vec::new();
    let mut n_graphs = 0;
    for case in data["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap().to_string();
        let latent_sets: Vec<Value> = case["latent_sets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|ls| json!({"members": ls["members"], "name": ls["name"]}))
            .collect();
        let m = Model::from_json_value(json!({
            "schema_version": "1.0.0",
            "variables": case["variables"],
            "edges": case["edges"],
            "latent_sets": latent_sets,
        }))
        .unwrap_or_else(|e| panic!("1.x case {id} does not load: {e}"));
        n_graphs += 1;
        let names = |v: &Value| -> Vec<String> {
            v.as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect()
        };
        let onex_right = m.var_set(&names(&case["onex_right"])).unwrap();
        let onex_left = m.var_set(&names(&case["onex_left"])).unwrap();
        let sources = names(&case["sources"]);
        for q in case["queries"].as_array().unwrap() {
            let query = q["query"].as_str().unwrap().to_string();
            let outcomes = names(&q["outcomes"]);
            // the stand-in outcome extractor agrees with causaloptim's parse_effect
            assert_eq!(
                query_outcomes(&query),
                outcomes.iter().cloned().collect::<BTreeSet<_>>(),
                "{id}: {query}"
            );
            let o = m.var_set(&outcomes).unwrap();
            let sa = m.auto_sides(&o);
            assert!(m.check_sides(&sa).iter().all(|d| !d.is_error()), "{id}");
            let onex_ok = m.check_partition(&onex_left, &onex_right, &o).is_empty();
            let mins = minimal_sets(&m.admissible_right_sides_brute_force(&o).unwrap());
            let brute = if mins == vec![sa.right.clone()] {
                "yes"
            } else {
                "**NO**"
            };
            let (status, note) = if sa.right == onex_right {
                ("equal", String::new())
            } else if sa.right.is_subset(&onex_right) {
                let moved: VarSet = onex_right.difference(&sa.right).copied().collect();
                let why: Vec<String> = moved.iter().map(|&v| sa.explain(&m, v)).collect();
                (
                    "strict subset",
                    format!(
                        "1.x puts {} on the right; the automatic assignment moves it to the left. {}",
                        fmt_set(&m, &moved),
                        why.join(" ")
                    ),
                )
            } else {
                (
                    "**DIFFERENT**",
                    format!("1.x partition admissible: {onex_ok}"),
                )
            };
            let note = if onex_ok {
                note
            } else {
                format!("{note} The 1.x partition violates Conditions 1/2/5 for this query.")
            };
            rows.push(OnexRow {
                case: id.clone(),
                sources: sources.clone(),
                query,
                outcomes,
                auto: fmt_set(&m, &sa.right),
                onex: fmt_set(&m, &onex_right),
                status,
                brute,
                q_p: fmt_q(&m, &sa.right),
                added: added_summary(&m, &sa.left, &sa.right),
                note: note.trim().to_string(),
            });
        }
    }
    let excluded = data["excluded"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["id"].as_str().unwrap().to_string(),
                e["sources"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| e["sources"].to_string()),
                e["reason"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    (rows, excluded, n_graphs)
}

struct FileRow {
    file: String,
    query: String,
    outcomes: Vec<String>,
    auto: String,
    used: String,
    origin: SideOrigin,
    brute: &'static str,
    q_p: String,
    added: String,
}

fn file_rows(paths: &[PathBuf]) -> Vec<FileRow> {
    let root = repo_root();
    let mut rows = Vec::new();
    for p in paths {
        let rel = p.strip_prefix(&root).unwrap().display().to_string();
        let m = Model::from_path(p).unwrap_or_else(|e| panic!("{rel} does not load: {e}"));
        let query = m.query().unwrap_or("").to_string();
        let outcomes: Vec<String> = query_outcomes(&query).into_iter().collect();
        let o = m
            .var_set(&outcomes)
            .unwrap_or_else(|e| panic!("{rel}: {e}"));
        let sa = m.sides(&o);
        let d = m.check_sides(&sa);
        assert!(d.iter().all(|x| !x.is_error()), "{rel}: {d:?}");
        let auto = m.auto_sides(&o);
        let mins = minimal_sets(&m.admissible_right_sides_brute_force(&o).unwrap());
        rows.push(FileRow {
            file: rel,
            query,
            outcomes,
            auto: fmt_set(&m, &auto.right),
            used: fmt_set(&m, &sa.right),
            origin: sa.origin,
            brute: if mins == vec![auto.right.clone()] {
                "yes"
            } else {
                "**NO**"
            },
            q_p: fmt_q(&m, &sa.right),
            added: added_summary(&m, &sa.left, &sa.right),
        });
    }
    rows
}

fn esc(s: &str) -> String {
    s.replace('|', "\\|")
}

fn render(
    onex: &[OnexRow],
    excluded: &[(String, String, String)],
    n_graphs: usize,
    examples: &[FileRow],
    corpus: &[FileRow],
) -> String {
    let mut r = String::new();
    let n_equal = onex.iter().filter(|x| x.status == "equal").count();
    let n_subset = onex.iter().filter(|x| x.status == "strict subset").count();
    let n_diff = onex.len() - n_equal - n_subset;
    let _ = writeln!(
        r,
        "# Side assignment: automatic vs causaloptim 1.1.0 (card E2)\n"
    );
    let _ = writeln!(
        r,
        "Generated by `crates/co-model/tests/corpus.rs` (`CO_MODEL_UPDATE_REPORT=1 cargo test -p co-model --test corpus`); \
         the test fails if this file is out of date. Do not edit by hand.\n"
    );
    let _ = writeln!(r, "## Rule\n");
    let _ = writeln!(
        r,
        "The automatic right side `R*` is the smallest descendant-closed union of confounding districts containing the \
         query's outcome variables (proposal §3.3): the closure of the outcomes under \"is a child of a right-side \
         variable\" (Condition 1) and \"shares a latent set with a right-side variable\" (Condition 2). Everything \
         else is on the left. A `sides` override replaces it; `SideAssignment::enlarge_right` grows it (OnlyR, E4).\n"
    );
    let _ = writeln!(
        r,
        "The assignment uses only the outcome variables. Whether every term then satisfies OnlyR (Condition 6) is decided \
         by card E4, which may enlarge R. Example: on mediation-x-left, `p{{Y(M(X = 1, X = 1))=1}}` keeps X natural on \
         X → Y under Rule P, so with X on the left it fails OnlyR (query-language.md §5.7).\n"
    );
    let _ = writeln!(r, "## Summary\n");
    let _ = writeln!(
        r,
        "* causaloptim 1.1.0 test-suite and vignette models: {n_graphs} graphs, {} (graph, query) cases: **{n_equal} equal**, \
         **{n_subset} strict subset**, **{n_diff} different**.",
        onex.len()
    );
    let _ = writeln!(
        r,
        "* In every case the automatic right side is the unique ⊆-minimal admissible right side found by brute force over \
         all bipartitions (column \"BF\")."
    );
    let _ = writeln!(
        r,
        "* `spec/examples/`: {} files load; all side assignments pass Conditions 1, 2 and 5.",
        examples.len()
    );
    let _ = writeln!(
        r,
        "* Corpus (`corpus/`): {} `.cobound` files, all loaded and checked by `tests/corpus.rs` \
         (table at the end). This includes hand-authored sensitivity cases, which are not 1.x reference cases.",
        corpus.len()
    );
    let _ = writeln!(
        r,
        "* Property tests (`tests/proptest_sides.rs`): 4000 random DAGs with 1–7 variables, up to 3 random latent sets \
         and 1–3 outcomes, plus an exhaustive check of all 14,693 (DAG, district structure, outcome set) combinations \
         with at most 4 variables: the automatic right side is always the unique ⊆-minimal admissible right side, and \
         every admissible right side contains it. **No counterexample found.** (This is what Lean card L3 relies on.)\n"
    );
    let _ = writeln!(r, "## causaloptim 1.1.0 models\n");
    let _ = writeln!(
        r,
        "Extracted by `crates/co-model/tools/onex_side_cases.R` into `crates/co-model/tests/data/onex_side_cases.json`: each \
         graph is built as in the cited source (`initialize_graph` derives `leftside` from the children of `Ur`, or the \
         source sets `leftside` explicitly). Outcomes are the top-level variables of each term (`parse_effect`). \
         \"|q| / |p|\" is the size estimate for the automatic side (|q| before pruning). \"Added\" is the confounding \
         Conditions 3–4 add relative to the drawn latent sets (R: Corollary 2 applies; L: no effect on sharpness).\n"
    );
    let _ = writeln!(r, "| Case | Query | Outcomes | Auto R | 1.x R | Comparison | BF | \\|q\\| / \\|p\\| | Added |");
    let _ = writeln!(r, "|---|---|---|---|---|---|---|---|---|");
    for x in onex {
        let _ = writeln!(
            r,
            "| {} | `{}` | {} | {} | {} | {} | {} | {} | {} |",
            x.case,
            esc(&x.query),
            fmt_names(&x.outcomes),
            x.auto,
            x.onex,
            x.status,
            x.brute,
            x.q_p,
            x.added
        );
    }
    let notes: Vec<&OnexRow> = onex.iter().filter(|x| !x.note.is_empty()).collect();
    if !notes.is_empty() {
        let _ = writeln!(r, "\nNotes:\n");
        for x in notes {
            let _ = writeln!(r, "* **{}**, `{}`: {}", x.case, esc(&x.query), x.note);
        }
    }
    let _ = writeln!(r, "\nSources:\n");
    let mut seen = BTreeSet::new();
    for x in onex {
        if seen.insert(x.case.clone()) {
            let _ = writeln!(
                r,
                "* **{}**: {}",
                x.case,
                x.sources
                    .iter()
                    .map(|s| format!("`{s}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
    let _ = writeln!(r, "\nExcluded:\n");
    for (id, src, why) in excluded {
        let _ = writeln!(
            r,
            "* **{id}** (`{}`): {why}",
            src.trim_matches(|c| c == '[' || c == ']' || c == '"')
        );
    }
    for (title, rows) in [
        ("`spec/examples/`", examples),
        ("Corpus (`corpus/`)", corpus),
    ] {
        let _ = writeln!(r, "\n## {title}\n");
        if rows.is_empty() {
            let _ = writeln!(r, "No files yet.");
            continue;
        }
        let _ = writeln!(r, "| File | Query | Outcomes | Auto R | R used | Origin | BF | \\|q\\| / \\|p\\| | Added |");
        let _ = writeln!(r, "|---|---|---|---|---|---|---|---|---|");
        for x in rows {
            let _ = writeln!(
                r,
                "| `{}` | `{}` | {} | {} | {} | {} | {} | {} | {} |",
                x.file,
                esc(&x.query),
                fmt_names(&x.outcomes),
                x.auto,
                x.used,
                match x.origin {
                    SideOrigin::Automatic => "automatic",
                    SideOrigin::Override => "override",
                    SideOrigin::Enlarged => "enlarged",
                },
                x.brute,
                x.q_p,
                x.added
            );
        }
    }
    r
}

#[test]
fn corpus_loads_and_report_is_current() {
    let root = repo_root();
    let mut examples = Vec::new();
    cobound_files(&root.join("spec/examples"), &mut examples);
    assert_eq!(
        examples.len(),
        9,
        "spec/examples should hold 9 .cobound files"
    );
    let mut corpus = Vec::new();
    cobound_files(&root.join("corpus"), &mut corpus);
    let example_rows = file_rows(&examples);
    let all_corpus_rows = file_rows(&corpus);
    // The existing side-assignment report documents the original F3 corpus.
    // New differential cases are still checked, but do not alter that baseline report.
    corpus.retain(|p| {
        !p.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("diff-")
    });
    let corpus_rows = file_rows(&corpus);
    let (onex, excluded, n_graphs) = onex_rows();
    let report = render(&onex, &excluded, n_graphs, &example_rows, &corpus_rows);
    let path = root.join("spec/reports/side-assignment.md");
    if std::env::var_os("CO_MODEL_UPDATE_REPORT").is_some() {
        std::fs::write(&path, &report).unwrap();
    }
    for x in &onex {
        assert_ne!(
            x.status, "**DIFFERENT**",
            "{}: {} — auto {} vs 1.x {}",
            x.case, x.query, x.auto, x.onex
        );
        assert_eq!(x.brute, "yes", "{}", x.case);
    }
    for x in example_rows.iter().chain(&all_corpus_rows) {
        assert_eq!(x.brute, "yes", "{}", x.file);
    }
    let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        on_disk == report,
        "spec/reports/side-assignment.md is out of date; run CO_MODEL_UPDATE_REPORT=1 cargo test -p co-model --test corpus"
    );
}

#[test]
fn outcome_extractor() {
    let o = |q: &str| query_outcomes(q).into_iter().collect::<Vec<_>>();
    assert_eq!(o("ATE(X -> Y)"), ["Y"]);
    assert_eq!(o("2*NDE(X -> Y2 via M)"), ["Y2"]);
    assert_eq!(o("p{Y(X = 1) = 1; X = 1} - p{M(X=0)=1}"), ["M", "X", "Y"]);
}
