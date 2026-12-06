//! Backend-independent comparison of representations.
//!
//! Two backends (cddlib, lrslib) describe the same polyhedron differently: generator order,
//! ray scaling, the choice of vertex representatives modulo the lineality space and of the
//! lineality basis. [`VRep::equivalent`] and [`HRep::equivalent`] compare *minimal*
//! representations up to exactly those choices.

use std::collections::BTreeSet;

use num_rational::BigRational;
use num_traits::{Signed, Zero};

use crate::rational::Rational;
use crate::rep::{HRep, VRep};

/// A subspace in reduced row echelon form: rows with a leading 1 in `pivots[k]` and zeros in
/// every other pivot column.
struct Rref {
    rows: Vec<Vec<BigRational>>,
    pivots: Vec<usize>,
}

impl Rref {
    fn of<'a>(vectors: impl IntoIterator<Item = &'a [Rational]>) -> Rref {
        let mut r = Rref {
            rows: Vec::new(),
            pivots: Vec::new(),
        };
        for v in vectors {
            let mut v: Vec<BigRational> = v.iter().map(|x| x.as_big_rational().clone()).collect();
            r.reduce(&mut v);
            let Some(p) = v.iter().position(|x| !x.is_zero()) else {
                continue;
            };
            let lead = v[p].clone();
            v.iter_mut().for_each(|x| *x = &*x / &lead);
            for row in &mut r.rows {
                let f = row[p].clone();
                if !f.is_zero() {
                    for (a, b) in row.iter_mut().zip(&v) {
                        *a = &*a - &f * b;
                    }
                }
            }
            r.rows.push(v);
            r.pivots.push(p);
        }
        // canonical order: by pivot column
        let mut idx: Vec<usize> = (0..r.rows.len()).collect();
        idx.sort_by_key(|&k| r.pivots[k]);
        Rref {
            rows: idx.iter().map(|&k| r.rows[k].clone()).collect(),
            pivots: idx.iter().map(|&k| r.pivots[k]).collect(),
        }
    }

    /// `v` minus its component along the subspace (zero in every pivot column).
    fn reduce(&self, v: &mut [BigRational]) {
        for (row, &p) in self.rows.iter().zip(&self.pivots) {
            let f = v[p].clone();
            if !f.is_zero() {
                for (a, b) in v.iter_mut().zip(row) {
                    *a = &*a - &f * b;
                }
            }
        }
    }

    fn reduced(&self, v: &[Rational]) -> Vec<BigRational> {
        let mut w: Vec<BigRational> = v.iter().map(|x| x.as_big_rational().clone()).collect();
        self.reduce(&mut w);
        w
    }
}

/// `v` scaled by a positive factor so that its first nonzero entry is ±1 (`None` for zero).
fn direction(v: Vec<BigRational>) -> Option<Vec<BigRational>> {
    let lead = v.iter().find(|x| !x.is_zero())?.abs();
    Some(v.into_iter().map(|x| x / &lead).collect())
}

impl VRep {
    /// Whether `self` and `other` are the same *minimal* V-representation up to backend
    /// conventions: the same lineality space, the same points modulo it, and the same rays
    /// modulo it up to positive scaling (order and multiplicity ignored).
    pub fn equivalent(&self, other: &VRep) -> bool {
        if self.dim() != other.dim() || self.is_empty() != other.is_empty() {
            return false;
        }
        let (la, lb) = (Rref::of(self.lines()), Rref::of(other.lines()));
        if la.rows != lb.rows {
            return false;
        }
        let points = |v: &VRep| -> BTreeSet<Vec<BigRational>> {
            v.points().map(|p| la.reduced(p)).collect()
        };
        let rays = |v: &VRep| -> BTreeSet<Vec<BigRational>> {
            v.rays().filter_map(|r| direction(la.reduced(r))).collect()
        };
        points(self) == points(other) && rays(self) == rays(other)
    }
}

impl HRep {
    /// Whether `self` and `other` are the same *minimal* H-representation up to backend
    /// conventions: the same span of equations, and the same inequalities modulo that span up
    /// to positive scaling (order and multiplicity ignored).
    pub fn equivalent(&self, other: &HRep) -> bool {
        if self.dim() != other.dim() {
            return false;
        }
        let eqs = |h: &HRep| {
            Rref::of(
                h.rows()
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| h.is_linearity(*i))
                    .map(|(_, r)| r.as_slice()),
            )
        };
        let (ea, eb) = (eqs(self), eqs(other));
        if ea.rows != eb.rows {
            return false;
        }
        let ineqs = |h: &HRep| -> BTreeSet<Vec<BigRational>> {
            h.rows()
                .iter()
                .enumerate()
                .filter(|(i, _)| !h.is_linearity(*i))
                .filter_map(|(_, r)| direction(ea.reduced(r)))
                .collect()
        };
        ineqs(self) == ineqs(other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rep::Generator;

    fn q(v: &[i64]) -> Vec<Rational> {
        v.iter().map(|&x| Rational::from(x)).collect()
    }

    #[test]
    fn vrep_equivalence_ignores_representatives_scaling_and_order() {
        // {(t, s) : s >= 0} with lineality (1, 0): different point representatives, ray
        // scaling and line basis
        let a = VRep::new(
            2,
            vec![
                Generator::Point(q(&[0, 0])),
                Generator::Ray(q(&[0, 1])),
                Generator::Line(q(&[1, 0])),
            ],
        )
        .unwrap();
        let b = VRep::new(
            2,
            vec![
                Generator::Line(q(&[-3, 0])),
                Generator::Ray(q(&[5, 2])),
                Generator::Point(q(&[7, 0])),
            ],
        )
        .unwrap();
        assert!(a.equivalent(&b));
        let c = VRep::new(
            2,
            vec![
                Generator::Point(q(&[0, 1])),
                Generator::Ray(q(&[0, 1])),
                Generator::Line(q(&[1, 0])),
            ],
        )
        .unwrap();
        assert!(!a.equivalent(&c));
        let d = VRep::new(
            2,
            vec![
                Generator::Point(q(&[0, 0])),
                Generator::Ray(q(&[0, -1])),
                Generator::Line(q(&[1, 0])),
            ],
        )
        .unwrap();
        assert!(!a.equivalent(&d));
    }

    #[test]
    fn hrep_equivalence_modulo_equations() {
        // x + y = 1, x >= 0 written two ways
        let a = HRep::new(2, vec![q(&[-1, 1, 1]), q(&[0, 1, 0])], [0]).unwrap();
        let b = HRep::new(2, vec![q(&[2, -2, 0]), q(&[2, -2, -2])], [1]).unwrap();
        // b: 2 - 2x >= 0 (x <= 1, i.e. y >= 0 on the line), 2 - 2x - 2y = 0
        assert!(!a.equivalent(&b));
        let c = HRep::new(2, vec![q(&[3, -3, -3]), q(&[-1, 0, 1]), q(&[0, 2, 0])], [0]).unwrap();
        // c: the same line, and x >= 0 written as 2x >= 0 plus a redundant-looking row
        // -1 + y >= 0 which is a different inequality: not equivalent
        assert!(!a.equivalent(&c));
        let d = HRep::new(2, vec![q(&[0, 2, 0]), q(&[3, -3, -3])], [1]).unwrap();
        assert!(a.equivalent(&d));
        // x >= 0 is the same as 1 - y >= 0 modulo x + y = 1
        let e = HRep::new(2, vec![q(&[1, 1, 1]), q(&[1, 0, -1])], []).unwrap();
        let f = HRep::new(2, vec![q(&[-1, 1, 1]), q(&[1, 0, -1])], [0]).unwrap();
        assert!(a.equivalent(&f));
        assert!(!a.equivalent(&e));
    }
}
