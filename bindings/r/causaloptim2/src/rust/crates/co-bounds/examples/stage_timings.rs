//! Stage timings of `co_bounds::solve` on corpus cases (informational; card P1 owns the
//! gates). Usage: `cargo run -p co-bounds --release --features cdd --example stage_timings
//! [case …]` (default: every corpus case with a `.cobound` file).

use std::path::Path;

use co_bounds::{solve, CddBackend, SolveOptions};
use co_model::Model;

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/cases");
    let mut ids: Vec<String> = std::env::args().skip(1).collect();
    if ids.is_empty() {
        let mut v: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| {
                let n = e.unwrap().file_name().to_string_lossy().to_string();
                n.strip_suffix(".cobound").map(str::to_string)
            })
            .collect();
        v.sort();
        ids = v;
    }
    println!("case,compile_ms,lower_ms,upper_ms,observable_ms,total_ms,terms_lower,terms_upper");
    for id in ids {
        let m = Model::from_path(dir.join(format!("{id}.cobound"))).unwrap();
        match solve(&m, &SolveOptions::default(), &CddBackend) {
            Ok(s) => {
                let t = s.timings;
                let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
                println!(
                    "{id},{:.3},{:.3},{:.3},{:.3},{:.3},{},{}",
                    ms(t.compile),
                    ms(t.enumerate_lower),
                    ms(t.enumerate_upper),
                    ms(t.observable_constraints),
                    ms(t.total),
                    s.result.lower.terms.len(),
                    s.result.upper.terms.len()
                );
            }
            Err(e) => println!("{id},error,{}", e.codes().join(" ")),
        }
    }
}
