//! The matrices of the linear program: `P` (and `P*`, `Λ`) per Algorithm 1 of Sachs et al.
//! (2023), α for a linear combination of atomic queries (Algorithm 2, Corollary 1), and the
//! rows `B q (rel) d` of linear constraints on counterfactual probabilities (Tier A3).

use std::collections::BTreeMap;

use co_model::{Observation, ObservedTable};
use co_query::Rational;
use serde::Serialize;

use crate::eval::ProbProgram;
use crate::graph::Dag;
use crate::response::VarFunctions;
use crate::types::RightTypes;

/// An observable `p(event | given)`, or `p(event | do(intervention))` for an experimental arm
/// (`spec/observable-naming.md`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Observable {
    /// Identifier form, e.g. `p_X_1_Y_0__Z_1` or `p_Y_1__do_X_1`.
    pub symbol: String,
    /// Display form, e.g. `p[X=1,Y=0|Z=1]` or `p[Y=1|do(X=1)]`.
    pub display: String,
    /// Event: variable name → level (ASCII order).
    pub event: BTreeMap<String, u32>,
    /// Given: variable name → level (ASCII order; empty for a joint probability).
    pub given: BTreeMap<String, u32>,
    /// Intervention of an experimental arm: variable name → level (empty for observational
    /// data). Serialized as `do`, omitted when empty.
    #[serde(rename = "do", skip_serializing_if = "BTreeMap::is_empty")]
    pub intervention: BTreeMap<String, u32>,
}

impl Observable {
    /// Build from `(name, level)` pairs; the canonical order is applied here.
    pub fn new(event: BTreeMap<String, u32>, given: BTreeMap<String, u32>) -> Observable {
        Observable::with_intervention(event, given, BTreeMap::new())
    }

    /// An observable with an intervention (an experimental arm), e.g. `p[Y=1|do(X=1)]`.
    pub fn with_intervention(
        event: BTreeMap<String, u32>,
        given: BTreeMap<String, u32>,
        intervention: BTreeMap<String, u32>,
    ) -> Observable {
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
        }
        if !intervention.is_empty() {
            symbol.push_str("__do_");
            symbol.push_str(&items(&intervention, "_", "_"));
        }
        if !given.is_empty() || !intervention.is_empty() {
            display.push('|');
            display.push_str(&items(&given, ",", "="));
            if !intervention.is_empty() {
                if !given.is_empty() {
                    display.push(',');
                }
                display.push_str("do(");
                display.push_str(&items(&intervention, ",", "="));
                display.push(')');
            }
        }
        display.push(']');
        Observable {
            symbol,
            display,
            event,
            given,
            intervention,
        }
    }

    /// The key of the observable's table stratum: rows with equal keys are cells of one
    /// distribution (one observed table, one conditioning configuration, one arm), so the
    /// standard probability constraints (non-negativity, cells summing to at most one) are
    /// stated per key.
    pub fn stratum_key(&self) -> String {
        let vars: Vec<&str> = self.event.keys().map(String::as_str).collect();
        format!(
            "{}|{:?}|{:?}",
            vars.join(","),
            self.given,
            self.intervention
        )
    }
}

/// The matrix `P` of Proposition 2, generalised to an observation map (Tier A2): `m = P q`,
/// rows keyed by observables (cells `p{T_R = t_R | T_L = t_L}` of the observed tables, then the
/// cells `p{O(V = v) = o}` of the experimental arms), columns by right-side response types.
/// `P` is 0/1 (each observational cell is a sum of joint cells within one stratum, each
/// experimental cell an event indicator), so it is stored by column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PMatrix {
    /// Row observables.
    pub rows: Vec<Observable>,
    /// For each row, the index of its conditioning configuration in [`Self::left_marginals`],
    /// or `None` for a row without a conditioning set (no left side, or an experimental arm).
    pub row_block: Vec<Option<usize>>,
    /// The conditioning-side marginals `p{T_L = t_L}`, one per distinct conditioning
    /// configuration of the rows. `Λ` is the diagonal matrix with `Λ_bb =
    /// left_marginals[row_block[b]]` (1 where `row_block` is `None`), and `P* = Λ P`
    /// (Algorithm 1). Empty when no row has a conditioning set (then `Λ = I`, `P* = P`).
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

    /// The diagonal of `Λ` (one entry per row; `None` = 1), or `None` when `Λ = I`.
    pub fn lambda(&self) -> Option<Vec<Option<&Observable>>> {
        if self.left_marginals.is_empty() {
            None
        } else {
            Some(
                self.row_block
                    .iter()
                    .map(|b| b.map(|b| &self.left_marginals[b]))
                    .collect(),
            )
        }
    }

    /// `P*` entry `(i, j)` as `(Λ_ii symbol, P_ij)`: the entry is the conditioning-side
    /// marginal times `P_ij` (or `P_ij` when the row has no conditioning set).
    pub fn p_star(&self, i: usize, j: usize) -> (Option<&Observable>, u8) {
        let lam = self.row_block[i].map(|b| &self.left_marginals[b]);
        (lam, self.get(i, j))
    }

    /// Append rows (`hits[j]` = the new rows column `j` hits, as indices into `new_rows`),
    /// dropping rows that no column hits (returned) and rows whose symbol is already present.
    pub fn append_rows(
        &mut self,
        new_rows: Vec<Observable>,
        hits: Vec<Vec<u32>>,
    ) -> Vec<Observable> {
        let mut hit = vec![false; new_rows.len()];
        for c in &hits {
            for &i in c {
                hit[i as usize] = true;
            }
        }
        let existing: BTreeMap<String, u32> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, o)| (o.symbol.clone(), i as u32))
            .collect();
        let mut map = vec![u32::MAX; new_rows.len()];
        let mut zeros = Vec::new();
        for (k, o) in new_rows.into_iter().enumerate() {
            if let Some(&i) = existing.get(&o.symbol) {
                map[k] = i;
            } else if !hit[k] {
                zeros.push(o);
            } else {
                map[k] = self.rows.len() as u32;
                let block = self.block_of(&o.given);
                self.rows.push(o);
                self.row_block.push(block);
            }
        }
        for (col, h) in self.columns.iter_mut().zip(hits) {
            col.extend(
                h.into_iter()
                    .map(|i| map[i as usize])
                    .filter(|&i| i != u32::MAX),
            );
            col.sort_unstable();
            col.dedup();
        }
        zeros
    }

    fn block_of(&mut self, given: &BTreeMap<String, u32>) -> Option<usize> {
        if given.is_empty() {
            return None;
        }
        Some(
            match self.left_marginals.iter().position(|m| &m.event == given) {
                Some(b) => b,
                None => {
                    self.left_marginals
                        .push(Observable::new(given.clone(), BTreeMap::new()));
                    self.left_marginals.len() - 1
                }
            },
        )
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

/// The conditioning-side variables an observed table omits that are not deterministic
/// functions of the conditioning side (more than one remaining response function): its cells
/// would pool strata with data-dependent weights. Empty = the table is a linear map of
/// `p(W_R | W_L)`.
pub fn pooled_left_variables(
    table: &ObservedTable,
    left: &[usize],
    funcs: &[VarFunctions],
) -> Vec<usize> {
    left.iter()
        .copied()
        .filter(|v| !table.variables.contains(v) && funcs[*v].len() != 1)
        .collect()
}

/// Build `P` for the observed tables of `observation` (Algorithm 1, generalised to the
/// observation map of Tier A2; experimental arms are appended by [`crate::compile()`] with
/// [`PMatrix::append_rows`]). Rows of a table are the cells `p{T_R = t_R | T_L = t_L}` that match
/// its condition and no missing cell; a conditioning-side variable the table omits must be a
/// deterministic function of the conditioning side (see [`pooled_left_variables`]): the strata
/// where it disagrees with that function have probability zero and are dropped, and it is
/// removed from the conditioning set. Tables without outcome-side variables carry no
/// information and are skipped. Rows that are zero for every response type (structurally zero
/// observables) are omitted and returned separately.
pub fn build_p(
    dag: &Dag,
    funcs: &[VarFunctions],
    types: &RightTypes,
    left: &[usize],
    observation: &Observation,
) -> (PMatrix, Vec<Observable>) {
    let right = &types.rvars;
    let (n_l, _) = configs(left, dag);
    let rtopo: Vec<usize> = dag
        .topo
        .iter()
        .copied()
        .filter(|v| right.contains(v))
        .collect();
    let mut values = vec![0u32; dag.n()];
    let decode = |vars: &[usize], idx: usize, values: &mut [u32]| {
        let mut x = idx;
        for &v in vars {
            values[v] = (x % dag.levels[v] as usize) as u32;
            x /= dag.levels[v] as usize;
        }
    };
    let names_of = |vars: &[usize], values: &[u32]| -> BTreeMap<String, u32> {
        vars.iter()
            .map(|&v| (dag.names[v].clone(), values[v]))
            .collect()
    };

    // candidate rows and, per table, the map (stratum, table cell) -> candidate row
    struct TableMap {
        tr: Vec<usize>,
        tr_strides: Vec<usize>,
        n_tr: usize,
        cell: Vec<u32>,
    }
    let mut cand: Vec<Observable> = Vec::new();
    let mut index: BTreeMap<String, u32> = BTreeMap::new();
    let mut maps: Vec<TableMap> = Vec::new();
    let det_left: Vec<usize> = dag
        .topo
        .iter()
        .copied()
        .filter(|v| left.contains(v))
        .collect();
    for t in &observation.tables {
        let tr: Vec<usize> = right
            .iter()
            .copied()
            .filter(|v| t.variables.contains(v))
            .collect();
        if tr.is_empty() {
            continue;
        }
        let tl: Vec<usize> = left
            .iter()
            .copied()
            .filter(|v| t.variables.contains(v))
            .collect();
        let omitted: Vec<usize> = det_left
            .iter()
            .copied()
            .filter(|v| !t.variables.contains(v))
            .collect();
        let (n_tr, tr_strides) = configs(&tr, dag);
        let mut cell = vec![u32::MAX; n_l * n_tr];
        for l in 0..n_l {
            decode(left, l, &mut values);
            let left_ok = t
                .condition
                .iter()
                .all(|(&v, &lv)| right.contains(&v) || values[v] == lv)
                && omitted.iter().all(|&h| {
                    let f = &funcs[h];
                    f.len() == 1 && values[h] == f.output(0, f.config_of(&values))
                });
            if !left_ok {
                continue;
            }
            let given = names_of(&tl, &values);
            for c in 0..n_tr {
                decode(&tr, c, &mut values);
                let ok = t.condition.iter().all(|(&v, &lv)| values[v] == lv)
                    && !t
                        .missing
                        .iter()
                        .any(|m| m.iter().all(|(&v, &lv)| values[v] == lv));
                if !ok {
                    continue;
                }
                let o = Observable::new(names_of(&tr, &values), given.clone());
                let i = *index.entry(o.symbol.clone()).or_insert_with(|| {
                    cand.push(o);
                    (cand.len() - 1) as u32
                });
                cell[l * n_tr + c] = i;
            }
        }
        maps.push(TableMap {
            tr,
            tr_strides,
            n_tr,
            cell,
        });
    }

    // columns over candidate rows
    let mut hit = vec![false; cand.len()];
    let mut raw_cols: Vec<Vec<u32>> = Vec::with_capacity(types.n_types);
    let mut assign = vec![0u32; dag.n()];
    for t in 0..types.n_types {
        types.fill(t, &mut assign);
        let mut col = Vec::new();
        for l in 0..n_l {
            decode(left, l, &mut values);
            for &v in &rtopo {
                let vf = &funcs[v];
                values[v] = vf.output(assign[v] as usize, vf.config_of(&values));
            }
            for m in &maps {
                let c: usize =
                    m.tr.iter()
                        .zip(&m.tr_strides)
                        .map(|(&v, &s)| values[v] as usize * s)
                        .sum();
                let i = m.cell[l * m.n_tr + c];
                if i != u32::MAX {
                    hit[i as usize] = true;
                    col.push(i);
                }
            }
        }
        raw_cols.push(col);
    }

    // compact: drop structural zeros
    let mut p = PMatrix {
        rows: Vec::new(),
        row_block: Vec::new(),
        left_marginals: Vec::new(),
        columns: vec![Vec::new(); types.n_types],
    };
    let zeros = p.append_rows(cand, raw_cols);
    (p, zeros)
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
