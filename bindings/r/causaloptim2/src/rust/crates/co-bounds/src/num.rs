//! Exact rationals and the small amount of exact linear algebra the bounds need: canonical
//! rational strings (bound-result schema `rational`), reduced row echelon forms whose pivots are
//! the *last* nonzero coordinates, null spaces, and primitive integer scaling.

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

/// The exact number type used throughout the crate.
pub type Q = BigRational;

/// Zero.
pub fn zero() -> Q {
    Q::zero()
}

/// One.
pub fn one() -> Q {
    Q::one()
}

/// An integer as a rational.
pub fn int(n: i64) -> Q {
    Q::from_integer(BigInt::from(n))
}

/// Canonical string: `"p/q"` (q ≥ 2, reduced) or an integer; zero is `"0"`.
pub fn to_string(q: &Q) -> String {
    if q.denom().is_one() {
        q.numer().to_string()
    } else {
        format!("{}/{}", q.numer(), q.denom())
    }
}

/// Parse a rational strictly in the canonical form of the bound-result schema (`0`,
/// `-?[1-9][0-9]*(/([2-9]|[1-9][0-9]+))?`, reduced).
pub fn parse_canonical(s: &str) -> Result<Q, String> {
    let q = parse_lenient(s)?;
    if to_string(&q) != s {
        return Err(format!(
            "rational {s:?} is not in canonical reduced form (expected {:?})",
            to_string(&q)
        ));
    }
    Ok(q)
}

/// Parse `a`, `a/b`, or a finite decimal with an optional exponent (`0.25`, `-1.5e-3`), with
/// an optional sign; exact. Used for user data (probabilities, counts).
pub fn parse_lenient(s: &str) -> Result<Q, String> {
    let t = s.trim();
    let (neg, body) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let bad = || format!("not a rational number: {s:?}");
    let q = if let Some((a, b)) = body.split_once('/') {
        let a = parse_decimal(a).ok_or_else(bad)?;
        let b = parse_decimal(b).ok_or_else(bad)?;
        if b.is_zero() {
            return Err(format!("zero denominator in {s:?}"));
        }
        a / b
    } else {
        parse_decimal(body).ok_or_else(bad)?
    };
    Ok(if neg { -q } else { q })
}

fn parse_decimal(s: &str) -> Option<Q> {
    if s.is_empty() {
        return None;
    }
    if let Some((mant, exp)) = s.split_once(['e', 'E']) {
        let m = parse_decimal(mant)?;
        let e: i32 = exp.parse().ok()?;
        if e.unsigned_abs() > 4096 {
            return None;
        }
        let p = Q::from_integer(num_traits::pow(
            BigInt::from(10u32),
            e.unsigned_abs() as usize,
        ));
        return Some(if e >= 0 { m * p } else { m / p });
    }
    let (ip, fp) = match s.split_once('.') {
        Some((i, f)) => (i, f),
        None => (s, ""),
    };
    if ip.is_empty() && fp.is_empty() {
        return None;
    }
    if !ip.bytes().all(|b| b.is_ascii_digit()) || !fp.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let digits = format!("{ip}{fp}");
    let n: BigInt = if digits.is_empty() {
        BigInt::zero()
    } else {
        digits.parse().ok()?
    };
    let d = num_traits::pow(BigInt::from(10u32), fp.len());
    Some(Q::new(n, d))
}

/// Nearest `f64`.
pub fn to_f64(q: &Q) -> f64 {
    q.to_f64().unwrap_or(f64::NAN)
}

/// Exact rational value of a finite `f64` (for numeric input that must enter exact arithmetic).
pub fn from_f64(x: f64) -> Option<Q> {
    Q::from_float(x)
}

/// A basis of the null space `{x : M x = 0}` of a matrix given by rows (each of length `n`),
/// in reduced form with pivots on the last coordinates (see [`rref_last`]).
pub fn null_space(rows: &[Vec<Q>], n: usize) -> Vec<Vec<Q>> {
    // Standard RREF of M (pivots from the left), then read off the null space.
    let mut m: Vec<Vec<Q>> = rows.to_vec();
    let mut pivots: Vec<usize> = Vec::new();
    let mut r = 0usize;
    for c in 0..n {
        if r == m.len() {
            break;
        }
        let Some(p) = (r..m.len()).find(|&i| !m[i][c].is_zero()) else {
            continue;
        };
        m.swap(r, p);
        let inv = m[r][c].recip();
        for x in m[r].iter_mut() {
            *x = &*x * &inv;
        }
        for i in 0..m.len() {
            if i != r && !m[i][c].is_zero() {
                let f = m[i][c].clone();
                let (a, b) = if i < r {
                    let (lo, hi) = m.split_at_mut(r);
                    (&mut lo[i], &hi[0])
                } else {
                    let (lo, hi) = m.split_at_mut(i);
                    (&mut hi[0], &lo[r])
                };
                for (x, y) in a.iter_mut().zip(b.iter()) {
                    if !y.is_zero() {
                        *x = &*x - &(&f * y);
                    }
                }
            }
        }
        pivots.push(c);
        r += 1;
    }
    let free: Vec<usize> = (0..n).filter(|c| !pivots.contains(c)).collect();
    let mut basis = Vec::with_capacity(free.len());
    for &f in &free {
        let mut v = vec![zero(); n];
        v[f] = one();
        for (i, &pc) in pivots.iter().enumerate() {
            v[pc] = -m[i][f].clone();
        }
        basis.push(v);
    }
    rref_last(basis)
}

/// Reduced row echelon form of the span of `vectors` with pivots on the **last** nonzero
/// coordinates: every returned vector `b_k` has `b_k[π_k] = 1`, every other returned vector is
/// zero at `π_k`, and `b_k` is zero after `π_k`. Returned with ascending pivots. Zero vectors
/// and dependent vectors are dropped.
pub fn rref_last(vectors: Vec<Vec<Q>>) -> Vec<Vec<Q>> {
    let mut rows: Vec<Vec<Q>> = vectors;
    let n = rows.first().map_or(0, Vec::len);
    let mut done: Vec<(usize, Vec<Q>)> = Vec::new();
    let mut r = 0usize;
    for c in (0..n).rev() {
        if r == rows.len() {
            break;
        }
        let Some(p) = (r..rows.len()).find(|&i| !rows[i][c].is_zero()) else {
            continue;
        };
        rows.swap(r, p);
        let inv = rows[r][c].recip();
        for x in rows[r].iter_mut() {
            *x = &*x * &inv;
        }
        let piv = rows[r].clone();
        for (i, row) in rows.iter_mut().enumerate() {
            if i != r && !row[c].is_zero() {
                let f = row[c].clone();
                for (x, y) in row.iter_mut().zip(piv.iter()) {
                    if !y.is_zero() {
                        *x = &*x - &(&f * y);
                    }
                }
            }
        }
        for (_, row) in done.iter_mut() {
            if !row[c].is_zero() {
                let f = row[c].clone();
                for (x, y) in row.iter_mut().zip(piv.iter()) {
                    if !y.is_zero() {
                        *x = &*x - &(&f * y);
                    }
                }
            }
        }
        done.push((c, piv));
        r += 1;
    }
    done.sort_by_key(|(c, _)| *c);
    done.into_iter().map(|(_, v)| v).collect()
}

/// The pivot (last nonzero coordinate) of a vector produced by [`rref_last`].
pub fn last_nonzero(v: &[Q]) -> Option<usize> {
    v.iter().rposition(|x| !x.is_zero())
}

/// Reduce `x` modulo the span of an [`rref_last`] basis: the unique representative of
/// `x + span` that is zero at every pivot.
pub fn reduce(x: &mut [Q], basis: &[Vec<Q>]) {
    for b in basis {
        let p = last_nonzero(b).expect("basis vectors are nonzero");
        if !x[p].is_zero() {
            let f = x[p].clone();
            for (xi, bi) in x.iter_mut().zip(b.iter()) {
                if !bi.is_zero() {
                    *xi = &*xi - &(&f * bi);
                }
            }
        }
    }
}

/// True if `x` lies in the span of an [`rref_last`] basis.
pub fn in_span(x: &[Q], basis: &[Vec<Q>]) -> bool {
    let mut y = x.to_vec();
    reduce(&mut y, basis);
    y.iter().all(Zero::is_zero)
}

/// Scale `x` by a positive rational so that it is a primitive integer vector (the gcd of the
/// entries is 1). The zero vector is left unchanged.
pub fn primitive(x: &mut [Q]) {
    if x.iter().all(Zero::is_zero) {
        return;
    }
    let mut l = BigInt::one();
    for v in x.iter() {
        l = l.lcm(v.denom());
    }
    let mut g = BigInt::zero();
    for v in x.iter() {
        let n = v.numer() * (&l / v.denom());
        g = g.gcd(&n);
    }
    let f = Q::new(l, g.abs());
    for v in x.iter_mut() {
        *v = &*v * &f;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(xs: &[i64]) -> Vec<Q> {
        xs.iter().map(|&x| int(x)).collect()
    }

    #[test]
    fn canonical_strings() {
        assert_eq!(to_string(&Q::new(2.into(), 4.into())), "1/2");
        assert_eq!(to_string(&int(-3)), "-3");
        assert_eq!(to_string(&zero()), "0");
        assert!(parse_canonical("1/2").is_ok());
        assert!(parse_canonical("2/4").is_err());
        assert!(parse_canonical("-0").is_err());
        assert!(parse_canonical("3/1").is_err());
        assert_eq!(parse_lenient("0.25").unwrap(), Q::new(1.into(), 4.into()));
        assert_eq!(
            parse_lenient("-3/6").unwrap(),
            Q::new((-1).into(), 2.into())
        );
        assert_eq!(parse_lenient(".5").unwrap(), Q::new(1.into(), 2.into()));
        assert_eq!(parse_lenient("1e3").unwrap(), int(1000));
        assert_eq!(
            parse_lenient("2.5E-2").unwrap(),
            Q::new(1.into(), 40.into())
        );
        assert!(parse_lenient("e3").is_err());
        assert!(parse_lenient("1/0").is_err());
    }

    #[test]
    fn null_space_of_block_sums() {
        // columns [1, p1, p2, p3, p4] of a two-block P: identities 1 = p1 + p2 = p3 + p4.
        let rows = vec![
            v(&[1, 1, 0, 1, 0]),
            v(&[1, 0, 1, 1, 0]),
            v(&[1, 1, 0, 0, 1]),
            v(&[1, 0, 1, 0, 1]),
        ];
        let ns = null_space(&rows, 5);
        assert_eq!(ns.len(), 2);
        for b in &ns {
            for r in &rows {
                let s: Q = r.iter().zip(b).map(|(a, b)| a * b).sum();
                assert!(s.is_zero());
            }
        }
        assert_eq!(last_nonzero(&ns[0]), Some(2));
        assert_eq!(last_nonzero(&ns[1]), Some(4));
        // reducing p2 gives 1 - p1
        let mut t = v(&[0, 0, 1, 0, 0]);
        reduce(&mut t, &ns);
        assert_eq!(t, v(&[1, -1, 0, 0, 0]));
    }

    #[test]
    fn primitive_scaling() {
        let mut x = vec![
            Q::new(1.into(), 2.into()),
            Q::new((-3).into(), 4.into()),
            zero(),
        ];
        primitive(&mut x);
        assert_eq!(x, v(&[2, -3, 0]));
    }
}
