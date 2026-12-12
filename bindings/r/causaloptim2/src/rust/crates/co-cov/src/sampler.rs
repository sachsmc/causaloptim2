//! Exact rational sampling of `P_V` from a drawn (S-augmented) model, for the audits.
//!
//! The sampler represents the drawn model by response functions (Balke–Pearl canonical
//! partition), for **every** variable: each variable's value is a function of its observed
//! parents, chosen by its response type. Variables joined by a drawn latent set share a joint
//! distribution over their response types; components of the latent-set hypergraph are
//! independent (independent errors, Conditions of the NPSEM). So a draw is
//!
//! * one random distribution `π_C` per component `C` over the joint response types of `C`,
//! * `q(t) = Π_C π_C(t|_C)` over the joint response types `t` of all variables (restricted to
//!   the types allowed by response-type constraints and renormalised; probability constraint
//!   rows are checked and a draw that violates one is rejected),
//! * the joint distribution of the observed variables `P(v) = Σ_{t: v(t) = v} q(t)`,
//! * the query `θ = Σ_t q(t) α_t` and its conditional versions `θ_s = E[α_T | S = s]`.
//!
//! This samples exactly the drawn model, not the per-side worst-case relaxation the solver
//! uses, except when latent sets overlap (their union is then treated as one component, a
//! superset). The query's `α` comes from co-lp with every variable on the right side, where
//! every counterfactual is a function of the joint response type.

use std::collections::BTreeMap;

use co_bounds::num::{self, Q};
use co_lp::{CompileOptions, Compiled, RowRel};
use co_model::Model;
use num_traits::{One, Zero};

use crate::joint::Joint;
use crate::CovError;

/// SplitMix64: a small deterministic generator (no external dependency; reproducible draws
/// from a seed).
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    /// A generator from a seed.
    pub fn new(seed: u64) -> Rng {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15)
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `0..n` (`n > 0`).
    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }
}

/// How a draw spreads its mass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Every response-type tuple gets an integer weight in `1..=9`.
    Dense,
    /// A sparse distribution (most weights zero) mixed with `1/50` of a dense one: interior
    /// but close to the boundary, where bounds are most often active.
    NearBoundary,
    /// A sparse distribution (most weights zero). Conditional observables may be undefined;
    /// such draws are skipped by the audit.
    Sparse,
}

impl Mode {
    /// The mode of draw number `i` (cycles through the three modes).
    pub fn of_draw(i: usize) -> Mode {
        match i % 3 {
            0 => Mode::Dense,
            1 => Mode::NearBoundary,
            _ => Mode::Sparse,
        }
    }
}

fn random_distribution(n: usize, mode: Mode, rng: &mut Rng) -> Vec<Q> {
    let dense = |rng: &mut Rng| -> Vec<u64> { (0..n).map(|_| 1 + rng.below(9)).collect() };
    let sparse = |rng: &mut Rng| -> Vec<u64> {
        let mut w: Vec<u64> = (0..n)
            .map(|_| {
                if rng.below(4) == 0 {
                    1 + rng.below(9)
                } else {
                    0
                }
            })
            .collect();
        if w.iter().all(|&x| x == 0) {
            w[rng.below(n as u64) as usize] = 1;
        }
        w
    };
    let normalise = |w: &[u64]| -> Vec<Q> {
        let total: u64 = w.iter().sum();
        let t = num::int(total as i64);
        w.iter().map(|&x| num::int(x as i64) / &t).collect()
    };
    match mode {
        Mode::Dense => normalise(&dense(rng)),
        Mode::Sparse => normalise(&sparse(rng)),
        Mode::NearBoundary => {
            let s = normalise(&sparse(rng));
            let d = normalise(&dense(rng));
            let eps = num::int(1) / num::int(50);
            let keep = num::one() - &eps;
            s.iter()
                .zip(&d)
                .map(|(a, b)| a * &keep + b * &eps)
                .collect()
        }
    }
}

/// One sample `P_V` of the drawn model.
#[derive(Clone, Debug)]
pub struct Draw {
    /// The distribution of the joint response types (sampler order, [`ScmSampler::type_names`]).
    pub q: Vec<Q>,
    /// The joint distribution of the observed variables.
    pub joint: Joint,
    /// The query `θ(P_V)`.
    pub theta: Q,
    /// The mode it was drawn in.
    pub mode: Mode,
}

/// Exact sampler of the drawn model (see the module documentation).
#[derive(Clone, Debug)]
pub struct ScmSampler {
    names: Vec<String>,
    compiled: Compiled,
    /// Components of the latent-set hypergraph (variable indices, ascending).
    components: Vec<Vec<usize>>,
    /// Joint response-type count of each component.
    comp_sizes: Vec<usize>,
    /// For each type, the index of its tuple in each component.
    comp_index: Vec<Vec<usize>>,
    /// For each type, the value of every variable.
    values: Vec<Vec<u32>>,
}

/// The largest number of joint response types the sampler enumerates.
pub const MAX_SAMPLER_TYPES: u64 = 1 << 18;

impl ScmSampler {
    /// The sampler of a drawn model with a query. Fails if the model has no query, has a
    /// non-joint observation regime, symbolic parameters, or too many joint response types.
    pub fn new(model: &Model) -> Result<ScmSampler, CovError> {
        if model.query().is_none() {
            return Err(CovError::input("the model has no query"));
        }
        if !model.observation().is_joint() {
            return Err(CovError::input(
                "the audit sampler supports the joint observation regime only",
            ));
        }
        if model
            .document()
            .extensions
            .as_ref()
            .and_then(|x| x.get("x-hidden"))
            .and_then(serde_json::Value::as_array)
            .is_some_and(|a| a.iter().any(serde_json::Value::is_string))
        {
            return Err(CovError::input(
                "the audit sampler does not support hidden variables (extensions.x-hidden)",
            ));
        }
        let names: Vec<String> = model.variables().iter().map(|v| v.name.clone()).collect();
        let mut doc = model.document().clone();
        doc.sides = Some(co_model::file::SidesSpec {
            left: Vec::new(),
            right: names.clone(),
        });
        let all_right = Model::from_cobound(doc).map_err(|e| {
            CovError::input(format!(
                "cannot build the all-right-side model for the sampler: {}",
                e.diagnostics
                    .iter()
                    .map(|d| d.message.clone())
                    .collect::<Vec<_>>()
                    .join("; ")
            ))
        })?;
        let compiled = co_lp::compile(
            &all_right,
            &CompileOptions {
                merge_columns: false,
                relax_sides: false,
                max_response_types: MAX_SAMPLER_TYPES,
                ..CompileOptions::default()
            },
        )
        .map_err(|e| CovError::Engine {
            message:
                "the audit sampler could not enumerate the response types of the augmented model"
                    .into(),
            diagnostics: e.diagnostics,
        })?;
        let lp = &compiled.full;
        if lp.objective.is_none() {
            return Err(CovError::input("the model has no query"));
        }
        if let Some(r) = lp
            .constraint_rows
            .iter()
            .find(|r| !r.d.parameters.is_empty())
        {
            return Err(CovError::input(format!(
                "constraint {} has symbolic parameters; the audit needs fixed constraints",
                r.constraint
            )));
        }
        let n = names.len();
        // components of the latent-set hypergraph (union-find)
        let mut parent: Vec<usize> = (0..n).collect();
        fn find(p: &mut [usize], x: usize) -> usize {
            let mut r = x;
            while p[r] != r {
                r = p[r];
            }
            let mut y = x;
            while p[y] != r {
                let nx = p[y];
                p[y] = r;
                y = nx;
            }
            r
        }
        for ls in model.latent_sets() {
            let m: Vec<usize> = ls.members.iter().copied().collect();
            for w in m.windows(2) {
                let (a, b) = (find(&mut parent, w[0]), find(&mut parent, w[1]));
                if a != b {
                    parent[a] = b;
                }
            }
        }
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for v in 0..n {
            let r = find(&mut parent, v);
            groups.entry(r).or_default().push(v);
        }
        let components: Vec<Vec<usize>> = groups.into_values().collect();
        let funcs = &compiled.functions;
        let comp_sizes: Vec<usize> = components
            .iter()
            .map(|c| c.iter().map(|&v| funcs[v].len()).product())
            .collect();
        let types = &compiled.types;
        let pos: Vec<usize> = (0..n)
            .map(|v| {
                types
                    .rvars
                    .iter()
                    .position(|&r| r == v)
                    .expect("every variable is on the right side")
            })
            .collect();
        let topo = model.topological_order();
        let mut comp_index = Vec::with_capacity(types.n_types);
        let mut values = Vec::with_capacity(types.n_types);
        for t in 0..types.n_types {
            let f = types.get(t);
            let fv = |v: usize| f[pos[v]] as usize;
            comp_index.push(
                components
                    .iter()
                    .map(|c| {
                        let mut idx = 0usize;
                        for &v in c.iter().rev() {
                            idx = idx * funcs[v].len() + fv(v);
                        }
                        idx
                    })
                    .collect(),
            );
            let mut val = vec![0u32; n];
            for &v in &topo {
                let k = funcs[v].config_of(&val);
                val[v] = funcs[v].output(fv(v), k);
            }
            values.push(val);
        }
        Ok(ScmSampler {
            names,
            compiled,
            components,
            comp_sizes,
            comp_index,
            values,
        })
    }

    /// Number of joint response types.
    pub fn n_types(&self) -> usize {
        self.values.len()
    }

    /// Readable names of the joint response types.
    pub fn type_names(&self) -> &[String] {
        &self.compiled.full.column_names
    }

    /// The components (variable names) of the latent-set hypergraph.
    pub fn components(&self) -> Vec<Vec<String>> {
        self.components
            .iter()
            .map(|c| c.iter().map(|&v| self.names[v].clone()).collect())
            .collect()
    }

    fn alpha(&self, t: usize) -> &Q {
        &self
            .compiled
            .full
            .objective
            .as_ref()
            .expect("checked")
            .alpha[t]
            .0
    }

    /// Draw one `P_V` (`None` if the draw violates a probability constraint row).
    pub fn draw(&self, mode: Mode, rng: &mut Rng) -> Option<Draw> {
        let pis: Vec<Vec<Q>> = self
            .comp_sizes
            .iter()
            .map(|&k| random_distribution(k, mode, rng))
            .collect();
        let mut q: Vec<Q> = self
            .comp_index
            .iter()
            .map(|idx| {
                idx.iter()
                    .zip(&pis)
                    .map(|(&i, pi)| pi[i].clone())
                    .fold(num::one(), |a, b| a * b)
            })
            .collect();
        let total: Q = q.iter().cloned().sum();
        if total.is_zero() {
            return None;
        }
        if !total.is_one() {
            for x in &mut q {
                *x = &*x / &total;
            }
        }
        for r in &self.compiled.full.constraint_rows {
            let lhs: Q = r.b.iter().zip(&q).map(|(b, x)| &b.0 * x).sum();
            let ok = match r.rel {
                RowRel::Le => lhs <= r.d.constant.0,
                RowRel::Eq => lhs == r.d.constant.0,
            };
            if !ok {
                return None;
            }
        }
        Some(self.draw_from_q(q, mode))
    }

    /// The draw of a given response-type distribution `q` (sampler order).
    pub fn draw_from_q(&self, q: Vec<Q>, mode: Mode) -> Draw {
        let mut cells: BTreeMap<Vec<u32>, Q> = BTreeMap::new();
        let mut theta = num::zero();
        for (t, x) in q.iter().enumerate() {
            if x.is_zero() {
                continue;
            }
            *cells
                .entry(self.values[t].clone())
                .or_insert_with(num::zero) += x;
            theta += x * self.alpha(t);
        }
        Draw {
            q,
            joint: Joint {
                variables: self.names.clone(),
                cells,
            },
            theta,
            mode,
        }
    }

    /// `θ_s = E[α_T | var = level]` under `q`, or `None` if `P(var = level) = 0`.
    pub fn theta_given(&self, q: &[Q], var: &str, level: u32) -> Option<Q> {
        let v = self.names.iter().position(|n| n == var)?;
        let mut mass = num::zero();
        let mut num_ = num::zero();
        for (t, x) in q.iter().enumerate() {
            if x.is_zero() || self.values[t][v] != level {
                continue;
            }
            mass += x;
            num_ += x * self.alpha(t);
        }
        if mass.is_zero() {
            None
        } else {
            Some(num_ / mass)
        }
    }

    /// The response-type distribution as `(name, probability)` pairs (zeros omitted).
    pub fn named_q(&self, q: &[Q]) -> Vec<(String, Q)> {
        self.type_names()
            .iter()
            .zip(q)
            .filter(|(_, x)| !x.is_zero())
            .map(|(n, x)| (n.clone(), x.clone()))
            .collect()
    }
}
