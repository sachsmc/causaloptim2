//! Per-variable response functions as integer codes (Sachs et al. 2023 §3).
//!
//! A response function of a variable `V` with parents `P_1, …, P_k` (declaration order) maps
//! each parent configuration to a level of `V`. Parent configurations are numbered with the
//! first parent varying fastest: `config = Σ_i w_{P_i} · Π_{i' < i} c_{P_{i'}}`. The function
//! with outputs `o_0, …, o_{K-1}` (one per configuration) has the integer **code**
//! `Σ_k o_k · c_V^k`. A root variable has one configuration, so its codes are its levels.
//!
//! This is causaloptim 1.x's numbering (`create_response_function`, `expand.grid`) whenever the
//! parents are listed in the same order; [`VarFunctions::index_1x`] re-encodes a function in
//! 1.x's parent order (right-side parents first, then left-side parents) for the 1.x `q` names.

use serde::Serialize;

use crate::graph::Dag;

/// Hard limit on the number of response functions of one variable before pruning.
pub const MAX_FUNCTIONS_PER_VARIABLE: u64 = 1 << 22;

/// The (remaining) response functions of one variable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VarFunctions {
    /// The variable.
    pub var: usize,
    /// Its number of levels `c_V`.
    pub levels: u32,
    /// Its parents, ascending.
    pub parents: Vec<usize>,
    /// Levels of each parent.
    pub parent_levels: Vec<u32>,
    /// Stride of each parent in the configuration index.
    pub strides: Vec<usize>,
    /// Number of parent configurations `K`.
    pub n_configs: usize,
    /// Codes of the remaining functions, ascending.
    pub codes: Vec<u64>,
    /// Flat output table: `table[f * n_configs + k]` is the output of function `f` (an index
    /// into `codes`) at configuration `k`.
    table: Vec<u32>,
}

/// Too many response functions to enumerate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TooManyFunctions {
    /// The variable.
    pub var: usize,
    /// `c_V^K`, or `None` if it overflows `u64`.
    pub count: Option<u64>,
}

impl VarFunctions {
    /// All `c_V^K` response functions of `v`, in code order.
    pub fn all(dag: &Dag, v: usize) -> Result<VarFunctions, TooManyFunctions> {
        let parents = dag.parents[v].clone();
        let parent_levels: Vec<u32> = parents.iter().map(|&p| dag.levels[p]).collect();
        let mut strides = Vec::with_capacity(parents.len());
        let mut n_configs: usize = 1;
        for &l in &parent_levels {
            strides.push(n_configs);
            n_configs = n_configs.checked_mul(l as usize).ok_or(TooManyFunctions {
                var: v,
                count: None,
            })?;
        }
        let levels = dag.levels[v];
        let count = u32::try_from(n_configs)
            .ok()
            .and_then(|k| (levels as u64).checked_pow(k));
        let count = match count {
            Some(c) if c <= MAX_FUNCTIONS_PER_VARIABLE => c,
            other => {
                return Err(TooManyFunctions {
                    var: v,
                    count: other,
                })
            }
        };
        let mut table = Vec::with_capacity(count as usize * n_configs);
        for code in 0..count {
            let mut c = code;
            for _ in 0..n_configs {
                table.push((c % levels as u64) as u32);
                c /= levels as u64;
            }
        }
        Ok(VarFunctions {
            var: v,
            levels,
            parents,
            parent_levels,
            strides,
            n_configs,
            codes: (0..count).collect(),
            table,
        })
    }

    /// Number of remaining functions.
    pub fn len(&self) -> usize {
        self.codes.len()
    }

    /// True if every function was removed.
    pub fn is_empty(&self) -> bool {
        self.codes.is_empty()
    }

    /// Output of function `f` (index into [`Self::codes`]) at configuration `k`.
    #[inline]
    pub fn output(&self, f: usize, k: usize) -> u32 {
        self.table[f * self.n_configs + k]
    }

    /// The outputs of function `f`, one per configuration.
    pub fn outputs(&self, f: usize) -> &[u32] {
        &self.table[f * self.n_configs..(f + 1) * self.n_configs]
    }

    /// Configuration index of the parent values in `values` (indexed by variable).
    #[inline]
    pub fn config_of(&self, values: &[u32]) -> usize {
        self.parents
            .iter()
            .zip(&self.strides)
            .map(|(&p, &s)| values[p] as usize * s)
            .sum()
    }

    /// Parent values of configuration `k` (in parent order).
    pub fn config_values(&self, mut k: usize) -> Vec<u32> {
        self.parent_levels
            .iter()
            .map(|&l| {
                let v = (k % l as usize) as u32;
                k /= l as usize;
                v
            })
            .collect()
    }

    /// Keep only the functions for which `keep(self, f)` is true.
    pub fn retain(&mut self, mut keep: impl FnMut(&VarFunctions, usize) -> bool) {
        let flags: Vec<bool> = (0..self.len()).map(|f| keep(self, f)).collect();
        let mut codes = Vec::new();
        let mut table = Vec::new();
        for (f, &k) in flags.iter().enumerate() {
            if k {
                codes.push(self.codes[f]);
                table.extend_from_slice(self.outputs(f));
            }
        }
        self.codes = codes;
        self.table = table;
    }

    /// Remove the functions that are not non-decreasing in parent `from` (monotone edge
    /// `from → var`, `spec/query-language.md` §6.2): for all levels `a > b` of `from` and every
    /// combination of the other parents, `f(from = a, …) >= f(from = b, …)`.
    pub fn retain_monotone_in(&mut self, from: usize) {
        let Some(i) = self.parents.iter().position(|&p| p == from) else {
            return;
        };
        let stride = self.strides[i];
        let lv = self.parent_levels[i] as usize;
        let n = self.n_configs;
        self.retain(|vf, f| {
            let out = vf.outputs(f);
            (0..n).all(|k| {
                let level = (k / stride) % lv;
                // compare with the next level up of `from` (transitivity gives all a > b)
                level + 1 >= lv || out[k + stride] >= out[k]
            })
        });
    }

    /// The 1.x index of function `f`: the code with the parents re-ordered as causaloptim 1.x
    /// lists them (`c(right.vars, cond.vars)`: right-side parents first, then left-side
    /// parents, each in declaration order).
    pub fn index_1x(&self, f: usize, is_right: &[bool]) -> u64 {
        let mut order: Vec<usize> = (0..self.parents.len()).collect();
        order.sort_by_key(|&i| (!is_right[self.parents[i]], self.parents[i]));
        let mut code: u64 = 0;
        let mut weight: u64 = 1;
        // enumerate 1.x configurations k' = 0..K in order, map to our configuration k
        let mut vals = vec![0u32; self.parents.len()];
        for _kp in 0..self.n_configs {
            let k: usize = vals
                .iter()
                .zip(&self.strides)
                .map(|(&v, &s)| v as usize * s)
                .sum();
            code += self.output(f, k) as u64 * weight;
            weight = weight.saturating_mul(self.levels as u64);
            // increment vals in 1.x order (first in `order` fastest)
            for &i in &order {
                vals[i] += 1;
                if vals[i] < self.parent_levels[i] {
                    break;
                }
                vals[i] = 0;
            }
        }
        code
    }

    /// A familiar label, where one exists: for a binary variable with one binary parent the
    /// principal-stratum names (`never-taker`, `complier`, `defier`, `always-taker`).
    pub fn label(&self, f: usize) -> Option<&'static str> {
        if self.levels == 2 && self.parent_levels == [2] {
            return Some(match self.outputs(f) {
                [0, 0] => "never-taker",
                [0, 1] => "complier",
                [1, 0] => "defier",
                _ => "always-taker",
            });
        }
        None
    }

    /// Readable form of function `f`: `X = 1` for a root, otherwise one `parents → value`
    /// entry per configuration, e.g. `Z=0→0, Z=1→1`.
    pub fn describe(&self, f: usize, dag: &Dag) -> String {
        let name = &dag.names[self.var];
        if self.parents.is_empty() {
            return format!("{name} = {}", self.output(f, 0));
        }
        (0..self.n_configs)
            .map(|k| {
                let vals = self.config_values(k);
                let lhs: Vec<String> = self
                    .parents
                    .iter()
                    .zip(&vals)
                    .map(|(&p, v)| format!("{}={v}", dag.names[p]))
                    .collect();
                format!("{}→{}", lhs.join(","), self.output(f, k))
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Structured description of function `f` (for the response-type table).
    pub fn function_desc(&self, f: usize, dag: &Dag, is_right: &[bool]) -> FunctionDesc {
        FunctionDesc {
            code: self.codes[f],
            index_1x: self.index_1x(f, is_right),
            label: self.label(f).map(str::to_string),
            text: self.describe(f, dag),
            table: (0..self.n_configs)
                .map(|k| TableEntry {
                    parents: self.config_values(k),
                    value: self.output(f, k),
                })
                .collect(),
        }
    }
}

/// One row of a response function's table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TableEntry {
    /// Parent levels, in the order of [`VariableFunctions::parents`].
    pub parents: Vec<u32>,
    /// The variable's level.
    pub value: u32,
}

/// One response function, readable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FunctionDesc {
    /// Code (module docs).
    pub code: u64,
    /// causaloptim 1.x index (the digit in the 1.x `q` name).
    pub index_1x: u64,
    /// Familiar label, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// `Z=0→0, Z=1→1`.
    pub text: String,
    /// The table.
    pub table: Vec<TableEntry>,
}

/// The remaining response functions of one variable, readable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct VariableFunctions {
    /// Variable name.
    pub variable: String,
    /// Parent names (configuration order: first parent fastest).
    pub parents: Vec<String>,
    /// The functions, by index.
    pub functions: Vec<FunctionDesc>,
}
