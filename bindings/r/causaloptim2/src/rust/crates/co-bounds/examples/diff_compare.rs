//! Differential-run comparer (card E6): one co-bounds solve against causaloptim 1.1.0 reference
//! data, printed as one JSON object.
//!
//! ```text
//! cargo run --release -p co-bounds --example diff_compare -- <model.cobound> <expected.json>
//! ```
//!
//! `expected.json` is written by `corpus/tools/diff_driver.R` (the corpus format). The model may
//! differ from the one the expected data were made from only in its query (triage re-runs 1.x
//! on the parent-normal form of the query). Fields:
//!
//! * `solve`: whether co-bounds solves the model, diagnostic codes, the expanded query
//!   (parent-normal form), term counts and time;
//! * `compare` (1.x ok and solved): the corpus comparison (term sets modulo the observable
//!   identities, exact values and active terms at the 20 sample points, observable constraints);
//! * `model` (1.x ok and solved): response types, `P` and α against the 1.x `q` variables, `R`
//!   and `c0`;
//! * `lp`: at each sample point, whether co-bounds' bounds equal the exact primal LP optimum of
//!   its own problem, and whether 1.x's stored bounds equal the LP optimum of the 1.x problem.

#[path = "../tests/common/mod.rs"]
mod common;

use std::time::Instant;

use co_bounds::num;
use co_bounds::{solve, CddBackend, SolveOptions};
use co_model::Model;
use serde_json::{json, Value};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: diff_compare <model.cobound> <expected.json> [--no-lp] [--no-observables] [--prune]");
        std::process::exit(2);
    }
    let no_lp = args.iter().any(|a| a == "--no-lp");
    let no_observables = args.iter().any(|a| a == "--no-observables");
    let with_prune = args.iter().any(|a| a == "--prune");
    let model = match Model::from_path(&args[0]) {
        Ok(m) => m,
        Err(e) => {
            println!(
                "{}",
                json!({"solve": {"ok": false, "codes": ["load"], "message": e.to_string()}})
            );
            return;
        }
    };
    let exp: Value =
        serde_json::from_str(&std::fs::read_to_string(&args[1]).expect("read expected.json"))
            .expect("expected.json is JSON");
    let status_1x = exp["status"].as_str().unwrap_or("").to_string();
    let t = Instant::now();
    let opts = SolveOptions {
        observable_constraints: !no_observables,
        // The recorded differential runs predate P3's LP dominance pruning, which is impractically slow on
        // problems with tens of thousands of terms; 1.x's own (syntactic) pruning is what the term sets
        // are compared with. Pass `--prune` to solve with the default P3 pruning.
        prune: with_prune,
        ..SolveOptions::default()
    };
    let res = solve(&model, &opts, &CddBackend);
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    let mut out = json!({"status_1x": status_1x});
    let s = match res {
        Err(e) => {
            out["solve"] = json!({
                "ok": false,
                "codes": e.codes(),
                "message": e.to_string(),
                "ms": ms,
            });
            println!("{out}");
            return;
        }
        Ok(s) => s,
    };
    out["solve"] = json!({
        "ok": true,
        "codes": s.diagnostics.iter().map(|d| d.code.clone()).collect::<Vec<_>>(),
        "query_expanded": s.result.query_expanded,
        "terms": [s.result.lower.terms.len(), s.result.upper.terms.len()],
        "n_types": s.compiled.types.n_types,
        "n_cols": s.compiled.problem().n_cols(),
        "sharpness": s.result.sharpness.label,
        "ms": ms,
    });
    let pts = exp["sample_points"].as_array().cloned().unwrap_or_default();
    // whether co-bounds' bounds are exactly [0, 0] at every 1.x sample point (1.x prints empty
    // bounds when the objective is identically zero)
    let zero = num::zero();
    out["objective_is_zero"] = json!(s
        .compiled
        .full
        .objective
        .as_ref()
        .is_some_and(|o| o.alpha.iter().all(|a| a.0 == zero)));
    out["zero_at_points"] = json!(
        !pts.is_empty()
            && pts.iter().all(|pt| {
                let m = common::point_map(&exp, pt);
                let get = |x: &str| m.get(x).cloned();
                s.result.lower.eval(&get).is_ok_and(|v| v.value == zero)
                    && s.result.upper.eval(&get).is_ok_and(|v| v.value == zero)
            })
    );
    if status_1x == "ok" {
        let mut o = common::Outcome::default();
        common::compare(&s, &exp, &mut o);
        out["compare"] = json!({
            "parity": o.problems.is_empty(),
            "terms_equal": o.terms_equal,
            "points_equal": o.points_equal,
            "lower_equal": o.lower_equal,
            "upper_equal": o.upper_equal,
            "n_points": o.n_points,
            "constraints_equal": o.constraints_equal,
            "d_oc1": o.constraints_d_oc1,
            "d_oc2": o.constraints_d_oc2,
            "terms": o.terms,
            "points": o.points,
            "constraints": o.constraints,
            "problems": o.problems.iter().take(12).collect::<Vec<_>>(),
            "n_problems": o.problems.len(),
        });
        let mc = common::model_check(&s, &exp);
        out["model"] = json!({
            "types_2x": mc.types_2x,
            "types_1x": mc.types_1x,
            "types_equal": mc.types_equal,
            "p_equal": mc.p_equal,
            "alpha_equal": mc.alpha_equal,
            "alpha_diff": mc.alpha_diff,
        });
    }
    if !no_lp && !pts.is_empty() {
        let (mut ours_tight, mut theirs_tight, mut n, mut infeasible) = (0, 0, 0, 0);
        // the exact LP of the unmerged 1.x problem is slow for thousands of columns
        let lp_1x = status_1x == "ok" && exp["c0"].as_array().is_some_and(|c| c.len() <= 600);
        for pt in &pts {
            n += 1;
            let m = common::point_map(&exp, pt);
            let p = common::p_in_row_order(&s, &m);
            let get = |x: &str| m.get(x).cloned();
            match common::lp_bounds(&s, &p) {
                Some((lo, up)) => {
                    let (l, u) = (s.result.lower.eval(&get), s.result.upper.eval(&get));
                    if l.is_ok_and(|v| v.value == lo) && u.is_ok_and(|v| v.value == up) {
                        ours_tight += 1;
                    }
                }
                None => infeasible += 1,
            }
            if lp_1x {
                let pv: Vec<num::Q> = pt["p"].as_array().unwrap().iter().map(common::q).collect();
                if let Some((lo, up)) = common::lp_bounds_1x(&exp, &pv) {
                    if lo == common::q(&pt["lower"]) && up == common::q(&pt["upper"]) {
                        theirs_tight += 1;
                    }
                }
            }
        }
        out["lp"] = json!({
            "n": n,
            "ours_tight": ours_tight,
            "theirs_tight": if lp_1x { json!(theirs_tight) } else { Value::Null },
            "infeasible_for_ours": infeasible,
        });
    }
    println!("{out}");
}
