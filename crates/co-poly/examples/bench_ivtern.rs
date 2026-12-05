//! IV-ternary H→V benchmark (card E3 acceptance: co-poly H→V time ≤ rcdd `scdd`).
//!
//! ```sh
//! cargo run --release -p co-poly --example bench_ivtern [-- REPS]
//! Rscript crates/co-poly/tools/rcdd_bench_ivtern.R [REPS]   # the rcdd side, same inputs
//! ```
//!
//! Input: the two dual H-representations of "IV ternary Z and X" (216 inequalities in R^19),
//! `tests/data/ivtern_{min,max}.ine`. Each timed call is the public [`co_poly::h_to_v`]: rational
//! strings in, cddlib double description (lexmin), generator matrix back as [`co_poly::VRep`]
//! (parsing the input file is not timed). One untimed warm-up call per side, then the median
//! of `REPS` (default 7) runs. The output is checked against rcdd's `*.rcdd.ext` every run.

use std::time::Instant;

use co_poly::{h_to_v, HRep, VRep};

fn main() {
    let reps: usize = std::env::args()
        .nth(1)
        .map(|s| s.parse().expect("REPS must be a positive integer"))
        .unwrap_or(7);
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    println!(
        "co-poly {} (cddlib {}), {reps} runs per side",
        env!("CARGO_PKG_VERSION"),
        co_poly::cdd_arithmetic()
    );
    for side in ["min", "max"] {
        let h = HRep::from_ine(
            &std::fs::read_to_string(data.join(format!("ivtern_{side}.ine"))).unwrap(),
        )
        .unwrap();
        let want = VRep::from_ext(
            &std::fs::read_to_string(data.join(format!("ivtern_{side}.rcdd.ext"))).unwrap(),
        )
        .unwrap();
        assert_eq!(
            h_to_v(&h).unwrap(),
            want,
            "warm-up output differs from rcdd"
        );
        let mut t: Vec<f64> = (0..reps)
            .map(|_| {
                let t0 = Instant::now();
                let v = h_to_v(&h).unwrap();
                let dt = t0.elapsed().as_secs_f64();
                assert_eq!(v, want);
                dt
            })
            .collect();
        t.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!(
            "ivtern_{side}: H {}x{} -> {} generators; median {:.3} s (min {:.3}, max {:.3})",
            h.len(),
            h.dim(),
            want.len(),
            t[t.len() / 2],
            t[0],
            t[t.len() - 1]
        );
    }
}
