//! Model-size estimate for the UI meter (proposal §3.5): |q| before pruning and |p|.

use serde::{Serialize, Serializer};

use crate::model::{Model, VarSet};
use crate::observation::ObservedTable;

/// Serialize a count as a JSON integer if it fits in `u64`, else `null` (`log10` fields carry
/// the magnitude), so the value is portable to JavaScript and JSON readers without big ints.
fn count<S: Serializer>(v: &Option<u128>, s: S) -> Result<S::Ok, S::Error> {
    match v.and_then(|x| u64::try_from(x).ok()) {
        Some(x) => s.serialize_u64(x),
        None => s.serialize_none(),
    }
}

/// Response-function count of one right-side variable.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VariableSize {
    /// Variable name.
    pub name: String,
    /// Number of level combinations of its parents (`None` if it overflows `u128`).
    #[serde(serialize_with = "count")]
    pub n_parent_configs: Option<u128>,
    /// Number of response functions `levels ^ n_parent_configs` (`None` on overflow).
    #[serde(serialize_with = "count")]
    pub n_response_functions: Option<u128>,
    /// `log10` of the number of response functions.
    pub log10_response_functions: f64,
}

/// Rough difficulty class of the problem, by |q| (heuristic thresholds, for the meter's colour).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Complexity {
    /// |q| <= 10^3: instant.
    Small,
    /// |q| <= 10^5: seconds to minutes.
    Medium,
    /// |q| <= 10^7: may take long; symbolic enumeration may not finish.
    Large,
    /// Larger: symbolic bounds are very unlikely to be computable.
    VeryLarge,
}

/// Size estimate for a side assignment.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SizeEstimate {
    /// |q| = ℵ_R, the number of right-side response-type combinations before constraint pruning
    /// and column merging (`None` if it overflows `u128`; serialized as `null` above `u64`).
    #[serde(serialize_with = "count")]
    pub n_response_types: Option<u128>,
    /// `log10 |q|` (finite even when the count overflows, unless astronomically large).
    pub log10_response_types: f64,
    /// |p|, the number of observable probabilities (cells of the observed distribution under
    /// the observation regime, including redundant ones that sum to one).
    #[serde(serialize_with = "count")]
    pub n_observables: Option<u128>,
    /// Per right-side variable breakdown, in topological order.
    pub per_variable: Vec<VariableSize>,
    /// Difficulty class from `log10_response_types`.
    pub complexity: Complexity,
}

impl Model {
    /// Estimate |q| and |p| for the right side `right` (Sachs et al. 2023, §3:
    /// ℵ_R = ∏_{j ∈ R} c_j ^ (∏_{k ∈ Pa(j)} c_k)).
    pub fn size_estimate(&self, right: &VarSet) -> SizeEstimate {
        let mut per_variable = Vec::new();
        let mut n_q: Option<u128> = Some(1);
        let mut log_q = 0.0f64;
        for v in self
            .topological_order()
            .into_iter()
            .filter(|v| right.contains(v))
        {
            let c = self.var(v).levels;
            let mut configs: Option<u128> = Some(1);
            let mut log_configs = 0.0f64;
            for &p in self.parents(v) {
                let cp = self.var(p).levels;
                configs = configs.and_then(|x| x.checked_mul(u128::from(cp)));
                log_configs += f64::from(cp).log10();
            }
            let n_rf = configs
                .and_then(|k| u32::try_from(k).ok())
                .and_then(|k| u128::from(c).checked_pow(k));
            let log_rf = 10f64.powf(log_configs) * f64::from(c).log10();
            n_q = match (n_q, n_rf) {
                (Some(a), Some(b)) => a.checked_mul(b),
                _ => None,
            };
            log_q += log_rf;
            per_variable.push(VariableSize {
                name: self.name(v).to_string(),
                n_parent_configs: configs,
                n_response_functions: n_rf,
                log10_response_functions: log_rf,
            });
        }
        let n_p = self.observation_cell_count();
        let complexity = if log_q <= 3.0 {
            Complexity::Small
        } else if log_q <= 5.0 {
            Complexity::Medium
        } else if log_q <= 7.0 {
            Complexity::Large
        } else {
            Complexity::VeryLarge
        };
        SizeEstimate {
            n_response_types: n_q,
            log10_response_types: log_q,
            n_observables: n_p,
            per_variable,
            complexity,
        }
    }
}

impl Model {
    /// |p| under the observation regime: the observed cells of every table (those matching its
    /// condition and no missing cell; missing cells are subtracted exactly when the table has at
    /// most 2^20 cells, else ignored) plus the cells of every experimental arm. `None` on
    /// overflow.
    pub fn observation_cell_count(&self) -> Option<u128> {
        let obs = self.observation();
        let mut total: u128 = 0;
        for t in &obs.tables {
            total = total.checked_add(self.table_cell_count(t)?)?;
        }
        for a in &obs.arms {
            let n = a.observe.iter().try_fold(1u128, |acc, &v| {
                acc.checked_mul(u128::from(self.var(v).levels))
            })?;
            total = total.checked_add(n)?;
        }
        Some(total)
    }

    fn table_cell_count(&self, t: &ObservedTable) -> Option<u128> {
        let free: Vec<usize> = t
            .variables
            .iter()
            .copied()
            .filter(|v| !t.condition.contains_key(v))
            .collect();
        let n = free.iter().try_fold(1u128, |acc, &v| {
            acc.checked_mul(u128::from(self.var(v).levels))
        })?;
        if t.missing.is_empty() || n > 1 << 20 {
            return Some(n);
        }
        let mut values = vec![0u32; self.n_vars()];
        for (&v, &l) in &t.condition {
            values[v] = l;
        }
        let mut kept = 0u128;
        for mut idx in 0..n {
            for &v in &free {
                let lv = u128::from(self.var(v).levels);
                values[v] = (idx % lv) as u32;
                idx /= lv;
            }
            if !t
                .missing
                .iter()
                .any(|m| m.iter().all(|(&v, &l)| values[v] == l))
            {
                kept += 1;
            }
        }
        Some(kept)
    }
}
