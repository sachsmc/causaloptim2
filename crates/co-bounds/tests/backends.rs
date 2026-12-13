//! Card P2 acceptance: every backend and redundancy option gives the same bounds.
//!
//! For every corpus case with a model, the reference is `solve` with cddlib and no redundancy
//! removal (what E5 compared with causaloptim 1.1.0). lrslib, the selecting `AutoBackend`
//! (heuristic and each user override), duplicate-row and full (1.x `redundant = TRUE`)
//! redundancy removal, and solving without column merging (dual H-representations with
//! duplicate rows) must give **identical** bound term sets (canonical terms) and observable
//! constraints, and expected-error cases must fail with the same diagnostic codes.
#![cfg(feature = "lrs")]

use std::path::{Path, PathBuf};

use co_bounds::{
    solve, AutoBackend, BackendChoice, CddBackend, LrsBackend, PolyBackend, Redundancy,
    SolveOptions,
};
use co_model::Model;
use serde_json::Value;

fn cases() -> Vec<(String, Model)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("corpus/cases");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".expected.json"))
        // The 42 curated cases only. The generated `diff-*` cases (card E5) are compared with
        // causaloptim 1.1.0 by co-diff; diff-253/254 alone take ~19 min per pass.
        .filter(|p| {
            !p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("diff-")
        })
        .collect();
    paths.sort();
    let mut out = Vec::new();
    for p in paths {
        let e: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let id = e["case"].as_str().unwrap().to_string();
        let f = match e["model"]["cobound"].as_str() {
            Some(f) => dir.join(f),
            None => fixtures.join(format!("{id}.cobound")),
        };
        if !f.exists() {
            continue;
        }
        let m = Model::from_path(&f).unwrap();
        out.push((id, m));
    }
    out
}

#[test]
fn all_backends_and_redundancy_options_give_identical_bounds() {
    let lrs = LrsBackend;
    let auto = AutoBackend::default();
    let auto_cdd = AutoBackend::new(BackendChoice::Cdd);
    let auto_lrs = AutoBackend::new(BackendChoice::Lrs);
    let variants: Vec<(&str, &dyn PolyBackend, Redundancy, bool)> = vec![
        ("lrslib", &lrs, Redundancy::None, true),
        ("lrslib+duplicates", &lrs, Redundancy::Duplicates, true),
        ("cddlib+full", &CddBackend, Redundancy::Full, true),
        ("auto (default)", &auto, Redundancy::Duplicates, true),
        ("auto+full", &auto, Redundancy::Full, true),
        ("auto=cdd", &auto_cdd, Redundancy::Duplicates, true),
        ("auto=lrs", &auto_lrs, Redundancy::Duplicates, true),
        (
            "auto, no column merging",
            &auto,
            Redundancy::Duplicates,
            false,
        ),
        (
            "cddlib+duplicates, no column merging",
            &CddBackend,
            Redundancy::Duplicates,
            false,
        ),
    ];
    let all = cases();
    assert_eq!(all.len(), 42, "every corpus case has a model");
    let mut compared = 0;
    let mut libraries = std::collections::BTreeSet::new();
    for (id, m) in &all {
        let base = SolveOptions {
            redundancy: Redundancy::None,
            ..SolveOptions::default()
        };
        let reference = solve(m, &base, &CddBackend);
        for (name, backend, redundancy, merge) in &variants {
            let mut o = base.clone();
            o.redundancy = *redundancy;
            o.compile.merge_columns = *merge;
            let r = solve(m, &o, *backend);
            match (&reference, &r) {
                (Ok(a), Ok(b)) => {
                    assert_eq!(a.result.lower, b.result.lower, "{id} [{name}]: lower terms");
                    assert_eq!(a.result.upper, b.result.upper, "{id} [{name}]: upper terms");
                    assert_eq!(
                        a.result.observable_constraints, b.result.observable_constraints,
                        "{id} [{name}]: observable constraints"
                    );
                    assert_eq!(a.domain, b.domain, "{id} [{name}]: observable domain");
                    assert_eq!(
                        b.result.provenance.options.as_ref().unwrap()["redundancy"],
                        redundancy.as_str(),
                        "{id} [{name}]"
                    );
                    libraries.insert(b.result.provenance.backend.clone().unwrap());
                    if *redundancy == Redundancy::None && *merge {
                        assert_eq!(
                            b.lower.rows_enumerated,
                            b.lower.problem.h.rows.len(),
                            "{id} [{name}]"
                        );
                    }
                    compared += 1;
                }
                (Err(a), Err(b)) => assert_eq!(a.codes(), b.codes(), "{id} [{name}]"),
                (a, b) => panic!(
                    "{id} [{name}]: reference {} but variant {}",
                    if a.is_ok() { "solved" } else { "failed" },
                    if b.is_ok() { "solved" } else { "failed" }
                ),
            }
        }
    }
    // 40 solvable cases (38 ok + 2 path-completion), every variant
    assert_eq!(compared, 40 * variants.len());
    // the heuristic picks lrslib for small duals and cddlib for large ones on this corpus
    assert!(
        libraries.contains("lrslib") && libraries.contains("cddlib"),
        "{libraries:?}"
    );
}

#[test]
fn duplicate_rows_are_removed_without_changing_the_polyhedron() {
    use co_bounds::num::int;
    use co_bounds::HMatrix;
    let r = |v: &[i64]| v.iter().map(|&x| int(x)).collect::<Vec<_>>();
    let h = HMatrix {
        dim: 2,
        rows: vec![
            r(&[0, 1, 0]),   // x >= 0
            r(&[0, 2, 0]),   // 2x >= 0: duplicate
            r(&[-1, 1, 1]),  // x + y = 1 (equation)
            r(&[1, -1, -1]), // x + y <= 1: implied by the equation
            r(&[2, -2, -2]), // -(2x + 2y - 2) = 0: duplicate equation
            r(&[0, -1, 0]),  // x <= 0: opposite direction, kept
            r(&[0, 0, 0]),   // zero row, kept
        ],
        linearity: [2, 4].into(),
    };
    let d = h.without_duplicate_rows();
    assert_eq!(
        d.rows,
        vec![r(&[0, 1, 0]), r(&[-1, 1, 1]), r(&[0, -1, 0]), r(&[0, 0, 0])]
    );
    assert_eq!(d.linearity, [1].into());
    let v1 = CddBackend.h_to_v(&h).unwrap();
    let v2 = CddBackend.h_to_v(&d).unwrap();
    assert_eq!(v1.points, v2.points);
}
