//! Bounded profiler for P3's original dominance algorithm; see spec/reports/pruning-performance.md.
use co_bounds::{
    dominance::prune_bound, num::Q, solve, BackendError, CddBackend, Generators, HMatrix,
    LpOutcome, PolyBackend, SolveOptions,
};
use co_model::Model;
use std::{cell::Cell, time::Instant};

struct Meter {
    calls: Cell<usize>,
    cap: usize,
}
impl PolyBackend for Meter {
    fn name(&self) -> &'static str {
        "cddlib"
    }
    fn h_to_v(&self, h: &HMatrix) -> Result<Generators, BackendError> {
        CddBackend.h_to_v(h)
    }
    fn v_to_h(&self, d: usize, p: &[Vec<Q>]) -> Result<HMatrix, BackendError> {
        CddBackend.v_to_h(d, p)
    }
    fn canonicalize_h(&self, h: &HMatrix) -> Result<HMatrix, BackendError> {
        CddBackend.canonicalize_h(h)
    }
    fn is_feasible(&self, h: &HMatrix) -> Result<bool, BackendError> {
        CddBackend.is_feasible(h)
    }
    fn lp(&self, h: &HMatrix, o: &[Q], max: bool) -> Result<LpOutcome, BackendError> {
        let count = self.calls.get();
        self.calls.set(count + 1);
        eprintln!(
            "LP {}: dim={} rows={} cells={} (base/q constraints repeated each LP)",
            count + 1,
            h.dim,
            h.rows.len(),
            h.rows.len() * (h.dim + 1)
        );
        if count >= self.cap {
            return Err(BackendError("profiler LP cap reached".into()));
        }
        let t = Instant::now();
        let ans = CddBackend.lp(h, o, max);
        eprintln!(
            "LP {} exact_cdd_and_checked_seconds={:.3}",
            count + 1,
            t.elapsed().as_secs_f64()
        );
        ans
    }
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let model = Model::from_path(&args[1]).unwrap();
    let opts = SolveOptions {
        prune: false,
        observable_constraints: !args.iter().any(|x| x == "--no-observables"),
        ..Default::default()
    };
    let t = Instant::now();
    let s = solve(&model, &opts, &CddBackend).unwrap();
    eprintln!(
        "unpruned_seconds={:.3} cols={} rows={} constraints={} terms_lower={} terms_upper={}",
        t.elapsed().as_secs_f64(),
        s.compiled.problem().n_cols(),
        s.compiled.problem().p.n_rows(),
        s.compiled.problem().constraint_rows.len(),
        s.result.lower.terms.len(),
        s.result.upper.terms.len()
    );
    let meter = Meter {
        calls: Cell::new(0),
        cap: 3,
    };
    for (name, b) in [("lower", &s.result.lower), ("upper", &s.result.upper)] {
        // Independently cap each side so a busy lower side cannot hide the
        // upper side's exact LP timings.
        meter.calls.set(0);
        let t = Instant::now();
        let result = prune_bound(b, s.compiled.problem(), &meter);
        eprintln!(
            "{name} seconds={:.3} calls={} outcome={:?}",
            t.elapsed().as_secs_f64(),
            meter.calls.get(),
            result.map(|p| p.bound.terms.len())
        );
    }
}
