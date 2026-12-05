//! The matrices of the linear program: `P` (and `P*`, `Λ`) per Algorithm 1 of Sachs et al.
//! (2023), α for a linear combination of atomic queries (Algorithm 2, Corollary 1), and the
//! rows `B q (rel) d` of linear constraints on counterfactual probabilities (Tier A3).

use std::collections::BTreeMap;

use co_model::Observation;
use co_query::Rational;
use serde::Serialize;

use crate::eval::ProbProgram;
use crate::graph::Dag;
use crate::response::VarFunctions;
use crate::types::RightTypes;

/// An observable `p(event | given)` (`spec/observable-naming.md`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Observable {
    /// Identifier form, e.g. `p_X_1_Y_0__Z_1`.
    pub symbol: String,
    /// Display form, e.g. `p[X=1,Y=0|Z=1]`.
    pub display: String,
    /// Event: variable name → level (ASCII order).
    pub event: BTreeMap<String, u32>,
    /// Given: variable name → level (ASCII order; empty for a joint probability).
    pub given: BTreeMap<String, u32>,
}

impl Observable {
    /// Build from `(name, level)` pairs; the canonical order is applied here.
    pub fn new(event: BTreeMap<String, u32>, given: BTreeMap<String, u32>) -> Observable {
        let items = |m: &BTreeMap<String, u32>, sep: &str, eq: &str| {
            m.iter()
                .map(|(n, l)| format!("{n}{eq}{l}"))
                .collect::<Vec<_>>()
                .join(sep)
        };
        let mut symbol = format!("p_{}", items(&event, "_", "_"));
        let mut display = format!("p[{}", items(&event, ",", "="));
        if !given.is_empty() {
            symbol.push_str("__");
            symbol.push_str(&items(&given, "_", "_"));
            display.push('|');
            display.push_str(&items(&given, ",", "="));
        }
        display.push(']');
        Observable {
            symbol,
            display,
            event,
            given,
        }
    }
}

/// The matrix `P` of Proposition 2: `p = P q`, rows keyed by observables
/// `p{W_R = w_R | W_L = w_L}`, columns by right-side response types. `P` is 0/1 with exactly
/// one 1 per column in each left-side block (before the selection filter), so it is stored
/// by column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PMatrix {
    /// Row observables.
    pub rows: Vec<Observable>,
    /// For each row, the index of its left-side configuration in [`Self::left_marginals`]
    /// (all zero when the left side is empty).
    pub row_block: Vec<usize>,
    /// The left-side marginals `p{W_L = w_L}`, one per left-side configuration. `Λ` is the
    /// diagonal matrix with `Λ_bb = left_marginals[row_block[b]]`, and `P* = Λ P`
    /// (Algorithm 1). Empty when the left side is empty (then `Λ = I` and `P* = P`).
    pub left_marginals: Vec<Observable>,
    /// For each column, the rows holding a 1 (ascending).
    pub columns: Vec<Vec<u32>>,
}

impl PMatrix {
    /// Number of rows.
    pub fn n_rows(&self) -> usize {
        self.rows.len()
    }

    /// Number of columns.
    pub fn n_cols(&self) -> usize {
        self.columns.len()
    }

    /// Entry `(i, j)`.
    pub fn get(&self, i: usize, j: usize) -> u8 {
        u8::from(self.columns[j].binary_search(&(i as u32)).is_ok())
    }

    /// The dense matrix, row-major.
    pub fn dense(&self) -> Vec<Vec<u8>> {
        let mut m = vec![vec![0u8; self.n_cols()]; self.n_rows()];
        for (j, col) in self.columns.iter().enumerate() {
            for &i in col {
                m[i as usize][j] = 1;
            }
        }
        m
    }

    /// The diagonal of `Λ` (one observable per row), or `None` when the left side is empty.
    pub fn lambda(&self) -> Option<Vec<&Observable>> {
        if self.left_marginals.is_empty() {
            None
        } else {
            Some(
                self.row_block
                    .iter()
                    .map(|&b| &self.left_marginals[b])
                    .collect(),
            )
        }
    }

    /// `P*` entry `(i, j)` as `(Λ_ii symbol, P_ij)`: the entry is the left-side marginal
    /// times `P_ij` (or `P_ij` when the left side is empty).
    pub fn p_star(&self, i: usize, j: usize) -> (Option<&Observable>, u8) {
        let lam = if self.left_marginals.is_empty() {
            None
        } else {
            Some(&self.left_marginals[self.row_block[i]])
        };
        (lam, self.get(i, j))
    }
}

/// Mixed-radix configurations of a list of variables (first varies fastest).
pub(crate) fn configs(vars: &[usize], dag: &Dag) -> (usize, Vec<usize>) {
    let mut strides = Vec::with_capacity(vars.len());
    let mut n = 1usize;
    for &v in vars {
        strides.push(n);
        n = n.saturating_mul(dag.levels[v] as usize);
    }
    (n, strides)
}

/// Build `P` (Algorithm 1). Rows that the observation regime does not observe are omitted;
/// rows that are zero for every response type (structurally zero observables) are omitted
/// too and returned separately.
pub fn build_p(
    dag: &Dag,
    funcs: &[VarFunctions],
    types: &RightTypes,
    left: &[usize],
    observation: &Observation,
) -> (PMatrix, Vec<Observable>) {
    let right = &types.rvars;
    let (n_l, _) = configs(left, dag);
    let (n_r, r_strides) = configs(right, dag);
    let rtopo: Vec<usize> = dag
        .topo
        .iter()
        .copied()
        .filter(|v| right.contains(v))
        .collect();
    let cond: Vec<(usize, u32)> = match observation {
        Observation::Joint => Vec::new(),
        Observation::Selection { condition } => condition.iter().map(|(&v, &l)| (v, l)).collect(),
    };
    let mut values = vec![0u32; dag.n()];
    let decode = |vars: &[usize], idx: usize, values: &mut [u32]| {
        let mut x = idx;
        for &v in vars {
            values[v] = (x % dag.levels[v] as usize) as u32;
            x /= dag.levels[v] as usize;
        }
    };
    // selected raw rows
    let mut selected = vec![true; n_l * n_r];
    if !cond.is_empty() {
        for l in 0..n_l {
            decode(left, l, &mut values);
            for r in 0..n_r {
                decode(right, r, &mut values);
                selected[l * n_r + r] = cond.iter().all(|&(v, lv)| values[v] == lv);
            }
        }
    }
    // hits
    let mut hit = vec![false; n_l * n_r];
    let mut raw_cols: Vec<Vec<usize>> = Vec::with_capacity(types.n_types);
    let mut assign = vec![0u32; dag.n()];
    for t in 0..types.n_types {
        types.fill(t, &mut assign);
        let mut col = Vec::with_capacity(n_l);
        for l in 0..n_l {
            decode(left, l, &mut values);
            for &v in &rtopo {
                let vf = &funcs[v];
                values[v] = vf.output(assign[v] as usize, vf.config_of(&values));
            }
            let r: usize = right
                .iter()
                .zip(&r_strides)
                .map(|(&v, &s)| values[v] as usize * s)
                .sum();
            let raw = l * n_r + r;
            if selected[raw] {
                hit[raw] = true;
                col.push(raw);
            }
        }
        raw_cols.push(col);
    }
    let observable = |l: usize, r: usize, values: &mut [u32]| {
        decode(left, l, values);
        decode(right, r, values);
        let event = right
            .iter()
            .map(|&v| (dag.names[v].clone(), values[v]))
            .collect();
        let given = left
            .iter()
            .map(|&v| (dag.names[v].clone(), values[v]))
            .collect();
        Observable::new(event, given)
    };
    let mut row_of = vec![u32::MAX; n_l * n_r];
    let mut rows = Vec::new();
    let mut row_block = Vec::new();
    let mut zeros = Vec::new();
    for l in 0..n_l {
        for r in 0..n_r {
            let raw = l * n_r + r;
            if !selected[raw] {
                continue;
            }
            let obs = observable(l, r, &mut values);
            if hit[raw] {
                row_of[raw] = rows.len() as u32;
                rows.push(obs);
                row_block.push(if left.is_empty() { 0 } else { l });
            } else {
                zeros.push(obs);
            }
        }
    }
    let left_marginals = if left.is_empty() {
        Vec::new()
    } else {
        (0..n_l)
            .map(|l| {
                decode(left, l, &mut values);
                Observable::new(
                    left.iter()
                        .map(|&v| (dag.names[v].clone(), values[v]))
                        .collect(),
                    BTreeMap::new(),
                )
            })
            .collect()
    };
    let columns = raw_cols
        .into_iter()
        .map(|c| {
            let mut c: Vec<u32> = c.into_iter().map(|raw| row_of[raw]).collect();
            c.sort_unstable();
            c
        })
        .collect();
    (
        PMatrix {
            rows,
            row_block,
            left_marginals,
            columns,
        },
        zeros,
    )
}

/// One atomic query of the objective: `coefficient · p{…}` with its indicator `𝟙_{Γ_R(Q)}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ObjectiveTerm {
    /// The coefficient.
    pub coefficient: Rational,
    /// The probability in expanded form (parent-normal form).
    pub text: String,
    /// `α` of this probability: `indicator[j]` is true iff the event holds for column `j`.
    pub indicator: Vec<bool>,
}

/// The objective `α` (Corollary 1): `Σ_k c_k 𝟙_{Γ_R(Q_k)} + c_0 𝟙`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Objective {
    /// The terms.
    pub terms: Vec<ObjectiveTerm>,
    /// The constant `c_0` (it contributes `c_0` to every entry of α, since `Σ q = 1`).
    pub constant: Rational,
    /// `α`, one entry per column.
    pub alpha: Vec<Rational>,
}

/// Indicator vector of a compiled probability over the right-side types (left-side variables
/// get their first remaining response function; under `OnlyR` the choice does not matter).
pub fn indicator(prog: &ProbProgram, funcs: &[VarFunctions], types: &RightTypes) -> Vec<bool> {
    let mut assign = vec![0u32; funcs.len()];
    let mut scratch = Vec::new();
    (0..types.n_types)
        .map(|t| {
            types.fill(t, &mut assign);
            prog.holds(funcs, &assign, &mut scratch)
        })
        .collect()
}

/// Combine indicators into α.
pub fn combine(
    coefficients: &[Rational],
    indicators: &[Vec<bool>],
    constant: &Rational,
    n: usize,
) -> Vec<Rational> {
    let mut alpha = vec![constant.clone(); n];
    for (c, ind) in coefficients.iter().zip(indicators) {
        for (a, &b) in alpha.iter_mut().zip(ind) {
            if b {
                *a = &*a + c;
            }
        }
    }
    alpha
}

/// Relation of a constraint row after normalisation (`>=` rows are negated to `<=`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum RowRel {
    /// `b q <= d`.
    #[serde(rename = "<=")]
    Le,
    /// `b q == d`.
    #[serde(rename = "==")]
    Eq,
}

/// The right-hand side `d = constant + Σ_j e_j θ_j` of a constraint row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Affine {
    /// Constant part.
    pub constant: Rational,
    /// Parameter coefficients, by parameter name.
    pub parameters: Vec<(String, Rational)>,
}

/// One row `b q (rel) d` of `B q (rel) d`, from a linear constraint on counterfactual
/// probabilities (`spec/query-language.md` §6.3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ConstraintRow {
    /// Index into the `.cobound` `constraints`.
    pub constraint: usize,
    /// The constraint in expanded form.
    pub text: String,
    /// Relation.
    pub rel: RowRel,
    /// The row of `B`, one entry per column.
    pub b: Vec<Rational>,
    /// The entry of `d`.
    pub d: Affine,
}
