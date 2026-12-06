//! The bounds LP as exact, self-contained data ([`BoundsLp`]), the arithmetic every check
//! needs (dual feasibility, primal feasibility, terms of dual vectors), the H-representations
//! of the primal regions handed to the backend, and [`mint_at`] (the exact primal LP at one
//! `p`, 1.x `mint_at`).
//!
//! Primal (lower bound): minimise `αᵀq` subject to `q ≥ 0`, `1ᵀq = 1`, `P q = p`,
//! `B_≤ q ≤ d_≤`, `B_= q = d_=`; the upper bound maximises. Dual vectors use the coordinates of
//! [`co_bounds::DualProblem`]: `y = [y₀, y_P (one per row of P), y_B (one per constraint
//! row)]`. A vector is **dual feasible** for the lower bound if `y₀ + P_jᵀy_P + B_jᵀy_B ≤ α_j`
//! for every column `j` and `y_l ≤ 0` for every `≤` row (`≥` and `y_l ≥ 0` for the upper bound);
//! its **term** is `y₀ + d·y_B + p·y_P`.

use co_bounds::num::{self, Q};
use co_bounds::{HMatrix, LpOutcome, PolyBackend, Side};
use co_lp::{LinearProblem, RowRel};
use num_traits::{Signed, Zero};

use crate::CertError;

/// One constraint row `b q (rel) d` with a constant right-hand side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Name of the row's dual coordinate (`constraint <i>`, `<i>` the index into the
    /// `.cobound` `constraints`).
    pub label: String,
    /// `≤` or `=` (`≥` rows are negated to `≤` by co-lp).
    pub rel: RowRel,
    /// One entry per column.
    pub b: Vec<Q>,
    /// Right-hand side.
    pub d: Q,
}

/// The bounds LP of one model: everything a certificate is checked against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundsLp {
    /// Column (response-type) names, unique.
    pub column_names: Vec<String>,
    /// Observable symbols (rows of `P`).
    pub symbols: Vec<String>,
    /// `P` by columns: `columns[j]` lists the rows holding a 1.
    pub columns: Vec<Vec<u32>>,
    /// The objective, one entry per column.
    pub alpha: Vec<Q>,
    /// Constraint rows.
    pub rows: Vec<Row>,
}

fn uniquify(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    names
        .into_iter()
        .map(|n| {
            if seen.insert(n.clone()) {
                return n;
            }
            let mut k = 2;
            loop {
                let c = format!("{n} #{k}");
                if seen.insert(c.clone()) {
                    return c;
                }
                k += 1;
            }
        })
        .collect()
}

impl BoundsLp {
    /// The LP of a co-lp problem (use `Compiled::problem()`, the problem the dual was built
    /// from). Fails without a query, or with symbolic parameters in a constraint row.
    pub fn from_problem(lp: &LinearProblem) -> Result<BoundsLp, CertError> {
        let Some(obj) = &lp.objective else {
            return Err(CertError::Unsupported(
                "the problem has no objective (the model has no query)".into(),
            ));
        };
        let mut rows = Vec::with_capacity(lp.constraint_rows.len());
        for r in &lp.constraint_rows {
            if !r.d.parameters.is_empty() {
                return Err(CertError::Unsupported(format!(
                    "constraint {} has symbolic parameters (card X2)",
                    r.constraint
                )));
            }
            rows.push(Row {
                label: format!("constraint {}", r.constraint),
                rel: r.rel,
                b: r.b.iter().map(|x| x.0.clone()).collect(),
                d: r.d.constant.0.clone(),
            });
        }
        let labels = uniquify(rows.iter().map(|r| r.label.clone()));
        for (r, l) in rows.iter_mut().zip(labels) {
            r.label = l;
        }
        Ok(BoundsLp {
            column_names: uniquify(lp.column_names.iter().cloned()),
            symbols: lp.p.rows.iter().map(|o| o.symbol.clone()).collect(),
            columns: lp.p.columns.clone(),
            alpha: obj.alpha.iter().map(|a| a.0.clone()).collect(),
            rows,
        })
    }

    /// Number of columns `n`.
    pub fn n_cols(&self) -> usize {
        self.columns.len()
    }

    /// Number of observables `m` (rows of `P`).
    pub fn n_obs(&self) -> usize {
        self.symbols.len()
    }

    /// Length of a dual vector, `1 + m + k`.
    pub fn dual_dim(&self) -> usize {
        1 + self.n_obs() + self.rows.len()
    }

    /// Names of the dual coordinates: `1`, the observable symbols, the row labels.
    pub fn dual_names(&self) -> Vec<String> {
        std::iter::once("1".to_string())
            .chain(self.symbols.iter().cloned())
            .chain(self.rows.iter().map(|r| r.label.clone()))
            .collect()
    }

    /// `y₀ + P_jᵀy_P + B_jᵀy_B`.
    pub fn row_value(&self, j: usize, y: &[Q]) -> Q {
        let m = self.n_obs();
        let mut v = y[0].clone();
        for &i in &self.columns[j] {
            v += &y[1 + i as usize];
        }
        for (l, r) in self.rows.iter().enumerate() {
            if !r.b[j].is_zero() {
                v += &r.b[j] * &y[1 + m + l];
            }
        }
        v
    }

    /// The term of a dual vector, dense `[y₀ + d·y_B, y_P…]`.
    pub fn term_of(&self, y: &[Q]) -> Vec<Q> {
        let m = self.n_obs();
        let mut c = y[0].clone();
        for (l, r) in self.rows.iter().enumerate() {
            c += &r.d * &y[1 + m + l];
        }
        std::iter::once(c).chain(y[1..=m].iter().cloned()).collect()
    }

    /// Value of a dense term `[constant, coefficient per observable]` at `p`.
    pub fn eval_term(&self, t: &[Q], p: &[Q]) -> Q {
        let mut v = t[0].clone();
        for (c, x) in t[1..].iter().zip(p) {
            if !c.is_zero() {
                v += c * x;
            }
        }
        v
    }

    /// `P q`.
    pub fn p_of(&self, q: &[Q]) -> Vec<Q> {
        let mut p = vec![num::zero(); self.n_obs()];
        for (col, x) in self.columns.iter().zip(q) {
            if x.is_zero() {
                continue;
            }
            for &i in col {
                p[i as usize] += x;
            }
        }
        p
    }

    /// `αᵀq`.
    pub fn objective(&self, q: &[Q]) -> Q {
        self.alpha
            .iter()
            .zip(q)
            .filter(|(_, x)| !x.is_zero())
            .map(|(a, x)| a * x)
            .sum()
    }

    /// Exact dual feasibility of `y` for `side`: the column inequalities and the signs of the
    /// `≤`-row multipliers. Returns the first violated condition.
    pub fn check_dual(&self, side: Side, y: &[Q]) -> Result<(), String> {
        if y.len() != self.dual_dim() {
            return Err(format!(
                "dual vector has {} entries, expected {}",
                y.len(),
                self.dual_dim()
            ));
        }
        for j in 0..self.n_cols() {
            let v = self.row_value(j, y);
            let ok = match side {
                Side::Lower => v <= self.alpha[j],
                Side::Upper => v >= self.alpha[j],
            };
            if !ok {
                return Err(format!(
                    "column {} ({}): y0 + P_j.y_P + B_j.y_B = {} {} alpha_j = {}",
                    j,
                    self.column_names[j],
                    num::to_string(&v),
                    if side == Side::Lower { ">" } else { "<" },
                    num::to_string(&self.alpha[j])
                ));
            }
        }
        let m = self.n_obs();
        for (l, r) in self.rows.iter().enumerate() {
            if r.rel != RowRel::Le {
                continue;
            }
            let yl = &y[1 + m + l];
            let bad = match side {
                Side::Lower => yl.is_positive(),
                Side::Upper => yl.is_negative(),
            };
            if bad {
                return Err(format!(
                    "{}: the multiplier of an inequality row is {} (must be {} 0)",
                    r.label,
                    num::to_string(yl),
                    if side == Side::Lower { "<=" } else { ">=" }
                ));
            }
        }
        Ok(())
    }

    /// Exact primal feasibility of `q` at `p`: `q ≥ 0`, `1ᵀq = 1`, `P q = p`, `B q (≤|=) d`.
    pub fn check_primal(&self, q: &[Q], p: &[Q]) -> Result<(), String> {
        let (n, m) = (self.n_cols(), self.n_obs());
        if q.len() != n {
            return Err(format!("primal has {} entries, expected {n}", q.len()));
        }
        if p.len() != m {
            return Err(format!("p has {} entries, expected {m}", p.len()));
        }
        if let Some(j) = q.iter().position(Signed::is_negative) {
            return Err(format!(
                "q[{}] = {} < 0",
                self.column_names[j],
                num::to_string(&q[j])
            ));
        }
        let s: Q = q.iter().sum();
        if s != num::one() {
            return Err(format!("1'q = {} != 1", num::to_string(&s)));
        }
        let pq = self.p_of(q);
        if let Some(i) = (0..m).find(|&i| pq[i] != p[i]) {
            return Err(format!(
                "(P q)[{}] = {} != p = {}",
                self.symbols[i],
                num::to_string(&pq[i]),
                num::to_string(&p[i])
            ));
        }
        for r in &self.rows {
            let v: Q = r.b.iter().zip(q).map(|(b, x)| b * x).sum();
            let ok = match r.rel {
                RowRel::Le => v <= r.d,
                RowRel::Eq => v == r.d,
            };
            if !ok {
                return Err(format!(
                    "{}: b.q = {} violates {} {}",
                    r.label,
                    num::to_string(&v),
                    if r.rel == RowRel::Le { "<=" } else { "==" },
                    num::to_string(&r.d)
                ));
            }
        }
        Ok(())
    }

    /// The region `{x ≥ 0, 1ᵀq = 1, [P q = p], B q (≤|=) d, [extra·q = 0]}` over the columns
    /// `cols` (the other columns fixed at 0), in cdd convention: every row is `[b, −A]` for
    /// `A x ≤ b` (or `= b`). Row order: one non-negativity row per variable, the normalisation,
    /// the rows of `P` (if `p` is given), the constraint rows (`force_eq[l]` turns row `l` into
    /// an equation), the extra equation. [`mint_at`] relies on this order.
    pub(crate) fn region(
        &self,
        cols: &[usize],
        p: Option<&[Q]>,
        force_eq: &[bool],
        extra: Option<&[Q]>,
    ) -> HMatrix {
        let nv = cols.len();
        let mut rows: Vec<Vec<Q>> = Vec::new();
        let mut linearity = std::collections::BTreeSet::new();
        for v in 0..nv {
            let mut r = vec![num::zero(); nv + 1];
            r[v + 1] = num::one();
            rows.push(r);
        }
        let mut r = vec![num::int(-1); nv + 1];
        r[0] = num::one();
        linearity.insert(rows.len());
        rows.push(r);
        if let Some(p) = p {
            let mut prow: Vec<Vec<Q>> = p
                .iter()
                .map(|pi| {
                    let mut r = vec![num::zero(); nv + 1];
                    r[0] = pi.clone();
                    r
                })
                .collect();
            for (v, &j) in cols.iter().enumerate() {
                for &i in &self.columns[j] {
                    prow[i as usize][v + 1] = num::int(-1);
                }
            }
            for r in prow {
                linearity.insert(rows.len());
                rows.push(r);
            }
        }
        for (l, row) in self.rows.iter().enumerate() {
            let mut r = Vec::with_capacity(nv + 1);
            r.push(row.d.clone());
            r.extend(cols.iter().map(|&j| -row.b[j].clone()));
            if row.rel == RowRel::Eq || force_eq.get(l).copied().unwrap_or(false) {
                linearity.insert(rows.len());
            }
            rows.push(r);
        }
        if let Some(e) = extra {
            let mut r = Vec::with_capacity(nv + 1);
            r.push(num::zero());
            r.extend(cols.iter().map(|&j| -e[j].clone()));
            linearity.insert(rows.len());
            rows.push(r);
        }
        HMatrix {
            dim: nv,
            rows,
            linearity,
        }
    }

    /// A dense term from its sparse form (unknown symbols are an error).
    pub fn dense_term(&self, t: &co_bounds::Term) -> Result<Vec<Q>, String> {
        if !t.parameter_coefficients.is_empty() {
            return Err("certificates do not support parameterized terms".into());
        }
        let mut v = vec![num::zero(); self.n_obs() + 1];
        v[0] = t.constant.0.clone();
        for (s, c) in &t.coefficients {
            let i =
                self.symbols.iter().position(|x| x == s).ok_or_else(|| {
                    format!("term uses {s}, which is not an observable of the LP")
                })?;
            v[i + 1] += &c.0;
        }
        Ok(v)
    }

    /// A dense vector over the observables from `(symbol, value)` pairs (missing symbols are
    /// 0; unknown symbols are an error).
    pub fn dense_p<'a>(
        &self,
        entries: impl IntoIterator<Item = (&'a str, Q)>,
    ) -> Result<Vec<Q>, String> {
        let mut p = vec![num::zero(); self.n_obs()];
        for (s, x) in entries {
            let i = self
                .symbols
                .iter()
                .position(|y| y == s)
                .ok_or_else(|| format!("{s} is not an observable of the LP"))?;
            p[i] = x;
        }
        Ok(p)
    }
}

/// The exact primal optimum at one `p` (1.x `mint_at`), with the LP's own certificates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mint {
    /// Which bound.
    pub side: Side,
    /// The optimal value `αᵀq*`.
    pub value: Q,
    /// An optimal response-type distribution.
    pub q: Vec<Q>,
    /// An optimal dual vector `y` (dual feasible, so its term is valid for every `p`; its
    /// value at this `p` equals `value`).
    pub y: Vec<Q>,
}

/// Solve the primal LP of `side` exactly at the observable distribution `p` (in
/// [`BoundsLp::symbols`] order): 1.x `mint_at`, a cross-check that does not use the symbolic
/// bound. Fails with [`CertError::Infeasible`] when no response-type distribution is
/// compatible with `p` (1.x: `stopifnot(sol$solution.type == "Optimal")`).
///
/// The result is checked before it is returned: `q` is primal feasible at `p`, `y` is dual
/// feasible, and `αᵀq = value = term(y)(p)` (strong duality, exactly).
pub fn mint_at(
    lp: &BoundsLp,
    side: Side,
    p: &[Q],
    backend: &dyn PolyBackend,
) -> Result<Mint, CertError> {
    if p.len() != lp.n_obs() {
        return Err(CertError::Input(format!(
            "p has {} entries, expected {}",
            p.len(),
            lp.n_obs()
        )));
    }
    let n = lp.n_cols();
    let cols: Vec<usize> = (0..n).collect();
    let h = lp.region(&cols, Some(p), &[], None);
    let objective: Vec<Q> = std::iter::once(num::zero())
        .chain(lp.alpha.iter().cloned())
        .collect();
    match backend
        .lp(&h, &objective, side == Side::Upper)
        .map_err(|e| CertError::Backend(e.to_string()))?
    {
        LpOutcome::Optimal { value, x, dual } => {
            // rows: n non-negativity, normalisation (index n), P (n+1 ..), B (n+1+m ..)
            let y: Vec<Q> = dual[n..].to_vec();
            debug_assert_eq!(y.len(), lp.dual_dim());
            lp.check_primal(&x, p)
                .map_err(|e| CertError::Backend(format!("mint_at primal: {e}")))?;
            lp.check_dual(side, &y)
                .map_err(|e| CertError::Backend(format!("mint_at dual: {e}")))?;
            if lp.objective(&x) != value || lp.eval_term(&lp.term_of(&y), p) != value {
                return Err(CertError::Backend(
                    "mint_at: primal and dual values differ".into(),
                ));
            }
            Ok(Mint {
                side,
                value,
                q: x,
                y,
            })
        }
        LpOutcome::Infeasible => Err(CertError::Infeasible(
            "the primal LP is infeasible at this p (not Optimal): no response-type distribution is compatible with it".into(),
        )),
        LpOutcome::Unbounded => Err(CertError::Backend(
            "the primal LP is unbounded, which cannot happen on a simplex".into(),
        )),
    }
}
