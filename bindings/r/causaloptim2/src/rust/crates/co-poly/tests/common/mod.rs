//! Shared helpers for the integration tests: corpus loading and exact comparisons.
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use co_poly::{HRep, Rational};
use serde_json::Value;

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

/// All `corpus/cases/*.expected.json`, sorted by file name.
pub fn corpus_cases() -> Vec<(String, Value)> {
    let dir = repo_root().join("corpus/cases");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".expected.json"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            (v["case"].as_str().unwrap().to_string(), v)
        })
        .collect()
}

pub fn ok_cases() -> Vec<(String, Value)> {
    // E3's expensive rcdd primal/dual round trips are a fixed baseline; E6's
    // much larger differential corpus is verified by the co-bounds E5 harness.
    corpus_cases()
        .into_iter()
        .filter(|(id, v)| v["status"] == "ok" && !id.starts_with("diff-"))
        .collect()
}

pub fn q(v: &Value) -> Rational {
    v.as_str()
        .unwrap_or_else(|| panic!("not a string: {v}"))
        .parse()
        .unwrap()
}

pub fn qvec(v: &Value) -> Vec<Rational> {
    v.as_array().unwrap().iter().map(q).collect()
}

pub fn qmat(v: &Value) -> Vec<Vec<Rational>> {
    v.as_array().unwrap().iter().map(qvec).collect()
}

pub fn str_rows(v: &Value) -> Vec<Vec<String>> {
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

/// rcdd-layout rows as exact rationals (flag column included).
pub fn rcdd_rows_q(rows: &[Vec<String>]) -> Vec<Vec<Rational>> {
    rows.iter()
        .map(|r| r.iter().map(|s| s.parse().unwrap()).collect())
        .collect()
}

pub fn as_set(v: impl IntoIterator<Item = Vec<Rational>>) -> BTreeSet<Vec<Rational>> {
    v.into_iter().collect()
}

/// The primal LP region of a corpus case at `p`: `R q = (1, p)`, `q >= 0`, in q-space.
pub fn primal_region(r: &[Vec<Rational>], p: &[Rational]) -> HRep {
    let nq = r[0].len();
    let rhs: Vec<Rational> = std::iter::once(Rational::one())
        .chain(p.iter().cloned())
        .collect();
    assert_eq!(rhs.len(), r.len());
    let mut rows = Vec::new();
    for (ri, bi) in r.iter().zip(&rhs) {
        rows.push(
            std::iter::once(bi.clone())
                .chain(ri.iter().map(|x| -x))
                .collect(),
        );
    }
    for j in 0..nq {
        let mut row = vec![Rational::zero(); nq + 1];
        row[j + 1] = Rational::one();
        rows.push(row);
    }
    HRep::new(nq, rows, 0..r.len()).unwrap()
}
