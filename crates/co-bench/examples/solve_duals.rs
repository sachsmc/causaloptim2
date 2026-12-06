//! Card P2 evidence (`spec/decisions/backend-selection.md`): cddlib vs lrslib on the dual
//! H-representations that `co_bounds::solve` actually enumerates (2.0's construction, with
//! column merging), as opposed to the stored 1.x matrices that `co-poly`'s `backend_bench`
//! times. One JSON line per corpus case and side, in `backend_bench`'s format (family
//! `corpus-solve`), so `crates/co-poly/tools/fit_backend_rule.py` reads both.
//!
//! ```sh
//! cargo run --release -p co-bench --features lrs --example solve_duals -- OUT.jsonl [FILTER]
//! ```
//!
//! Times are per-thread CPU seconds, the minimum over repetitions (at least 3, and more until
//! 0.3 s is spent; one run over 5 s). Every lrslib result is checked against cddlib's.

use std::io::Write as _;
use std::path::PathBuf;

use co_bench::repo_root;
use co_bounds::{solve, CddBackend, HMatrix, Redundancy, SolveOptions};
use co_model::Model;
use co_poly::{h_to_v_with, BackendChoice, Cdd, HFeatures, HRep, Lrs, PolyBackend, Rational};
use serde_json::{json, Value};

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

extern "C" {
    fn clock_gettime(clk: i32, ts: *mut Timespec) -> i32;
}

/// Per-thread CPU time in seconds (Linux `CLOCK_THREAD_CPUTIME_ID`).
fn cpu() -> f64 {
    let mut ts = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: valid out-pointer; clock id 3 = CLOCK_THREAD_CPUTIME_ID on Linux.
    unsafe { clock_gettime(3, &mut ts) };
    ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9
}

fn time<T>(mut f: impl FnMut() -> T) -> (f64, T) {
    let mut best = f64::INFINITY;
    let mut spent = 0.0;
    let mut reps = 0;
    loop {
        let t0 = cpu();
        let r = f();
        let dt = cpu() - t0;
        best = best.min(dt);
        spent += dt;
        reps += 1;
        if dt > 5.0 || (reps >= 3 && spent >= 0.3) || reps >= 200 {
            return (best, r);
        }
    }
}

fn to_hrep(h: &HMatrix) -> HRep {
    HRep::new(
        h.dim,
        h.rows
            .iter()
            .map(|r| r.iter().cloned().map(Rational::from).collect())
            .collect(),
        h.linearity.iter().copied(),
    )
    .unwrap()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out_path = args.get(1).expect("usage: solve_duals OUT.jsonl [FILTER]");
    let filter = args.get(2).cloned().unwrap_or_default();
    let root = repo_root();
    let dir = root.join("corpus/cases");
    let fixtures = root.join("crates/co-bounds/tests/data");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".expected.json"))
        .collect();
    paths.sort();
    let mut f = std::fs::File::create(out_path).unwrap();
    for p in paths {
        let exp: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let id = exp["case"].as_str().unwrap().to_string();
        if !id.contains(&filter) {
            continue;
        }
        let cobound = match exp["model"]["cobound"].as_str() {
            Some(c) => dir.join(c),
            None => fixtures.join(format!("{id}.cobound")),
        };
        if !cobound.exists() {
            continue;
        }
        let m = Model::from_path(&cobound).unwrap();
        let opts = SolveOptions {
            hidden: co_bounds::hidden::from_extensions(&m),
            redundancy: Redundancy::None,
            ..SolveOptions::default()
        };
        let Ok(s) = solve(&m, &opts, &CddBackend) else {
            continue; // expected-error cases
        };
        for (side, d) in [("min", &s.lower), ("max", &s.upper)] {
            let h = to_hrep(&d.problem.h);
            let hd = h.without_duplicate_rows();
            let feats = HFeatures::of(&h);
            let feats_dedup = HFeatures::of(&hd);
            let (t_auto, (va, en)) = time(|| {
                h_to_v_with(&h, BackendChoice::Auto, co_poly::Redundancy::Duplicates).unwrap()
            });
            let (t_cdd, vc) = time(|| Cdd.h_to_v(&h).unwrap());
            assert!(va.equivalent(&vc), "{id}/{side}: auto differs from cddlib");
            let (t_cdd_dedup, vcd) = time(|| Cdd.h_to_v(&hd).unwrap());
            assert!(vcd.equivalent(&vc), "{id}/{side}: duplicates");
            let (t_lrs, vl) = time(|| Lrs.h_to_v(&h).unwrap());
            assert!(
                vl.equivalent(&vc),
                "{id}/{side}: lrslib differs from cddlib"
            );
            let (t_lrs_dedup, vld) = time(|| Lrs.h_to_v(&hd).unwrap());
            assert!(
                vld.equivalent(&vc),
                "{id}/{side}: lrslib (no duplicates) differs"
            );
            let rec = json!({
                "instance": format!("solve/{id}/{side}"),
                "family": "corpus-solve",
                "features": feats,
                "rows": h.len(),
                "rows_after_duplicates": hd.len(),
                "features_after_duplicates": feats_dedup,
                "auto_backend": en.backend,
                "auto_s": t_auto,
                "vertices": vc.points().count(),
                "rays": vc.rays().count(),
                "lines": vc.lines().count(),
                "cdd_s": t_cdd,
                "cdd_dedup_s": t_cdd_dedup,
                "lrs_s": t_lrs,
                "lrs_dedup_s": t_lrs_dedup,
            });
            println!("{rec}");
            writeln!(f, "{rec}").unwrap();
        }
    }
}
