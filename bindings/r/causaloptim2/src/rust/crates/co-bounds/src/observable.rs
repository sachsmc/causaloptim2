//! Testable implications of the model on the observables (causaloptim 1.x
//! `create_causalmodel`: V→H of the columns of `P`), in canonical form.
//!
//! The facets of the observable polytope `conv{P_j}` are computed by the backend, reduced
//! modulo the domain identities ([`Domain`]) and scaled to primitive integer vectors, so the
//! result does not depend on the backend's choice of representative or on row order. As in
//! 1.x, the standard probability constraints are flagged and omitted from the bound result:
//! a facet is standard if it is (equivalent on the domain to) the non-negativity of one
//! observable, or reads `1 - Σ_{i∈S} p_i ≥ 0` for cells `S` of one stratum (the 1.x rule).
//! The equations of the affine hull are listed only beyond the standard ones (cells of a
//! stratum summing to one).

use std::collections::BTreeSet;

use num_traits::{One, Zero};

use crate::ast::{ObservableConstraint, Rat, Relation};
use crate::backend::{BackendError, Generators, HMatrix, PolyBackend};
use crate::dual::DualProblem;
use crate::normalize::Domain;
use crate::num::{self, Q};

/// One canonical facet or equation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanonicalRow {
    /// `>=` (facet) or `==` (equation).
    pub relation: Relation,
    /// Dense `[constant, coefficient per observable]`, primitive integer.
    pub row: Vec<Q>,
    /// True for a standard probability constraint (omitted from the bound result).
    pub standard: bool,
}

/// The observable constraints of a model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObservableConstraints {
    /// The backend's H-representation of the observable polytope (rows over the observables
    /// in `P`'s row order).
    pub hrep: HMatrix,
    /// Every facet, canonical, sorted, deduplicated (standard ones included and flagged).
    pub facets: Vec<CanonicalRow>,
    /// Equations beyond the standard ones (a canonical basis of the identities modulo the
    /// standard stratum sums).
    pub equations: Vec<CanonicalRow>,
}

/// Canonical primitive form of a facet `row` (dense `[b, r…]`, meaning `b + r·p ≥ 0`).
pub fn canonical_facet(domain: &Domain, row: &[Q]) -> Vec<Q> {
    let mut v = row.to_vec();
    domain.reduce(&mut v);
    num::primitive(&mut v);
    v
}

/// Strata: for each observable, the index of its stratum key. The engine passes
/// [`co_lp::Observable::stratum_key`] (observed table, conditioning configuration, arm), which
/// for the joint regime groups the cells by conditioning configuration as 1.x does.
pub fn strata<K: PartialEq>(givens: &[K]) -> Vec<usize> {
    let mut keys: Vec<&K> = Vec::new();
    givens
        .iter()
        .map(|g| match keys.iter().position(|k| *k == g) {
            Some(i) => i,
            None => {
                keys.push(g);
                keys.len() - 1
            }
        })
        .collect()
}

fn is_standard(domain: &Domain, strata: &[usize], f: &[Q]) -> bool {
    let m = strata.len();
    // non-negativity of one observable
    for i in 0..m {
        let mut e = vec![num::zero(); m + 1];
        e[i + 1] = num::one();
        if canonical_facet(domain, &e) == f {
            return true;
        }
    }
    // 1.x: 1 - Σ_{i∈S} p_i ≥ 0 with S inside one stratum
    if f[0].is_one() {
        let minus_one = -Q::one();
        let support: Vec<usize> = (0..m).filter(|&i| !f[i + 1].is_zero()).collect();
        if !support.is_empty()
            && support.iter().all(|&i| f[i + 1] == minus_one)
            && support.iter().all(|&i| strata[i] == strata[support[0]])
        {
            return true;
        }
    }
    false
}

/// Compute the observable constraints of the polytope spanned by `columns` (each lists the
/// rows of `P` holding a 1) over `domain` (whose symbols are the rows of `P`).
pub fn observable_constraints<K: PartialEq>(
    domain: &Domain,
    givens: &[K],
    columns: &[Vec<u32>],
    backend: &dyn PolyBackend,
) -> Result<ObservableConstraints, BackendError> {
    let m = domain.symbols().len();
    let mut uniq: Vec<&Vec<u32>> = Vec::new();
    for c in columns {
        if !uniq.contains(&c) {
            uniq.push(c);
        }
    }
    let points: Vec<Vec<Q>> = uniq
        .iter()
        .map(|c| {
            let mut p = vec![num::zero(); m];
            for &i in c.iter() {
                p[i as usize] = num::one();
            }
            p
        })
        .collect();
    let hrep = backend.v_to_h(m, &points)?;
    Ok(finish(hrep, domain, givens))
}

/// The observable constraints of a model **with constraint rows** `B q (≤|=) d`, where the
/// observable set is `F = {P q : q ≥ 0, 1ᵀq = 1, B q (≤|=) d}` rather than `conv{P_j}`.
///
/// By Farkas' lemma, `c + a·p ≤ 0` is valid on `F` iff `(c, a) = (r₀ + d·r_B, r_P)` for some
/// `r` in the recession cone of the lower-bound dual polyhedron (`r₀ 1 + Pᵀr_P + Bᵀr_B ≤ 0`,
/// `r_≤ ≤ 0`). So the images of its extreme rays (inequalities) and lines (equations)
/// describe `F`; the backend removes redundant rows and finds the implicit equations. Also
/// returns the domain of `F` (the identities of `domain` plus the equations of `F`), the
/// right one for canonical terms. `F` must be nonempty.
pub fn observable_constraints_from_dual<K: PartialEq>(
    domain: &Domain,
    givens: &[K],
    dual: &DualProblem,
    generators: &Generators,
    backend: &dyn PolyBackend,
) -> Result<(ObservableConstraints, Domain), BackendError> {
    let m = domain.symbols().len();
    let image = |r: &[Q]| -> Vec<Q> {
        // c + a·p ≤ 0  ->  cdd row [-c, -a]
        dual.term_of(r).into_iter().map(|x| -x).collect()
    };
    let mut rows: Vec<Vec<Q>> = Vec::new();
    let mut linearity = BTreeSet::new();
    for r in &generators.rays {
        rows.push(image(r));
    }
    for l in &generators.lines {
        linearity.insert(rows.len());
        rows.push(image(l));
    }
    // the identities of conv{P_j} hold on F as well
    for id in domain.identities() {
        linearity.insert(rows.len());
        rows.push(id.clone());
    }
    let canonical = backend.canonicalize_h(&HMatrix {
        dim: m,
        rows,
        linearity,
    })?;
    let mut ids: Vec<Vec<Q>> = domain.identities().to_vec();
    ids.extend(
        canonical
            .linearity
            .iter()
            .map(|&i| canonical.rows[i].clone()),
    );
    let f_domain = Domain::with_identities(domain.symbols().to_vec(), ids);
    let oc = finish(canonical, &f_domain, givens);
    Ok((oc, f_domain))
}

fn finish<K: PartialEq>(hrep: HMatrix, domain: &Domain, givens: &[K]) -> ObservableConstraints {
    let st = strata(givens);
    let mut facets: Vec<CanonicalRow> = Vec::new();
    for (i, r) in hrep.rows.iter().enumerate() {
        if hrep.linearity.contains(&i) {
            continue;
        }
        let f = canonical_facet(domain, r);
        if f.iter().all(Zero::is_zero) {
            continue;
        }
        let standard = is_standard(domain, &st, &f);
        facets.push(CanonicalRow {
            relation: Relation::Ge,
            row: f,
            standard,
        });
    }
    facets.sort_by(|a, b| a.row.cmp(&b.row));
    facets.dedup_by(|a, b| a.row == b.row);
    let std_basis = standard_identities(domain, givens);
    let equations = modulo(&std_basis, domain.identities())
        .into_iter()
        .map(|row| CanonicalRow {
            relation: Relation::Eq,
            row,
            standard: false,
        })
        .collect();
    ObservableConstraints {
        hrep,
        facets,
        equations,
    }
}

/// The standard identities (each stratum's cells sum to one, where that holds on the
/// domain), as an [`num::rref_last`] basis over `[constant, p…]`.
pub fn standard_identities<K: PartialEq>(domain: &Domain, givens: &[K]) -> Vec<Vec<Q>> {
    let m = domain.symbols().len();
    let st = strata(givens);
    let n_strata = st.iter().copied().max().map_or(0, |x| x + 1);
    let mut ids: Vec<Vec<Q>> = Vec::new();
    for s in 0..n_strata {
        let mut v = vec![num::zero(); m + 1];
        v[0] = -Q::one();
        for i in 0..m {
            if st[i] == s {
                v[i + 1] = num::one();
            }
        }
        if domain.is_identity(&v) {
            ids.push(v);
        }
    }
    num::rref_last(ids)
}

/// A canonical basis of `span(vectors)` modulo `span(basis)` (an [`num::rref_last`] basis):
/// each vector is reduced by `basis`, the results are put in reduced form, and each is scaled
/// to a primitive integer vector.
pub fn modulo(basis: &[Vec<Q>], vectors: &[Vec<Q>]) -> Vec<Vec<Q>> {
    let reduced: Vec<Vec<Q>> = vectors
        .iter()
        .map(|b| {
            let mut v = b.clone();
            num::reduce(&mut v, basis);
            v
        })
        .collect();
    num::rref_last(reduced)
        .into_iter()
        .map(|mut v| {
            num::primitive(&mut v);
            v
        })
        .collect()
}

impl ObservableConstraints {
    /// The rows for the bound result: non-standard facets, then the non-standard equations.
    pub fn listed(&self, domain: &Domain) -> Vec<ObservableConstraint> {
        self.facets
            .iter()
            .filter(|f| !f.standard)
            .chain(self.equations.iter())
            .map(|f| {
                let (c, coeffs) = domain.sparse(&f.row);
                ObservableConstraint {
                    relation: f.relation,
                    constant: Rat(c),
                    coefficients: coeffs,
                }
            })
            .collect()
    }
}
