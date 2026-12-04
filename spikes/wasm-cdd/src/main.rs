//! `spike <input.ine> <output.ext> [reps]`
//! Runs the backend selected at build time `reps` times (default 5) and prints one JSON
//! line with the median and minimum wall time of the enumeration step.
use std::time::Instant;
use wasm_cdd_spike::*;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 3 {
        eprintln!("usage: spike <input.ine> <output.ext> [reps]");
        std::process::exit(2);
    }
    let reps: usize = a.get(3).map_or(5, |s| s.parse().unwrap());
    let backend = backend_name();
    let mut times = Vec::new();

    #[cfg(any(feature = "cdd-mini", feature = "cdd-gmp"))]
    let nrows = {
        let text = std::fs::read_to_string(&a[1]).expect("read input");
        let h = parse_ine(&text).expect("parse input");
        let mut last = None;
        for _ in 0..reps {
            let t = Instant::now();
            let v = enumerate(&h).expect("cddlib failed");
            times.push(t.elapsed().as_secs_f64());
            last = Some(v);
        }
        let v = last.unwrap();
        std::fs::write(&a[2], write_ext(&v, &h.name)).expect("write output");
        v.rows.len()
    };

    #[cfg(any(feature = "lrs-gmp", feature = "lrs-mini"))]
    let nrows = {
        for _ in 0..reps {
            let _ = std::fs::remove_file(&a[2]);
            let t = Instant::now();
            run_lrs(&a[1], &a[2]).expect("lrs failed");
            times.push(t.elapsed().as_secs_f64());
        }
        0usize // counted by compare.py from the .ext file
    };

    times.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let med = times[times.len() / 2];
    println!(
        "{{\"backend\":\"{backend}\",\"input\":\"{}\",\"reps\":{reps},\"median_s\":{med:.6},\"min_s\":{:.6},\"rows\":{nrows}}}",
        a[1], times[0]
    );
}
