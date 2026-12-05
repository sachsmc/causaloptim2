//! Row-for-row parity with rcdd 1.6.1 (`scdd`, `redundant`, `lpcdd`).
//!
//! The reference outputs in `tests/data/` were produced by rcdd itself:
//! `rcdd_reference.json` by `tools/rcdd_reference.R`, and the IV-ternary files by
//! `spikes/wasm-cdd/assets/dump.R` (card F4).

mod common;

use co_poly::{
    canonicalize_h, h_to_v, solve_lp, v_to_h, HRep, Lp, LpStatus, Rational, RowFate, Sense, VRep,
};
use common::*;
use serde_json::Value;

fn reference() -> Value {
    serde_json::from_str(&std::fs::read_to_string(data_dir().join("rcdd_reference.json")).unwrap())
        .unwrap()
}

fn corpus_case(cid: &str) -> Value {
    let p = repo_root().join(format!("corpus/cases/{cid}.expected.json"));
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn ints(v: &Value) -> Vec<i64> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_i64().unwrap())
        .collect()
}

#[test]
fn ivtern_h_to_v_is_row_for_row_rcdd() {
    for side in ["min", "max"] {
        let h = HRep::from_ine(
            &std::fs::read_to_string(data_dir().join(format!("ivtern_{side}.ine"))).unwrap(),
        )
        .unwrap();
        assert_eq!(
            (h.len(), h.dim()),
            (216, 19),
            "IV ternary dual H-rep is 216 x R^19"
        );
        let want = VRep::from_ext(
            &std::fs::read_to_string(data_dir().join(format!("ivtern_{side}.rcdd.ext"))).unwrap(),
        )
        .unwrap();
        let got = h_to_v(&h).unwrap();
        assert_eq!(got.points().count(), 165, "{side}: vertices");
        assert_eq!(got.rays().count(), 108, "{side}: rays");
        assert_eq!(got.lines().count(), 3, "{side}: lines");
        assert_eq!(got, want, "{side}: differs from rcdd::scdd");
    }
}

/// Normalise a row (flag column excluded) by the absolute value of its first nonzero entry, so
/// rows that are positive multiples of each other compare equal.
fn row_class(r: &[Rational]) -> Vec<Rational> {
    match r.iter().find(|x| !x.is_zero()) {
        Some(f) => {
            let f = f.abs();
            r.iter().map(|x| x / &f).collect()
        }
        None => r.to_vec(),
    }
}

/// `rcdd::redundant` parity. Both give the same canonical rows and the same implicit
/// linearities. When the input contains duplicate rows, which copy survives (and hence the
/// exact `redundant` index set and row order) can differ between this cddlib and the older one
/// bundled in rcdd 1.6.1, so input rows are compared through their contents: the classes of
/// kept rows (up to positive scaling) agree, every class is kept once, and every row we drop
/// is either redundant or a duplicate of a row with the same class.
#[test]
fn redundant_matches_rcdd() {
    use std::collections::BTreeSet;
    let r = reference();
    let mut n = 0;
    let mut same_index_sets = 0;
    for case in r["cases"].as_array().unwrap() {
        let cid = case["case"].as_str().unwrap();
        let d = corpus_case(cid);
        for side in ["min", "max"] {
            let h = HRep::from_rcdd_rows(&str_rows(&d["dual"][side]["hrep"]["rows"])).unwrap();
            let c = canonicalize_h(&h).unwrap();
            let want = &case[side]["redundant"];
            let ours = rcdd_rows_q(&c.rep.to_rcdd_rows());
            let theirs = rcdd_rows_q(&str_rows(&want["output"]));
            assert_eq!(
                ours.len(),
                theirs.len(),
                "{cid}/{side}: canonical row count"
            );
            assert_eq!(
                as_set(ours.clone()),
                as_set(theirs.clone()),
                "{cid}/{side}: canonical rows"
            );
            let one_based =
                |s: &BTreeSet<usize>| -> Vec<i64> { s.iter().map(|&i| i as i64 + 1).collect() };
            assert_eq!(
                one_based(&c.implied_linearity),
                ints(&want["implied_linearity"]),
                "{cid}/{side}: implied linearity"
            );
            if one_based(&c.redundant) == ints(&want["redundant"]) {
                same_index_sets += 1;
            }
            let class = |i: usize| row_class(&h.rows()[i]);
            let rpos = ints(&want["new_position"]);
            assert_eq!(rpos.len(), c.new_position.len(), "{cid}/{side}");
            let mut kept_ours = BTreeSet::new();
            let mut kept_rcdd = BTreeSet::new();
            for (i, (fate, &rp)) in c.new_position.iter().zip(&rpos).enumerate() {
                match *fate {
                    RowFate::Kept(k) => {
                        assert_eq!(ours[k][1..], h.rows()[i][..], "{cid}/{side}: row {i} moved");
                        assert!(kept_ours.insert(class(i)), "{cid}/{side}: class kept twice");
                    }
                    RowFate::Removed => {}
                    RowFate::DuplicateOf(k) => {
                        assert_eq!(class(i), class(k), "{cid}/{side}: row {i} vs {k}")
                    }
                }
                if rp > 0 {
                    assert_eq!(
                        theirs[rp as usize - 1][1..],
                        h.rows()[i][..],
                        "{cid}/{side}: rcdd row {i}"
                    );
                    kept_rcdd.insert(class(i));
                }
            }
            assert_eq!(kept_ours, kept_rcdd, "{cid}/{side}: kept row classes");
            assert_eq!(kept_ours.len(), ours.len(), "{cid}/{side}");
            n += 1;
        }
    }
    assert_eq!(n, 10);
    eprintln!("identical redundant index sets for {same_index_sets} of {n} H-representations");
}

/// V→H of `two_ivs` (276 generators in R^17) takes minutes in cddlib and in rcdd alike, so it
/// only runs in the ignored test below.
const SLOW_V_TO_H: &str = "two_ivs";

#[test]
fn v_to_h_matches_rcdd() {
    v_to_h_check(|cid| cid != SLOW_V_TO_H, 8);
}

#[test]
#[ignore = "slow (minutes): V to H of two_ivs; run with --ignored"]
fn v_to_h_matches_rcdd_two_ivs() {
    v_to_h_check(|cid| cid == SLOW_V_TO_H, 2);
}

fn v_to_h_check(select: impl Fn(&str) -> bool, expected: usize) {
    let r = reference();
    let mut n = 0;
    for case in r["cases"].as_array().unwrap() {
        let cid = case["case"].as_str().unwrap();
        if !select(cid) {
            continue;
        }
        for side in ["min", "max"] {
            let want = &case[side]["v_to_h"];
            let v = VRep::from_rcdd_rows(&str_rows(&want["input"])).unwrap();
            let h = v_to_h(&v).unwrap();
            assert_eq!(
                rcdd_rows_q(&h.to_rcdd_rows()),
                rcdd_rows_q(&str_rows(&want["output"])),
                "{cid}/{side}: V to H differs from rcdd::scdd"
            );
            n += 1;
        }
    }
    assert_eq!(n, expected);
}

fn opt_vec(v: &Value) -> Option<Vec<Rational>> {
    v.as_array().map(|a| a.iter().map(q).collect())
}

#[test]
fn lpcdd_matches_rcdd() {
    let r = reference();
    let mut n = 0;
    for case in r["cases"].as_array().unwrap() {
        let cid = case["case"].as_str().unwrap();
        let d = corpus_case(cid);
        let rm = qmat(&d["R"]);
        let obj: Vec<Rational> = std::iter::once(Rational::zero())
            .chain(qvec(&d["c0"]))
            .collect();
        for (k, pt) in case["lp"].as_array().unwrap().iter().enumerate() {
            let region = primal_region(&rm, &qvec(&pt["p"]));
            for key in ["min", "max"] {
                let want = &pt[key];
                let sense = if want["minimize"].as_bool().unwrap() {
                    Sense::Minimize
                } else {
                    Sense::Maximize
                };
                let lp = Lp::new(region.clone(), obj.clone(), sense).unwrap();
                let got = solve_lp(&lp).unwrap();
                let status = match got.status {
                    LpStatus::Optimal => "Optimal",
                    LpStatus::Inconsistent => "Inconsistent",
                    s => panic!("{cid} point {k}: unexpected status {s:?}"),
                };
                let ctx = format!("{cid} point {k} {key}");
                assert_eq!(status, want["solution_type"].as_str().unwrap(), "{ctx}");
                assert_eq!(
                    got.optimum,
                    want["optimal_value"].as_str().map(|s| s.parse().unwrap()),
                    "{ctx}: optimum"
                );
                assert_eq!(
                    got.primal,
                    opt_vec(&want["primal_solution"]),
                    "{ctx}: primal"
                );
                assert_eq!(got.dual, opt_vec(&want["dual_solution"]), "{ctx}: dual");
                assert_eq!(
                    got.dual_direction,
                    opt_vec(&want["dual_direction"]),
                    "{ctx}: dual direction"
                );
                assert_eq!(
                    got.primal_direction,
                    opt_vec(&want["primal_direction"]),
                    "{ctx}: primal direction"
                );
                n += 1;
            }
        }
    }
    assert_eq!(n, 34);
}
