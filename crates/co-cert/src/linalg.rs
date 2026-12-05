//! Small exact linear algebra over `Q`: independent rows, ranks and inverses. All selections
//! are exact (1.x used a floating-point QR for selection only).

use co_bounds::num::{self, Q};
use num_traits::Zero;

/// An incremental echelon basis: rows are added one by one and kept if independent.
#[derive(Default)]
struct Echelon {
    /// Reduced rows with their pivot column.
    rows: Vec<(usize, Vec<Q>)>,
}

impl Echelon {
    /// Reduce `v` by the basis; if a nonzero remainder is left, add it and return true.
    fn add(&mut self, mut v: Vec<Q>) -> bool {
        for (c, r) in &self.rows {
            if !v[*c].is_zero() {
                let f = v[*c].clone();
                for (x, y) in v.iter_mut().zip(r) {
                    if !y.is_zero() {
                        *x -= &f * y;
                    }
                }
            }
        }
        let Some(c) = v.iter().position(|x| !x.is_zero()) else {
            return false;
        };
        let inv = v[c].recip();
        for x in v.iter_mut() {
            *x = &*x * &inv;
        }
        for (_, r) in self.rows.iter_mut() {
            if !r[c].is_zero() {
                let f = r[c].clone();
                for (x, y) in r.iter_mut().zip(&v) {
                    if !y.is_zero() {
                        *x -= &f * y;
                    }
                }
            }
        }
        self.rows.push((c, v));
        true
    }
}

/// Indices of a maximal independent subset of `rows`, chosen greedily in order.
pub fn independent_rows(rows: &[Vec<Q>]) -> Vec<usize> {
    let mut e = Echelon::default();
    rows.iter()
        .enumerate()
        .filter(|(_, r)| e.add((*r).clone()))
        .map(|(i, _)| i)
        .collect()
}

/// Indices (from `cols`) of a maximal independent set of columns of the matrix `m` (given by
/// rows), chosen greedily in the order of `cols`.
pub fn independent_columns(m: &[Vec<Q>], cols: &[usize]) -> Vec<usize> {
    let mut e = Echelon::default();
    cols.iter()
        .copied()
        .filter(|&j| e.add(m.iter().map(|r| r[j].clone()).collect()))
        .collect()
}

/// The inverse of a square matrix (Gauss–Jordan), or `None` if it is singular. This is the
/// matrix inverse (1.x `qsolve_inv`, not `rcdd::qinv`).
pub fn inverse(a: &[Vec<Q>]) -> Option<Vec<Vec<Q>>> {
    let r = a.len();
    let mut m: Vec<Vec<Q>> = a
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let mut v = row.clone();
            v.extend((0..r).map(|k| if k == i { num::one() } else { num::zero() }));
            v
        })
        .collect();
    for col in 0..r {
        let piv = (col..r).find(|&i| !m[i][col].is_zero())?;
        m.swap(col, piv);
        let inv = m[col][col].recip();
        for x in m[col].iter_mut() {
            *x = &*x * &inv;
        }
        let prow = m[col].clone();
        for (i, row) in m.iter_mut().enumerate() {
            if i != col && !row[col].is_zero() {
                let f = row[col].clone();
                for (x, y) in row.iter_mut().zip(&prow) {
                    if !y.is_zero() {
                        *x -= &f * y;
                    }
                }
            }
        }
    }
    Some(m.into_iter().map(|row| row[r..].to_vec()).collect())
}

/// `A x`.
pub fn mat_vec(a: &[Vec<Q>], x: &[Q]) -> Vec<Q> {
    a.iter()
        .map(|row| {
            row.iter()
                .zip(x)
                .filter(|(a, b)| !a.is_zero() && !b.is_zero())
                .map(|(a, b)| a * b)
                .sum()
        })
        .collect()
}

/// `C(n, k)`, saturating at `u128::MAX`.
pub fn binomial(n: usize, k: usize) -> u128 {
    if k > n {
        return 0;
    }
    let k = k.min(n - k);
    let mut c: u128 = 1;
    for i in 0..k {
        // c * (n - i) / (i + 1) stays an integer at every step
        match c.checked_mul((n - i) as u128) {
            Some(x) => c = x / (i as u128 + 1),
            None => return u128::MAX,
        }
    }
    c
}

/// Visit every `k`-subset of `0..n` in lexicographic order until `f` returns false.
pub fn for_each_combination(n: usize, k: usize, mut f: impl FnMut(&[usize]) -> bool) {
    if k > n {
        return;
    }
    let mut idx: Vec<usize> = (0..k).collect();
    loop {
        if !f(&idx) {
            return;
        }
        // advance
        let mut i = k;
        loop {
            if i == 0 {
                return;
            }
            i -= 1;
            if idx[i] < n - k + i {
                idx[i] += 1;
                for j in i + 1..k {
                    idx[j] = idx[j - 1] + 1;
                }
                break;
            }
            if i == 0 {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(n: i64) -> Q {
        num::int(n)
    }

    #[test]
    fn inverse_is_a_matrix_inverse() {
        let a = vec![vec![q(1), q(0)], vec![q(1), q(1)]];
        let inv = inverse(&a).unwrap();
        assert_eq!(inv, vec![vec![q(1), q(0)], vec![q(-1), q(1)]]);
        assert!(inverse(&[vec![q(1), q(2)], vec![q(2), q(4)]]).is_none());
    }

    #[test]
    fn independent_rows_and_columns() {
        let m = vec![
            vec![q(1), q(1), q(0)],
            vec![q(2), q(2), q(0)],
            vec![q(0), q(1), q(1)],
        ];
        assert_eq!(independent_rows(&m), vec![0, 2]);
        assert_eq!(independent_columns(&m, &[0, 1, 2]), vec![0, 1]);
        assert_eq!(independent_columns(&m, &[2, 1, 0]), vec![2, 1]);
    }

    #[test]
    fn combinations_and_binomials() {
        let mut seen = Vec::new();
        for_each_combination(4, 2, |c| {
            seen.push(c.to_vec());
            true
        });
        assert_eq!(seen.len() as u128, binomial(4, 2));
        assert_eq!(seen[0], vec![0, 1]);
        assert_eq!(seen[5], vec![2, 3]);
        assert_eq!(binomial(30, 7), 2_035_800);
        let mut n0 = 0;
        for_each_combination(3, 0, |c| {
            assert!(c.is_empty());
            n0 += 1;
            true
        });
        assert_eq!(n0, 1);
    }
}
