//! A joint distribution of the observed variables (exact rationals), the input from which cm,
//! ca and co are all evaluated: `p(S = s)` and every conditional observable are functions of
//! it.

use std::collections::BTreeMap;

use co_bounds::ast::ObservableDict;
use co_bounds::eval::{observables_from_counts, CountTable};
use co_bounds::num::{self, Q};
use num_traits::{Signed, Zero};
use serde_json::{json, Value};

/// A joint distribution (or a table of counts, normalised on use) over named variables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joint {
    /// Variable names (column order of the cells).
    pub variables: Vec<String>,
    /// Cell → probability (or count). Cells absent from the map have mass zero.
    pub cells: BTreeMap<Vec<u32>, Q>,
}

impl Joint {
    /// From a count table (rows with the same levels are added).
    pub fn from_table(t: &CountTable) -> Result<Joint, String> {
        let (vars, rows) = t;
        let mut cells: BTreeMap<Vec<u32>, Q> = BTreeMap::new();
        for (levels, w) in rows {
            if levels.len() != vars.len() {
                return Err(format!(
                    "a row has {} levels but there are {} variables",
                    levels.len(),
                    vars.len()
                ));
            }
            if w.is_negative() {
                return Err("negative count".into());
            }
            *cells.entry(levels.clone()).or_insert_with(num::zero) += w;
        }
        Ok(Joint {
            variables: vars.clone(),
            cells,
        })
    }

    /// Total mass.
    pub fn total(&self) -> Q {
        self.cells.values().cloned().sum()
    }

    /// The cells as count-table rows.
    pub fn rows(&self) -> Vec<(Vec<u32>, Q)> {
        self.cells
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    fn col(&self, var: &str) -> Result<usize, String> {
        self.variables
            .iter()
            .position(|v| v == var)
            .ok_or_else(|| format!("the data have no column {var}"))
    }

    /// `p(var = level)` (normalised).
    pub fn marginal(&self, var: &str, level: u32) -> Result<Q, String> {
        let i = self.col(var)?;
        let total = self.total();
        if total.is_zero() {
            return Err("the data have total mass zero".into());
        }
        let m: Q = self
            .cells
            .iter()
            .filter(|(k, _)| k[i] == level)
            .map(|(_, v)| v.clone())
            .sum();
        Ok(m / total)
    }

    /// The cells with `var = level` (not renormalised; the column is kept).
    pub fn restrict(&self, var: &str, level: u32) -> Result<Joint, String> {
        let i = self.col(var)?;
        Ok(Joint {
            variables: self.variables.clone(),
            cells: self
                .cells
                .iter()
                .filter(|(k, _)| k[i] == level)
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        })
    }

    /// The values of the observables of `dict`: `p[event | given] = P(event, given) /
    /// P(given)`. With `skip_empty`, observables whose conditioning event has probability
    /// zero are left out; otherwise they are an error.
    pub fn observables(
        &self,
        dict: &ObservableDict,
        skip_empty: bool,
    ) -> Result<BTreeMap<String, Q>, String> {
        observables_from_counts(dict, &self.variables, &self.rows(), skip_empty)
    }

    /// JSON `{"variables": [...], "rows": [[levels..., p], ...]}` (the `counts` form of the
    /// engine `evaluate` request), normalised to probabilities; zero cells omitted.
    pub fn to_json(&self, exact: bool) -> Value {
        let total = self.total();
        let rows: Vec<Value> = self
            .cells
            .iter()
            .filter(|(_, v)| !v.is_zero())
            .map(|(k, v)| {
                let p = if total.is_zero() {
                    v.clone()
                } else {
                    v / &total
                };
                let mut r: Vec<Value> = k.iter().map(|&l| json!(l)).collect();
                r.push(if exact {
                    json!(num::to_string(&p))
                } else {
                    json!(num::to_f64(&p))
                });
                Value::Array(r)
            })
            .collect();
        json!({"variables": self.variables, "rows": rows})
    }
}
