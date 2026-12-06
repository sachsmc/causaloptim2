//! Optional, exact fiber reduction of a compiled response-type LP.
//!
//! A hyperarc records the joint right-side outputs for every left-side configuration.
//! Fibers are additionally split by the complete P and B columns: experimental arms and
//! counterfactual constraints can distinguish response types with the same hyperarc. Within
//! each resulting fiber, minimizing (maximizing) the *combined* objective independently
//! selects the smallest (largest) coefficient. Thus the two returned LPs have the same
//! respective extrema as the original LP, not the same objective for both directions.
//!
//! This implementation enumerates full response types first; it is not direct hyperarc
//! enumeration and does not avoid the compilation response-type limit.

use std::collections::{HashMap, HashSet};

use co_query::Rational;

use crate::{ColumnMerge, Compiled, LinearProblem};

/// The exact reduction, indexed by fibers of (hyperarc, P column, B column).
#[derive(Clone, Debug)]
pub struct HyperarcEncoding {
    /// Number of distinct hyperarcs before splitting on P and B.
    pub n_hyperarcs: usize,
    /// Original full response type indices in each fiber, ordered by first occurrence.
    pub groups: Vec<Vec<usize>>,
    /// Fiber index for each full response type.
    pub fiber_of: Vec<usize>,
    /// LP for minimization, with the smallest combined objective coefficient per fiber.
    pub lower: LinearProblem,
    /// LP for maximization, with the largest combined objective coefficient per fiber.
    pub upper: LinearProblem,
    /// Full type index chosen in each fiber for minimization.
    pub lower_representatives: Vec<usize>,
    /// Full type index chosen in each fiber for maximization.
    pub upper_representatives: Vec<usize>,
}

/// Hyperarc construction exceeded the caller's work limit or the count overflowed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HyperarcLimitExceeded;

impl std::fmt::Display for HyperarcLimitExceeded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("hyperarc enumeration exceeds the work limit or overflows")
    }
}
impl std::error::Error for HyperarcLimitExceeded {}

type FiberKey = (Vec<u32>, Vec<u32>, Vec<Rational>);

impl Compiled {
    /// Build side-specific exact LPs from `full`, regardless of `merge_columns`.
    ///
    /// `max_work` bounds the number of (full response type, left configuration)
    /// evaluations. Every left configuration is included, even if structurally impossible.
    /// The returned LPs must be used only in their indicated optimization direction.
    /// Per-term objective indicators describe the chosen representative, not every type in
    /// the fiber; only the combined objective coefficient has the extremal guarantee.
    pub fn hyperarc_encoding(
        &self,
        max_work: u64,
    ) -> Result<HyperarcEncoding, HyperarcLimitExceeded> {
        let left: Vec<usize> = self.sides.left.iter().copied().collect();
        let n_left = left
            .iter()
            .try_fold(1u64, |n, &v| n.checked_mul(self.dag.levels[v] as u64))
            .ok_or(HyperarcLimitExceeded)?;
        let work = n_left
            .checked_mul(self.types.n_types as u64)
            .ok_or(HyperarcLimitExceeded)?;
        if work > max_work || usize::try_from(n_left).is_err() {
            return Err(HyperarcLimitExceeded);
        }
        let right_topo: Vec<_> = self
            .dag
            .topo
            .iter()
            .copied()
            .filter(|v| self.sides.right.contains(v))
            .collect();
        let mut arcs = HashSet::new();
        let mut index: HashMap<FiberKey, usize> = HashMap::new();
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut fiber_of = Vec::with_capacity(self.types.n_types);
        let mut assign = vec![0; self.dag.n()];
        let mut values = vec![0; self.dag.n()];
        for t in 0..self.types.n_types {
            self.types.fill(t, &mut assign);
            let mut arc = Vec::new();
            for l in 0..n_left {
                let mut x = l;
                for &v in &left {
                    values[v] = (x % self.dag.levels[v] as u64) as u32;
                    x /= self.dag.levels[v] as u64;
                }
                for &v in &right_topo {
                    let vf = &self.functions[v];
                    values[v] = vf.output(assign[v] as usize, vf.config_of(&values));
                }
                arc.extend(self.types.rvars.iter().map(|&v| values[v]));
            }
            arcs.insert(arc.clone());
            let key = (
                arc,
                self.full.p.columns[t].clone(),
                self.full
                    .constraint_rows
                    .iter()
                    .map(|r| r.b[t].clone())
                    .collect(),
            );
            let g = *index.entry(key).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[g].push(t);
            fiber_of.push(g);
        }
        let representatives = |lower: bool| -> Vec<usize> {
            groups
                .iter()
                .map(|g| {
                    if let Some(obj) = &self.full.objective {
                        *g.iter()
                            .min_by(|&&a, &&b| {
                                if lower {
                                    obj.alpha[a].cmp(&obj.alpha[b])
                                } else {
                                    obj.alpha[b].cmp(&obj.alpha[a])
                                }
                            })
                            .expect("nonempty fiber")
                    } else {
                        g[0]
                    }
                })
                .collect()
        };
        let lower_representatives = representatives(true);
        let upper_representatives = representatives(false);
        let make_problem = |reps: &[usize]| {
            // `merged` takes the first element as representative. Preserve the full fiber
            // in the name, while placing the side-specific representative first.
            let ordered = groups
                .iter()
                .zip(reps)
                .map(|(g, &r)| {
                    std::iter::once(r)
                        .chain(g.iter().copied().filter(|&t| t != r))
                        .collect()
                })
                .collect();
            self.full.merged(&ColumnMerge {
                groups: ordered,
                column_of: fiber_of.clone(),
            })
        };
        let lower = make_problem(&lower_representatives);
        let upper = make_problem(&upper_representatives);
        Ok(HyperarcEncoding {
            n_hyperarcs: arcs.len(),
            groups,
            fiber_of,
            lower,
            upper,
            lower_representatives,
            upper_representatives,
        })
    }
}
