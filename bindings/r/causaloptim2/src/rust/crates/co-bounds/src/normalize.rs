//! Canonical forms of affine terms modulo the identities of the observable domain.
//!
//! The dual polyhedron of the bounds LP has a lineality space whenever the observables satisfy
//! linear identities (cells summing to one within each stratum, plus any further equations of
//! the model's observable polytope). Its vertices are then only defined up to that space, and
//! so are the bound terms: `p_X_1_Y_1__Z_0` and `1 - p_X_0_Y_0__Z_0 - p_X_0_Y_1__Z_0 -
//! p_X_1_Y_0__Z_0` are the same function on the model. A [`Domain`] holds the identities
//! `{(c, a) : c + a·P_j = 0 for every column j of P}` (the affine hull of the observable
//! polytope) as a reduced basis with pivots on the **last** observables of the engine order,
//! and [`Domain::canonical`] maps every term to the unique representative that is zero at
//! those pivots. Two terms are equal on the model iff their canonical forms are equal.
//!
//! With the engine's parameter order (left configuration outer, right configuration inner,
//! first variable fastest) the pivots are the last cell of each stratum, which is also the
//! representative cddlib picks for causaloptim 1.x, so canonical terms usually read exactly
//! like the 1.x ones.

use std::collections::{BTreeMap, HashMap};

use num_traits::Zero;

use crate::ast::{Rat, Term};
use crate::num::{self, Q};

/// The observable coordinates and their identities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Domain {
    symbols: Vec<String>,
    index: HashMap<String, usize>,
    /// Identities over `[constant, p_1, …, p_m]`, reduced with pivots on the last coordinates.
    identities: Vec<Vec<Q>>,
}

impl Domain {
    /// The domain of a `P` matrix given by columns (`columns[j]` lists the rows holding a 1):
    /// the identities of the convex hull of the columns.
    pub fn from_columns(symbols: Vec<String>, columns: &[Vec<u32>]) -> Domain {
        let m = symbols.len();
        let mut rows: Vec<Vec<Q>> = Vec::with_capacity(columns.len());
        let mut seen = std::collections::HashSet::new();
        for c in columns {
            if !seen.insert(c.clone()) {
                continue;
            }
            let mut r = vec![num::zero(); m + 1];
            r[0] = num::one();
            for &i in c {
                r[i as usize + 1] = num::one();
            }
            rows.push(r);
        }
        let identities = num::null_space(&rows, m + 1);
        Domain::with_identities(symbols, identities)
    }

    /// A domain with given identities (vectors over `[constant, p…]`; reduced here).
    pub fn with_identities(symbols: Vec<String>, identities: Vec<Vec<Q>>) -> Domain {
        let index = symbols
            .iter()
            .enumerate()
            .map(|(i, s)| (s.clone(), i))
            .collect();
        Domain {
            symbols,
            index,
            identities: num::rref_last(identities),
        }
    }

    /// The observable symbols in coordinate order.
    pub fn symbols(&self) -> &[String] {
        &self.symbols
    }

    /// Coordinate of a symbol.
    pub fn index_of(&self, s: &str) -> Option<usize> {
        self.index.get(s).copied()
    }

    /// The identity basis over `[constant, p…]`.
    pub fn identities(&self) -> &[Vec<Q>] {
        &self.identities
    }

    /// Dense vector `[constant, coefficients…]` of a sparse form.
    pub fn dense(
        &self,
        constant: &Q,
        coefficients: &BTreeMap<String, Rat>,
    ) -> Result<Vec<Q>, String> {
        let mut v = vec![num::zero(); self.symbols.len() + 1];
        v[0] = constant.clone();
        for (s, c) in coefficients {
            let i = self
                .index_of(s)
                .ok_or_else(|| format!("observable {s} is not in the domain"))?;
            v[i + 1] = &v[i + 1] + &c.0;
        }
        Ok(v)
    }

    /// Sparse form `(constant, coefficients)` of a dense vector.
    pub fn sparse(&self, v: &[Q]) -> (Q, BTreeMap<String, Rat>) {
        let coeffs = self
            .symbols
            .iter()
            .zip(&v[1..])
            .filter(|(_, c)| !c.is_zero())
            .map(|(s, c)| (s.clone(), Rat(c.clone())))
            .collect();
        (v[0].clone(), coeffs)
    }

    /// Reduce a dense vector to its canonical representative.
    pub fn reduce(&self, v: &mut [Q]) {
        num::reduce(v, &self.identities);
    }

    /// The canonical form of a term (labels and active regions are kept).
    pub fn canonical(&self, t: &Term) -> Result<Term, String> {
        let mut v = self.dense(&t.constant.0, &t.coefficients)?;
        self.reduce(&mut v);
        let (c, coeffs) = self.sparse(&v);
        Ok(Term {
            constant: Rat(c),
            coefficients: coeffs,
            parameter_coefficients: t.parameter_coefficients.clone(),
            label: t.label.clone(),
            active: t.active.clone(),
        })
    }

    /// True if the affine function `v` (dense) is identically zero on the domain.
    pub fn is_identity(&self, v: &[Q]) -> bool {
        num::in_span(v, &self.identities)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balke_pearl_last_cell_is_eliminated() {
        // Two strata of two cells each: columns hit one cell per stratum.
        let syms: Vec<String> = ["a0", "b0", "a1", "b1"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let cols = vec![vec![0, 2], vec![0, 3], vec![1, 2], vec![1, 3]];
        let d = Domain::from_columns(syms, &cols);
        assert_eq!(d.identities().len(), 2);
        let t = Term::new(num::zero(), [("b0".to_string(), num::one())]);
        let c = d.canonical(&t).unwrap();
        assert_eq!(c.constant.0, num::one());
        assert_eq!(c.coefficients.len(), 1);
        assert_eq!(c.coefficients["a0"].0, num::int(-1));
    }
}
