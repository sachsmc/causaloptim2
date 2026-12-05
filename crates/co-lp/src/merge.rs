//! Column merging: identical columns of `[P; B; α]` describe response types the linear program
//! cannot tell apart, so they are merged into one column whose variable is the sum of theirs
//! (a generalisation of causaloptim 1.x `reduce.sets`). The map back to the response types is
//! kept for interpretation.

use std::collections::HashMap;

use co_query::Rational;
use serde::Serialize;

use crate::matrices::{ConstraintRow, Objective, ObjectiveTerm, PMatrix};

/// The content of one column of `[P; B; α]`: its `P` column, α entry and `B` entries.
type ColumnKey = (Vec<u32>, Option<Rational>, Vec<Rational>);

/// Groups of identical columns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ColumnMerge {
    /// For each merged column, the original columns (response types) it sums, ascending.
    pub groups: Vec<Vec<usize>>,
    /// For each original column, its merged column.
    pub column_of: Vec<usize>,
}

/// The matrices over one set of columns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LinearProblem {
    /// Column names (readable response-type names; merged columns join their members with
    /// ` | `).
    pub column_names: Vec<String>,
    /// `P` (with `P*`/`Λ` information).
    pub p: PMatrix,
    /// The objective, if the model has a query.
    pub objective: Option<Objective>,
    /// Rows of `B q (rel) d`.
    pub constraint_rows: Vec<ConstraintRow>,
}

impl LinearProblem {
    /// Number of columns.
    pub fn n_cols(&self) -> usize {
        self.p.n_cols()
    }

    /// Merge identical columns of `[P; B; α]`. Groups are in order of first occurrence.
    pub fn merge_columns(&self) -> ColumnMerge {
        let n = self.n_cols();
        let mut key_of: HashMap<ColumnKey, usize> = HashMap::new();
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut column_of = Vec::with_capacity(n);
        for j in 0..n {
            let key = (
                self.p.columns[j].clone(),
                self.objective.as_ref().map(|o| o.alpha[j].clone()),
                self.constraint_rows
                    .iter()
                    .map(|r| r.b[j].clone())
                    .collect::<Vec<_>>(),
            );
            let g = *key_of.entry(key).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[g].push(j);
            column_of.push(g);
        }
        ColumnMerge { groups, column_of }
    }

    /// The problem over the merged columns (each merged column is its first member's column,
    /// which equals every member's).
    ///
    /// Only `P`, α and the `B` rows are invariant within a group. The per-term indicators of
    /// the objective (`ObjectiveTerm::indicator`) are copied from each group's first member
    /// and may differ for the other members; read per-term indicators from the unmerged
    /// problem (`Compiled::full`) with [`ColumnMerge::column_of`].
    pub fn merged(&self, m: &ColumnMerge) -> LinearProblem {
        let rep: Vec<usize> = m.groups.iter().map(|g| g[0]).collect();
        let pick = |v: &[Rational]| rep.iter().map(|&j| v[j].clone()).collect::<Vec<_>>();
        LinearProblem {
            column_names: m
                .groups
                .iter()
                .map(|g| {
                    g.iter()
                        .map(|&j| self.column_names[j].as_str())
                        .collect::<Vec<_>>()
                        .join(" | ")
                })
                .collect(),
            p: PMatrix {
                rows: self.p.rows.clone(),
                row_block: self.p.row_block.clone(),
                left_marginals: self.p.left_marginals.clone(),
                columns: rep.iter().map(|&j| self.p.columns[j].clone()).collect(),
            },
            objective: self.objective.as_ref().map(|o| Objective {
                terms: o
                    .terms
                    .iter()
                    .map(|t| ObjectiveTerm {
                        coefficient: t.coefficient.clone(),
                        text: t.text.clone(),
                        indicator: rep.iter().map(|&j| t.indicator[j]).collect(),
                    })
                    .collect(),
                constant: o.constant.clone(),
                alpha: pick(&o.alpha),
            }),
            constraint_rows: self
                .constraint_rows
                .iter()
                .map(|r| ConstraintRow {
                    constraint: r.constraint,
                    text: r.text.clone(),
                    rel: r.rel,
                    b: pick(&r.b),
                    d: r.d.clone(),
                })
                .collect(),
        }
    }
}
