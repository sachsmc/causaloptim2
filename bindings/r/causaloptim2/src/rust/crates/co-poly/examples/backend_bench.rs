//! Backend benchmark for card P2 (`spec/decisions/backend-selection.md`): cddlib vs lrslib
//! H→V, with and without redundancy removal, on the corpus dual H-representations, the
//! IV-ternary stretch case and synthetic families (simple large-output polytopes and
//! degenerate 0/1 polytopes). Writes one JSON line per instance.
//!
//! ```sh
//! cargo run --release -p co-poly --features lrs --example backend_bench -- OUT.jsonl [FILTER]
//! ```
//!
//! Times are per-thread CPU seconds (`CLOCK_THREAD_CPUTIME_ID`, so other load on a shared
//! machine inflates them far less than wall time), the minimum over repetitions: at least 3,
//! and more until 0.3 s of CPU time is spent per measurement (one run for runs over 5 s).
//! Every lrslib result is checked against cddlib's with `VRep::equivalent`.
//!
//! Per instance: `auto_s` (the production path `h_to_v_with(Auto, Duplicates)`), each backend
//! on the stored matrix (`cdd_s`, `lrs_s`), after duplicate-row removal (`*_dedup_s`, what the
//! production path hands to the chosen backend) and after full redundancy removal
//! (`canonicalize_s`, `*_reduced_s`), plus the selection features. `FEATURES_ONLY=1` writes the
//! features alone. `crates/co-poly/tools/fit_backend_rule.py` fits `co_poly::choose` to the
//! output.

use std::io::Write as _;
use std::path::Path;

use co_poly::{
    h_to_v_with, BackendChoice, Cdd, HFeatures, HRep, Lrs, PolyBackend, Rational, Redundancy,
};
use num_bigint::BigInt;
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

fn q(x: i64) -> Rational {
    Rational::from(x)
}

/// Deterministic generator (splitmix64).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn int(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
}

/// `m` random facets `a·x <= K` with integer `a` in `[-r, r]^d`, plus the box `|x_i| <= 4K`
/// (bounded; a simple polytope with probability 1 for large `r`).
fn random_polytope(d: usize, m: usize, r: i64, seed: u64) -> HRep {
    let mut g = Rng(seed);
    let k = 1000;
    let mut rows = Vec::new();
    while rows.len() < m {
        let a: Vec<i64> = (0..d).map(|_| g.int(-r, r)).collect();
        if a.iter().all(|&x| x == 0) {
            continue;
        }
        rows.push(
            std::iter::once(q(k))
                .chain(a.iter().map(|&x| q(-x)))
                .collect(),
        );
    }
    for i in 0..d {
        for s in [1, -1] {
            let mut row = vec![q(0); d + 1];
            row[0] = q(4 * k * r.max(1));
            row[i + 1] = q(s);
            rows.push(row);
        }
    }
    HRep::new(d, rows, []).unwrap()
}

/// Polar of the cyclic polytope `C(m, d)` (moment curve at `t = 1..m`, centred): a simple
/// polytope with `m` facets and as many vertices as `C(m, d)` has facets.
fn cyclic_polar(d: usize, m: usize) -> HRep {
    let pts: Vec<Vec<BigInt>> = (1..=m)
        .map(|t| (1..=d as u32).map(|k| BigInt::from(t).pow(k)).collect())
        .collect();
    // centroid * m (integer), points scaled by m so that p - c is integral
    let c: Vec<BigInt> = (0..d).map(|k| pts.iter().map(|p| &p[k]).sum()).collect();
    let rows = pts
        .iter()
        .map(|p| {
            // 1 - (m p - c)·y >= 0
            std::iter::once(q(1))
                .chain((0..d).map(|k| Rational::from(-(&p[k] * m - &c[k]))))
                .collect()
        })
        .collect();
    HRep::new(d, rows, []).unwrap()
}

/// The Birkhoff polytope `B_n` (doubly stochastic `n x n` matrices): `x >= 0`, row and
/// column sums 1. Degenerate 0/1: `n!` vertices, each on `n^2 - n` facets... of dimension
/// `(n-1)^2`.
fn birkhoff(n: usize) -> HRep {
    let d = n * n;
    let mut rows = Vec::new();
    let mut lin = Vec::new();
    for i in 0..d {
        let mut r = vec![q(0); d + 1];
        r[i + 1] = q(1);
        rows.push(r);
    }
    for i in 0..n {
        let mut r = vec![q(0); d + 1];
        r[0] = q(-1);
        for j in 0..n {
            r[i * n + j + 1] = q(1);
        }
        lin.push(rows.len());
        rows.push(r);
        let mut c = vec![q(0); d + 1];
        c[0] = q(-1);
        for j in 0..n {
            c[j * n + i + 1] = q(1);
        }
        lin.push(rows.len());
        rows.push(c);
    }
    HRep::new(d, rows, lin).unwrap()
}

/// Hypersimplex-like 0/1 polytope `{x in [0,1]^d : sum x = k}` plus random 0/1 cuts
/// `sum_{i in S} x_i <= |S|/2`: degenerate, unit coefficients.
fn cut_cube(d: usize, cuts: usize, seed: u64) -> HRep {
    let mut g = Rng(seed);
    let mut rows = Vec::new();
    for i in 0..d {
        let mut lo = vec![q(0); d + 1];
        lo[i + 1] = q(1);
        rows.push(lo);
        let mut hi = vec![q(0); d + 1];
        hi[0] = q(1);
        hi[i + 1] = q(-1);
        rows.push(hi);
    }
    for _ in 0..cuts {
        let s: Vec<usize> = (0..d).filter(|_| g.next().is_multiple_of(2)).collect();
        if s.len() < 2 {
            continue;
        }
        let mut r = vec![q(0); d + 1];
        r[0] = q((s.len() / 2) as i64);
        for &i in &s {
            r[i + 1] = q(-1);
        }
        rows.push(r);
    }
    HRep::new(d, rows, []).unwrap()
}

fn corpus(root: &Path) -> Vec<(String, String, HRep)> {
    let mut out = Vec::new();
    let dir = root.join("corpus/cases");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".expected.json"))
        .collect();
    files.sort();
    for p in files {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        if v["status"] != "ok" {
            continue;
        }
        let case = v["case"].as_str().unwrap().to_string();
        for side in ["min", "max"] {
            let rows: Vec<Vec<String>> = v["dual"][side]["hrep"]["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    r.as_array()
                        .unwrap()
                        .iter()
                        .map(|x| x.as_str().unwrap().to_string())
                        .collect()
                })
                .collect();
            out.push((
                format!("corpus/{case}/{side}"),
                "corpus".into(),
                HRep::from_rcdd_rows(&rows).unwrap(),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cyclic_generator_does_not_wrap_large_powers() {
        let h = cyclic_polar(16, 20);
        let sum: BigInt = (1..=20).map(|t| BigInt::from(t).pow(16)).sum();
        let expected = -(BigInt::from(20).pow(16) * 20u32 - sum);
        assert!(expected.bits() > 63);
        assert_eq!(h.rows()[19][16], Rational::from(expected));
        assert_eq!(HFeatures::of(&h).effective_dim, 16);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out_path = args
        .get(1)
        .expect("usage: backend_bench OUT.jsonl [FILTER]");
    let filter = args.get(2).cloned().unwrap_or_default();
    let skip_lrs_over: f64 = std::env::var("SKIP_LRS_OVER")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(f64::INFINITY);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");

    let mut instances = corpus(&root);
    for side in ["min", "max"] {
        let h = HRep::from_ine(
            &std::fs::read_to_string(data.join(format!("ivtern_{side}.ine"))).unwrap(),
        )
        .unwrap();
        instances.push((format!("stretch/ivtern/{side}"), "stretch".into(), h));
    }
    for (d, m) in [
        (4, 20),
        (5, 20),
        (5, 30),
        (6, 20),
        (6, 30),
        (6, 40),
        (7, 24),
        (7, 30),
        // high dimension, few facets (small output)
        (10, 14),
        (12, 16),
        (14, 18),
        (16, 20),
    ] {
        instances.push((
            format!("cyclic_polar/d{d}_m{m}"),
            "simple".into(),
            cyclic_polar(d, m),
        ));
    }
    for (d, m) in [
        (4, 40),
        (5, 40),
        (6, 30),
        (6, 50),
        (7, 40),
        (8, 30),
        (8, 40),
        (9, 30),
        (11, 4),
        (12, 4),
        (13, 4),
    ] {
        instances.push((
            format!("random/d{d}_m{m}"),
            "simple".into(),
            random_polytope(d, m, 1000, (d * 1000 + m) as u64),
        ));
    }
    for n in [3, 4, 5, 6] {
        instances.push((format!("birkhoff/n{n}"), "degenerate01".into(), birkhoff(n)));
    }
    for (d, c) in [(8, 10), (10, 15), (12, 20), (14, 20)] {
        instances.push((
            format!("cut_cube/d{d}_c{c}"),
            "degenerate01".into(),
            cut_cube(d, c, (d * 100 + c) as u64),
        ));
    }

    let mut f = std::fs::File::create(out_path).unwrap();
    let features_only = std::env::var("FEATURES_ONLY").is_ok_and(|v| v == "1");
    for (name, family, h) in instances {
        if !name.contains(&filter) {
            continue;
        }
        let feats = HFeatures::of(&h);
        let hd = h.without_duplicate_rows();
        let feats_dedup = HFeatures::of(&hd);
        if features_only {
            // FEATURES_ONLY=1: the selection features alone (no timing), e.g. to re-fit the
            // rule after a change to `HFeatures` without re-running the benchmark
            let rec = json!({
                "instance": name,
                "family": family,
                "features": feats,
                "rows": h.len(),
                "rows_after_duplicates": hd.len(),
                "features_after_duplicates": feats_dedup,
                "auto_backend": co_poly::choose(&feats_dedup),
            });
            println!("{rec}");
            writeln!(f, "{rec}").unwrap();
            continue;
        }
        // progress on stderr (some instances take minutes per phase)
        let phase = |p: &str| eprintln!("{name}: {p} (cpu {:.1} s)", cpu());
        phase("auto");
        let (t_auto, (va, en)) =
            time(|| h_to_v_with(&h, BackendChoice::Auto, Redundancy::Duplicates).unwrap());
        phase("cddlib");
        let (t_cdd, vc) = time(|| Cdd.h_to_v(&h).unwrap());
        assert!(
            va.equivalent(&vc),
            "{name}: the production path differs from cddlib"
        );
        phase("canonicalize");
        let (t_canon, canon) = time(|| Cdd.canonicalize_h(&h).unwrap());
        let hr = canon.rep;
        if let Ok(dir) = std::env::var("DUMP_INE") {
            // DUMP_INE=DIR: write the stored and the reduced matrix as cdd .ine files
            let stem = name.replace('/', "_");
            std::fs::write(Path::new(&dir).join(format!("{stem}.ine")), h.to_ine(&name)).unwrap();
            std::fs::write(
                Path::new(&dir).join(format!("{stem}.red.ine")),
                hr.to_ine(&name),
            )
            .unwrap();
        }
        phase("cddlib (reduced)");
        let (t_cdd_red, vcr) = time(|| Cdd.h_to_v(&hr).unwrap());
        assert!(
            vcr.equivalent(&vc),
            "{name}: redundancy removal changed the polyhedron"
        );
        let est_skip = t_cdd * 50.0 > skip_lrs_over;
        // both backends on the matrix the production path enumerates (after duplicate-row
        // removal); the same as on the stored matrix when it has no duplicates
        let dedup = hd.len() < h.len();
        let t_cdd_dedup = if dedup {
            phase("cddlib (no duplicates)");
            let (t, v) = time(|| Cdd.h_to_v(&hd).unwrap());
            assert!(
                v.equivalent(&vc),
                "{name}: duplicate removal changed the polyhedron"
            );
            t
        } else {
            t_cdd
        };
        let (t_lrs, t_lrs_red, t_lrs_dedup, arith) = if est_skip {
            (None, None, None, None)
        } else {
            phase("lrslib");
            let (t_lrs, (vl, a)) = time(|| Lrs.h_to_v_arith(&h).unwrap());
            assert!(vl.equivalent(&vc), "{name}: lrslib differs from cddlib");
            phase("lrslib (reduced)");
            let (t_lrs_red, vlr) = time(|| Lrs.h_to_v(&hr).unwrap());
            assert!(vlr.equivalent(&vc), "{name}: lrslib (reduced) differs");
            let t_lrs_dedup = if dedup {
                phase("lrslib (no duplicates)");
                let (t, v) = time(|| Lrs.h_to_v(&hd).unwrap());
                assert!(v.equivalent(&vc), "{name}: lrslib (no duplicates) differs");
                t
            } else {
                t_lrs
            };
            (
                Some(t_lrs),
                Some(t_lrs_red),
                Some(t_lrs_dedup),
                Some(format!("{a:?}")),
            )
        };
        let rec = json!({
            "instance": name,
            "family": family,
            "cyclic_exact": true,
            "features": feats,
            "rows": h.len(),
            "rows_after_duplicates": hd.len(),
            "features_after_duplicates": feats_dedup,
            "auto_backend": en.backend,
            "auto_s": t_auto,
            "rows_after_redundancy_removal": hr.len(),
            "vertices": vc.points().count(),
            "rays": vc.rays().count(),
            "lines": vc.lines().count(),
            "cdd_s": t_cdd,
            "cdd_dedup_s": t_cdd_dedup,
            "canonicalize_s": t_canon,
            "cdd_reduced_s": t_cdd_red,
            "lrs_s": t_lrs,
            "lrs_dedup_s": t_lrs_dedup,
            "lrs_reduced_s": t_lrs_red,
            "lrs_arithmetic": arith,
        });
        println!("{rec}");
        writeln!(f, "{rec}").unwrap();
    }
}
