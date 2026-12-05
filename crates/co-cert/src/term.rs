//! Certificates for the terms of a bound result.
//!
//! * **Validity** ([`validity_certificate`], [`verify_validity`]): a dual-feasible `y` whose term
//!   is *literally* the published term `t` (`y₀ + d·y_B = t₀`, `y_P = t_P`). Weak duality then
//!   gives `t(p) ≤ αᵀq` (lower bound) or `t(p) ≥ αᵀq` (upper bound) for every response-type
//!   distribution `q` compatible with `p` and the constraint rows (Lean
//!   `CausalOptim.Bound.dual_certificate_le_lowerBound`, `upperBound_le_dual_certificate`; in
//!   Lean's convention `u = −y_B` and the rows read `B q ≥ d`). Checking is a finite list of
//!   exact rational comparisons and needs no LP.
//! * **Sharpness** ([`term_witness`], [`verify_witness`]): a primal `q` with `q ≥ 0`, `1ᵀq = 1`,
//!   `P q = p`, `B q (≤|=) d` and `αᵀq = t(p)`. With the validity certificate this proves that
//!   `t(p)` is the exact LP optimum at `p` (the bound is attained, and `t` is an active term).
//!   The witness comes from the LP restricted to the face where `t` is attained:
//!   `Σ_j (α_j − t₀ − t_P·P_j) q_j = 0` (by validity the left side is `≥ 0` (lower) or `≤ 0`
//!   (upper) on the feasible set, so this one equation forces complementary slackness; with no
//!   constraint rows it is exactly 1.x's restriction to the tight columns).

use co_bounds::num::{self, Q};
use co_bounds::{LpOutcome, PolyBackend, Side};
use co_lp::RowRel;
use num_traits::Zero;

use crate::lp::BoundsLp;
use crate::CertError;

/// Find a validity certificate for the dense term `t` (`[constant, coefficient per
/// observable]`) on `side`.
///
/// Without constraint rows the certificate is `y = t` itself (it is checked, not assumed).
/// With constraint rows, `y_P = t_P` and `y₀ = t₀ − d·y_B` leave `y_B` free: `hint` (a dual
/// vertex whose term reduces to `t`) is tried first, and otherwise an LP over `y_B` finds one.
/// Fails with [`CertError::NotValid`] if `t` is not a valid bound term.
pub fn validity_certificate(
    lp: &BoundsLp,
    side: Side,
    t: &[Q],
    hint: Option<&[Q]>,
    backend: &dyn PolyBackend,
) -> Result<Vec<Q>, CertError> {
    let m = lp.n_obs();
    let k = lp.rows.len();
    if t.len() != m + 1 {
        return Err(CertError::Input(format!(
            "term has {} entries, expected {}",
            t.len(),
            m + 1
        )));
    }
    let with_yb = |yb: &[Q]| -> Vec<Q> {
        let mut y0 = t[0].clone();
        for (r, x) in lp.rows.iter().zip(yb) {
            y0 -= &r.d * x;
        }
        std::iter::once(y0)
            .chain(t[1..].iter().cloned())
            .chain(yb.iter().cloned())
            .collect()
    };
    if k == 0 {
        let y = with_yb(&[]);
        return match lp.check_dual(side, &y) {
            Ok(()) => Ok(y),
            Err(e) => Err(CertError::NotValid(e)),
        };
    }
    if let Some(h) = hint {
        if h.len() == lp.dual_dim() {
            let y = with_yb(&h[1 + m..]);
            if lp.check_dual(side, &y).is_ok() {
                return Ok(y);
            }
        }
    }
    // LP over y_B: column j reads (t0 + P_j.t_P) + (B_j - d).y_B  (<= alpha_j lower, >= upper)
    let s = match side {
        Side::Lower => num::one(),
        Side::Upper => num::int(-1),
    };
    let mut rows: Vec<Vec<Q>> = Vec::new();
    for j in 0..lp.n_cols() {
        let mut base = t[0].clone();
        for &i in &lp.columns[j] {
            base += &t[1 + i as usize];
        }
        // s * (alpha_j - base - (B_j - d).y_B) >= 0
        let mut r = Vec::with_capacity(k + 1);
        r.push(&s * &(&lp.alpha[j] - &base));
        for row in &lp.rows {
            r.push(-(&s * &(&row.b[j] - &row.d)));
        }
        rows.push(r);
    }
    for (l, row) in lp.rows.iter().enumerate() {
        if row.rel == RowRel::Le {
            // lower: y_l <= 0  ->  -y_l >= 0 ; upper: y_l >= 0
            let mut r = vec![num::zero(); k + 1];
            r[l + 1] = -s.clone();
            rows.push(r);
        }
    }
    let h = co_bounds::HMatrix {
        dim: k,
        rows,
        linearity: Default::default(),
    };
    let zero = vec![num::zero(); k + 1];
    match backend
        .lp(&h, &zero, false)
        .map_err(|e| CertError::Backend(e.to_string()))?
    {
        LpOutcome::Optimal { x, .. } => {
            let y = with_yb(&x);
            lp.check_dual(side, &y)
                .map_err(|e| CertError::Backend(format!("validity LP: {e}")))?;
            Ok(y)
        }
        LpOutcome::Infeasible => Err(CertError::NotValid(
            "no dual-feasible vector has this term".into(),
        )),
        LpOutcome::Unbounded => Err(CertError::Backend(
            "a feasibility LP with a zero objective is unbounded".into(),
        )),
    }
}

/// Verify a validity certificate exactly: `y` is dual feasible for `side` and its term is `t`.
pub fn verify_validity(lp: &BoundsLp, side: Side, t: &[Q], y: &[Q]) -> Result<(), String> {
    lp.check_dual(side, y)?;
    let ty = lp.term_of(y);
    if ty != t {
        let i = (0..t.len().min(ty.len()))
            .find(|&i| ty[i] != t[i])
            .unwrap_or(0);
        let what = if i == 0 {
            "constant".to_string()
        } else {
            lp.symbols[i - 1].clone()
        };
        return Err(format!(
            "the certificate's term differs from the bound term at {what}: {} vs {}",
            ty.get(i).map_or("-".into(), num::to_string),
            t.get(i).map_or("-".into(), num::to_string)
        ));
    }
    Ok(())
}

/// The coefficients `α_j − t₀ − t_P·P_j` of the attainment equation of term `t`.
pub fn attainment_row(lp: &BoundsLp, t: &[Q]) -> Vec<Q> {
    (0..lp.n_cols())
        .map(|j| {
            let mut v = &lp.alpha[j] - &t[0];
            for &i in &lp.columns[j] {
                v -= &t[1 + i as usize];
            }
            v
        })
        .collect()
}

/// A sharpness witness for the dense term `t`: a primal `q` attaining `t` at `at`, or, without
/// `at`, at some point of the model (`p = P q`; the term is then active at `p`). Returns
/// `None` if there is none: `t` is not active at `at` (or `at` is outside the model), or,
/// without `at`, `t` is attained nowhere on the model (a dominated term, possible with
/// constraint rows). `t` must be a valid term (see [`validity_certificate`]); the witness is
/// checked before it is returned.
pub fn term_witness(
    lp: &BoundsLp,
    t: &[Q],
    at: Option<&[Q]>,
    backend: &dyn PolyBackend,
) -> Result<Option<Vec<Q>>, CertError> {
    if let Some(p) = at {
        if p.len() != lp.n_obs() {
            return Err(CertError::Input(format!(
                "p has {} entries, expected {}",
                p.len(),
                lp.n_obs()
            )));
        }
    }
    let e = attainment_row(lp, t);
    // Without constraint rows the attainment equation forces q_j = 0 wherever its coefficient
    // is nonzero (all coefficients have one sign for a valid term), so the LP is restricted to
    // the tight columns, which is much smaller (1.x's restriction). With constraint rows the
    // coefficients have no sign and the equation is kept.
    let (cols, extra): (Vec<usize>, Option<&[Q]>) = if lp.rows.is_empty() {
        ((0..lp.n_cols()).filter(|&j| e[j].is_zero()).collect(), None)
    } else {
        ((0..lp.n_cols()).collect(), Some(&e))
    };
    if cols.is_empty() {
        return Ok(None);
    }
    let h = lp.region(&cols, at, &[], extra);
    // Without `at`, the witness is the midpoint of two vertices of the face where `t` is
    // attained (a fixed generic objective, maximised and minimised), so that the point is less
    // likely to be a degenerate vertex where many terms tie. With `at`, any point will do.
    let objectives: Vec<Vec<Q>> = if at.is_some() {
        vec![vec![num::zero(); cols.len() + 1]]
    } else {
        let c: Vec<Q> = std::iter::once(num::zero())
            .chain((0..cols.len()).map(|j| num::int(((j * 7 + 3) % 11) as i64 - 5)))
            .collect();
        vec![c.clone(), c.into_iter().map(|x| -x).collect()]
    };
    let mut points: Vec<Vec<Q>> = Vec::new();
    for c in &objectives {
        match backend
            .lp(&h, c, true)
            .map_err(|e| CertError::Backend(e.to_string()))?
        {
            LpOutcome::Optimal { x, .. } => points.push(x),
            LpOutcome::Infeasible => return Ok(None),
            LpOutcome::Unbounded => {
                return Err(CertError::Backend(
                    "an LP over a subset of the simplex is unbounded".into(),
                ))
            }
        }
    }
    let k = num::int(points.len() as i64);
    let mut x = vec![num::zero(); lp.n_cols()];
    for (v, &j) in cols.iter().enumerate() {
        x[j] = points.iter().map(|pt| pt[v].clone()).sum::<Q>() / &k;
    }
    let p = match at {
        Some(p) => p.to_vec(),
        None => lp.p_of(&x),
    };
    verify_witness(lp, t, &p, &x).map_err(|e| CertError::Backend(format!("witness LP: {e}")))?;
    Ok(Some(x))
}

/// Verify a sharpness witness exactly: `q` is primal feasible at `p` and `αᵀq = t(p)`.
pub fn verify_witness(lp: &BoundsLp, t: &[Q], p: &[Q], q: &[Q]) -> Result<(), String> {
    lp.check_primal(q, p)?;
    let a = lp.objective(q);
    let v = lp.eval_term(t, p);
    if a != v {
        return Err(format!(
            "alpha'q = {} but the term is {} at p",
            num::to_string(&a),
            num::to_string(&v)
        ));
    }
    Ok(())
}
