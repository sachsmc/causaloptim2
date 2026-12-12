//! Random distributions of the observables, as causaloptim 1.x `sample_distribution_rational`
//! draws them (card E6): `q ~ Dirichlet(1)` over the response types, each entry floored to a
//! multiple of `1/1000`, renormalised exactly, and `p = P q`.
//!
//! 1.x (`R/causal-model.R`):
//!
//! ```r
//! sim.qs <- floor(1e3 * rdirichlet(length(obj$data$variables), alpha = 1))
//! sim.qs <- rcdd::z2q(sim.qs, rep(sum(sim.qs), length(sim.qs)))
//! res <- c(rcdd::qmatmult(obj$counterfactual_constraints$numeric$R[-1, ], matrix(sim.qs, ncol = 1)))
//! ```
//!
//! The port draws over the (unmerged) response types of [`Compiled::full`], so `q` has one entry
//! per 1.x `q` variable, and returns `q` on the merged columns too. The Dirichlet draw uses
//! independent standard exponentials `-ln U`; the uniform source is the caller's, so the points
//! are reproducible from a seed but are not R's random stream (the differential run compares at
//! 1.x's own stored points). When every floored weight is zero (possible only with more than
//! 1000 response types) the draw is repeated; 1.x divides by zero there. Probability constraints
//! (`B q ≤ d`) are not imposed: the sampler is for models whose restrictions are response-type
//! restrictions, as in 1.x.

use co_lp::Compiled;
use num_bigint::BigInt;

use crate::num::Q;

/// One sampled response-type distribution and its observable distribution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    /// Integer weights `floor(1000 · dirichlet)` per response type (`q = weights / Σ weights`).
    pub weights: Vec<u64>,
    /// `q` per (unmerged) response type.
    pub q: Vec<Q>,
    /// `q` per column of [`Compiled::problem`] (sums over the merged groups).
    pub q_merged: Vec<Q>,
    /// `p = P q`, one entry per row of [`Compiled::problem`]`.p` (observable symbols in row
    /// order).
    pub p: Vec<Q>,
}

/// Integer weights `floor(1000 · x)` for `x ~ Dirichlet(1)` of dimension `k`, redrawn while they
/// are all zero.
pub fn dirichlet_weights(k: usize, uniform: &mut dyn FnMut() -> f64) -> Vec<u64> {
    assert!(k > 0, "no response types");
    loop {
        let e: Vec<f64> = (0..k)
            .map(|_| {
                let u = uniform();
                -(u.clamp(f64::MIN_POSITIVE, 1.0)).ln()
            })
            .collect();
        let s: f64 = e.iter().sum();
        let w: Vec<u64> = e.iter().map(|x| (1000.0 * x / s).floor() as u64).collect();
        if w.iter().any(|&x| x > 0) {
            return w;
        }
    }
}

/// `q = weights / Σ weights`, exactly.
pub fn normalise(weights: &[u64]) -> Vec<Q> {
    let total: u64 = weights.iter().sum();
    assert!(total > 0, "all weights are zero");
    weights
        .iter()
        .map(|&w| Q::new(BigInt::from(w), BigInt::from(total)))
        .collect()
}

/// The observable distribution `p = P q` of a response-type distribution `q` over the columns of
/// `columns` (column `j` lists the rows where `P` has a 1).
pub fn p_of(columns: &[Vec<u32>], n_rows: usize, q: &[Q]) -> Vec<Q> {
    let mut p = vec![crate::num::zero(); n_rows];
    for (col, x) in columns.iter().zip(q) {
        for &i in col {
            p[i as usize] += x;
        }
    }
    p
}

/// A response-type distribution from `weights` (one per unmerged response type) with its merged
/// columns and observables.
pub fn sample_from_weights(compiled: &Compiled, weights: Vec<u64>) -> Sample {
    let full = &compiled.full;
    assert_eq!(weights.len(), full.n_cols(), "one weight per response type");
    let q = normalise(&weights);
    let problem = compiled.problem();
    let q_merged = match &compiled.merge {
        Some(m) if compiled.merged.is_some() => {
            let mut v = vec![crate::num::zero(); m.groups.len()];
            for (t, x) in q.iter().enumerate() {
                v[m.column_of[t]] += x;
            }
            v
        }
        _ => q.clone(),
    };
    let p = p_of(&problem.p.columns, problem.p.n_rows(), &q_merged);
    Sample {
        weights,
        q,
        q_merged,
        p,
    }
}

/// `sample_distribution_rational`: a random response-type distribution of `compiled` and its
/// observable distribution.
pub fn sample_distribution_rational(
    compiled: &Compiled,
    uniform: &mut dyn FnMut() -> f64,
) -> Sample {
    let w = dirichlet_weights(compiled.full.n_cols(), uniform);
    sample_from_weights(compiled, w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lcg(seed: u64) -> impl FnMut() -> f64 {
        let mut s = seed;
        move || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((s >> 11) as f64 + 0.5) / (1u64 << 53) as f64
        }
    }

    #[test]
    fn weights_floor_to_thousandths_and_normalise_exactly() {
        let mut u = lcg(1);
        for k in [1usize, 2, 16, 4096] {
            let w = dirichlet_weights(k, &mut u);
            let s: u64 = w.iter().sum();
            assert!(s > 0 && s <= 1000, "k = {k}: sum {s}");
            let q = normalise(&w);
            let total: Q = q.iter().sum();
            assert_eq!(total, crate::num::one());
        }
    }

    #[test]
    fn iv_sample_is_a_conditional_distribution() {
        let m = co_model::Model::from_json_str(
            r#"{"schema_version": "1.0.0",
            "variables": [{"name": "Z", "levels": 2}, {"name": "X", "levels": 2}, {"name": "Y", "levels": 2}],
            "edges": [{"from": "Z", "to": "X"}, {"from": "X", "to": "Y"}],
            "latent_sets": [{"members": ["X", "Y"]}], "query": "ATE(X -> Y)"}"#,
        )
        .unwrap();
        let c = co_lp::compile(&m, &co_lp::CompileOptions::default()).unwrap();
        let mut u = lcg(7);
        let s = sample_distribution_rational(&c, &mut u);
        assert_eq!(s.q.len(), 16);
        let pm = &c.problem().p;
        // p[.|Z=z] sums to one for each z
        for z in 0..2u32 {
            let tot: Q = pm
                .rows
                .iter()
                .zip(&s.p)
                .filter(|(o, _)| o.given.get("Z") == Some(&z))
                .map(|(_, x)| x.clone())
                .sum();
            assert_eq!(tot, crate::num::one());
        }
        let qm: Q = s.q_merged.iter().sum();
        assert_eq!(qm, crate::num::one());
    }
}
