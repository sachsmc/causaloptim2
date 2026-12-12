//! Guarantee labels on every corpus model (card X3).
//!
//! `corpus/sharpness-labels.json` lists the expected label of every model of the corpus
//! (`corpus/cases`, the fixtures in `tests/data`, `corpus/sensitivity`, `corpus/relaxation`),
//! derived independently of the engine from the drawn latent sets and the partition (JCGS
//! Corollary 2: only Condition 4 decides). For each model this test solves it and checks
//!
//! * the label (or that 2.0 rejects the model);
//! * that the relaxation report is present exactly when something was relaxed, with the label
//!   of `sharpness`, and that the schema version follows the minimum-version rule (1.3.0 with a
//!   report);
//! * for the relaxation cases: the partition, enlargement, added confounding, dropped
//!   assumptions and notes;
//! * that the JSON document validates and reads back unchanged.
//!
//! No `.cobound` of the corpus may be missing from the label file, except the generated
//! E6 differential cases `corpus/cases/diff-*`, which the E5 harness covers.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use co_bounds::{solve, BoundResult, CddBackend, SharpnessLabel, SolveOptions};
use co_model::Model;
use serde_json::Value;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn corpus_models(root: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for dir in [
        "corpus/cases",
        "crates/co-bounds/tests/data",
        "corpus/sensitivity",
        "corpus/relaxation",
    ] {
        for e in std::fs::read_dir(root.join(dir)).unwrap() {
            let p = e.unwrap().path();
            // The 254 E6 differential cases (corpus/cases/diff-*) are random generated
            // problems, two of them with tens of thousands of terms; they are verified by the
            // E5 harness (tests/corpus.rs), not given individual guarantee labels here.
            let diff = p
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("diff-"));
            if p.extension().is_some_and(|x| x == "cobound") && !diff {
                out.insert(format!(
                    "{dir}/{}",
                    p.file_name().unwrap().to_string_lossy()
                ));
            }
        }
    }
    out
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn every_corpus_model_has_its_label() {
    let root = repo_root();
    let labels: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("corpus/sharpness-labels.json")).unwrap(),
    )
    .unwrap();
    let cases = labels["cases"].as_object().unwrap();
    let models = corpus_models(&root);
    let listed: BTreeSet<String> = cases.keys().cloned().collect();
    assert_eq!(
        models, listed,
        "corpus/sharpness-labels.json must list exactly the corpus models"
    );

    let mut failures = Vec::new();
    let (mut n_sharp, mut n_not, mut n_err) = (0, 0, 0);
    for (case, exp) in cases {
        let model = Model::from_path(root.join(case)).unwrap_or_else(|e| panic!("{case}: {e}"));
        let res = solve(&model, &SolveOptions::default(), &CddBackend);
        let want = exp["label"].as_str().unwrap();
        let s = match (want, res) {
            ("error", Err(_)) => {
                n_err += 1;
                continue;
            }
            ("error", Ok(_)) => {
                failures.push(format!("{case}: solved, expected a rejection"));
                continue;
            }
            (_, Err(e)) => {
                failures.push(format!("{case}: solve failed: {e}"));
                continue;
            }
            (_, Ok(s)) => s,
        };
        let r = &s.result;
        let got = match r.sharpness.label {
            SharpnessLabel::Sharp => "sharp",
            SharpnessLabel::ValidNotGuaranteedSharp => "valid_not_guaranteed_sharp",
        };
        if got == "sharp" {
            n_sharp += 1;
        } else {
            n_not += 1;
        }
        if got != want {
            failures.push(format!("{case}: label {got}, expected {want}"));
        }
        let relaxed = exp["relaxed"].as_bool().unwrap();
        if r.relaxation.is_some() != relaxed {
            failures.push(format!(
                "{case}: relaxation report present = {}, expected {relaxed}",
                r.relaxation.is_some()
            ));
        }
        // the engine-side report agrees whether or not it is serialized
        if s.compiled.relaxation.relaxed() != relaxed
            || (s.compiled.relaxation.is_sharp() != (want == "sharp"))
        {
            failures.push(format!("{case}: compiled relaxation report disagrees"));
        }
        if relaxed && r.schema_version != "1.3.0" {
            failures.push(format!(
                "{case}: schema_version {} with a relaxation report",
                r.schema_version
            ));
        }
        if !relaxed && r.schema_version == "1.3.0" {
            failures.push(format!("{case}: 1.3.0 without a relaxation report"));
        }
        let problems = r.validate();
        if !problems.is_empty() {
            failures.push(format!("{case}: invalid result: {problems:?}"));
        }
        match BoundResult::from_json_str(&r.to_json_pretty()) {
            Ok(back) if back == *r => {}
            Ok(_) => failures.push(format!("{case}: JSON round trip changed the result")),
            Err(e) => failures.push(format!("{case}: JSON does not read back: {e}")),
        }
        if let Some(rel) = &r.relaxation {
            if rel.label != r.sharpness.label {
                failures.push(format!("{case}: relaxation label differs from sharpness"));
            }
            let mu = r.model_used.as_ref().unwrap().sides.as_ref().unwrap();
            let sides = &exp["sides"];
            if mu.left != strings(&sides["left"]) || mu.right != strings(&sides["right"]) {
                failures.push(format!("{case}: sides {mu:?}"));
            }
            if rel.enlarged_by != strings(&exp["enlarged_by"]) {
                failures.push(format!("{case}: enlarged_by {:?}", rel.enlarged_by));
            }
            let added: Vec<(String, Vec<String>)> = rel
                .added_confounding
                .iter()
                .map(|a| (a.side.clone(), a.members.clone()))
                .collect();
            let want_added: Vec<(String, Vec<String>)> = exp["added_confounding"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| (a[0].as_str().unwrap().to_string(), strings(&a[1])))
                .collect();
            if added != want_added {
                failures.push(format!("{case}: added confounding {added:?}"));
            }
            let dropped: Vec<(String, String, Vec<String>)> = rel
                .dropped_assumptions
                .iter()
                .map(|d| (d.side.clone(), d.kind.clone(), d.variables.clone()))
                .collect();
            let want_dropped: Vec<(String, String, Vec<String>)> = exp["dropped_assumptions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| {
                    (
                        a[0].as_str().unwrap().to_string(),
                        a[1].as_str().unwrap().to_string(),
                        strings(&a[2]),
                    )
                })
                .collect();
            if dropped != want_dropped {
                failures.push(format!("{case}: dropped assumptions {dropped:?}"));
            }
            let notes: Vec<String> = rel.notes.iter().map(|n| n.code.clone()).collect();
            if notes != strings(&exp["notes"]) {
                failures.push(format!("{case}: notes {notes:?}"));
            }
            let reason = if want == "sharp" {
                "r_confounding_as_drawn"
            } else {
                "r_confounding_added"
            };
            if rel
                .reasons
                .iter()
                .map(|x| x.code.as_str())
                .collect::<Vec<_>>()
                != [reason]
            {
                failures.push(format!("{case}: reasons {:?}", rel.reasons));
            }
            if rel.summary
                != (if want == "sharp" {
                    "sharp (Prop. 4)"
                } else {
                    "valid; sharpness not guaranteed (Corollary 2)"
                })
            {
                failures.push(format!("{case}: summary {:?}", rel.summary));
            }
        }
    }
    eprintln!(
        "labels: {n_sharp} sharp, {n_not} valid_not_guaranteed_sharp, {n_err} rejected ({} models)",
        cases.len()
    );
    assert!(
        failures.is_empty(),
        "label failures:\n{}",
        failures.join("\n")
    );
    assert!(n_sharp > n_not, "most corpus models are sharp");
}
