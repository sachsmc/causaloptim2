//! Port of 1.x `prepare_certificates`, `cell_certificate`, `cell_certificate_at_p` and
//! `verify` (`R/certification.R`): certificates attached to the **vertices** of the dual
//! polyhedron of one side, generalised to constraint rows `B q (≤|=) d`.
//!
//! For a dual vertex `y`, the *tight columns* `T` are those with `y₀ + P_jᵀy_P + B_jᵀy_B = α_j`
//! and the *active rows* are the equality rows and the `≤` rows with `y_l ≠ 0`. By
//! complementary slackness every `q ≥ 0` supported on `T` with `1ᵀq = 1`, `P q = p`, the active
//! rows at equality and the other `≤` rows satisfied attains `αᵀq = term(y)(p)`:
//!
//! * **tight-basis witnesses** ([`cell_certificate`]): with `E` the equality system (the
//!   normalisation, the rows of `P`, the active constraint rows) reduced to independent rows
//!   (rank `r`), every `B ⊆ T` with `|B| = r` and `E_B` invertible gives the affine map
//!   `q_B(p) = E_B⁻¹ rhs(p)`, `q = 0` off `B`. It is a witness wherever `q_B(p) ≥ 0` (and the
//!   inactive `≤` rows hold). The bases are enumerated if there are at most
//!   [`MAX_COMBINATIONS`]; otherwise one canonical basis is returned and the certificate is
//!   marked incomplete (as in 1.x);
//! * **point witnesses** ([`cell_certificate_at_p`]): the restricted LP over `T` at one `p`
//!   (1.x `method = "restricted_tight_lp"`).
//!
//! [`verify`] re-checks a certificate at `p` with exact matrix–vector products and sign
//! checks only (no LP), returning 1.x's four checks.

use co_bounds::num::{self, Q};
use co_bounds::{LpOutcome, PolyBackend, Side, Solved};
use co_lp::RowRel;
use num_traits::Zero;

use crate::linalg;
use crate::lp::BoundsLp;
use crate::CertError;

/// Maximum number of candidate bases enumerated by [`cell_certificate`] (1.x
/// `max_combinations`).
pub const MAX_COMBINATIONS: u128 = 5000;

/// The certificate context of one side (1.x `cert_ctx`): the LP and the dual vertices.
#[derive(Clone, Debug)]
pub struct CertContext {
    /// The LP.
    pub lp: BoundsLp,
    /// Which bound.
    pub side: Side,
    /// The dual vertices (backend order), `[y₀, y_P, y_B]` each.
    pub vertices: Vec<Vec<Q>>,
    /// For each vertex, its result-bound term index, or None if pruned.
    pub term_of_vertex: Vec<Option<usize>>,
}

/// Build the certificate context of one side of a solved model (1.x
/// `prepare_certificates`). The vertices are those enumerated by the solve; no further
/// enumeration is done. Unlike 1.x, constraint rows (inequalities included) are supported.
pub fn prepare_certificates(solved: &Solved, side: Side) -> Result<CertContext, CertError> {
    let problem = match (&solved.hyperarc, side) {
        (Some(h), Side::Lower) => &h.lower,
        (Some(h), Side::Upper) => &h.upper,
        (None, _) => solved.compiled.problem(),
    };
    let lp = BoundsLp::from_problem(problem)?;
    let ds = match side {
        Side::Lower => &solved.lower,
        Side::Upper => &solved.upper,
    };
    if ds.problem.h.dim != lp.dual_dim() {
        return Err(CertError::Input(
            "the dual polyhedron does not match the LP".into(),
        ));
    }
    Ok(CertContext {
        lp,
        side,
        vertices: ds.generators.points.clone(),
        term_of_vertex: (0..ds.generators.points.len())
            .map(|i| ds.result_term_of_vertex(i))
            .collect(),
    })
}

/// A row of the equality system of a vertex.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EqRow {
    /// `1ᵀq = 1`.
    Normalization,
    /// `P_i q = p_i`.
    Observable(usize),
    /// `B_l q = d_l` (an equality row, or a `≤` row active at the vertex).
    Constraint(usize),
}

/// A sharpness witness of a vertex certificate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Witness {
    /// The affine map `q_B(p) = inverse · rhs(p)` on the basis `basis` (1.x `qstar_map`).
    TightBasis {
        /// The basis columns.
        basis: Vec<usize>,
        /// The (independent) rows of the equality system, in the order of `inverse`'s columns.
        rows: Vec<EqRow>,
        /// `E_B⁻¹`, `|basis| × |rows|`.
        inverse: Vec<Vec<Q>>,
    },
    /// A concrete `q` (all columns) from the restricted LP at one `p` (1.x
    /// `restricted_tight_lp`).
    Point {
        /// The response-type distribution.
        q: Vec<Q>,
    },
}

impl Witness {
    /// The primal point of the witness at `p` (all columns).
    pub fn q_at(&self, lp: &BoundsLp, p: &[Q]) -> Vec<Q> {
        match self {
            Witness::Point { q } => q.clone(),
            Witness::TightBasis {
                basis,
                rows,
                inverse,
            } => {
                let rhs: Vec<Q> = rows
                    .iter()
                    .map(|r| match r {
                        EqRow::Normalization => num::one(),
                        EqRow::Observable(i) => p[*i].clone(),
                        EqRow::Constraint(l) => lp.rows[*l].d.clone(),
                    })
                    .collect();
                let qb = linalg::mat_vec(inverse, &rhs);
                let mut q = vec![num::zero(); lp.n_cols()];
                for (&j, x) in basis.iter().zip(qb) {
                    q[j] = x;
                }
                q
            }
        }
    }

    /// `"tight_basis"` or `"restricted_lp"`.
    pub fn method(&self) -> &'static str {
        match self {
            Witness::TightBasis { .. } => "tight_basis",
            Witness::Point { .. } => "restricted_lp",
        }
    }
}

/// The certificate of one dual vertex (1.x `cell_certificate` / `cell_certificate_at_p`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellCertificate {
    /// Which bound.
    pub side: Side,
    /// Index of the vertex in [`CertContext::vertices`].
    pub vertex: usize,
    /// Index of the vertex's term in the bound result, or None if pruned.
    pub term: Option<usize>,
    /// The validity witness (the dual vertex).
    pub y: Vec<Q>,
    /// Columns tight at `y` (1.x `tight_basis_candidates`).
    pub tight_columns: Vec<usize>,
    /// `≤` rows active at `y` (`y_l ≠ 0`).
    pub active_rows: Vec<usize>,
    /// Sharpness witnesses.
    pub witnesses: Vec<Witness>,
    /// Whether every candidate basis was enumerated.
    pub witnesses_complete: bool,
    /// Number of candidate bases (`C(|T|, r)`, saturating) or, for a point certificate, `|T|`.
    pub witness_candidate_count: u128,
}

fn tight_and_active(ctx: &CertContext, y: &[Q]) -> (Vec<usize>, Vec<usize>) {
    let lp = &ctx.lp;
    let tight = (0..lp.n_cols())
        .filter(|&j| lp.row_value(j, y) == lp.alpha[j])
        .collect();
    let m = lp.n_obs();
    let active = lp
        .rows
        .iter()
        .enumerate()
        .filter(|(l, r)| r.rel == RowRel::Le && !y[1 + m + l].is_zero())
        .map(|(l, _)| l)
        .collect();
    (tight, active)
}

fn vertex(ctx: &CertContext, i: usize) -> Result<&Vec<Q>, CertError> {
    ctx.vertices.get(i).ok_or_else(|| {
        CertError::Input(format!(
            "vertex {i} does not exist ({} vertices)",
            ctx.vertices.len()
        ))
    })
}

/// The equality system of a vertex: its rows over all columns and their meaning.
fn equality_system(lp: &BoundsLp, active: &[usize]) -> (Vec<Vec<Q>>, Vec<EqRow>) {
    let n = lp.n_cols();
    let mut mat = vec![vec![num::one(); n]];
    let mut kind = vec![EqRow::Normalization];
    let mut prow = vec![vec![num::zero(); n]; lp.n_obs()];
    for (j, col) in lp.columns.iter().enumerate() {
        for &i in col {
            prow[i as usize][j] = num::one();
        }
    }
    for (i, r) in prow.into_iter().enumerate() {
        mat.push(r);
        kind.push(EqRow::Observable(i));
    }
    for (l, r) in lp.rows.iter().enumerate() {
        if r.rel == RowRel::Eq || active.contains(&l) {
            mat.push(r.b.clone());
            kind.push(EqRow::Constraint(l));
        }
    }
    (mat, kind)
}

/// The symbolic certificate of vertex `i` (1.x `cell_certificate`): the dual vertex and its
/// tight-basis witnesses. Fails if the tight columns do not span the equality system (no
/// tight basis exists; possible with constraint rows), in which case
/// [`cell_certificate_at_p`] still applies.
pub fn cell_certificate(ctx: &CertContext, i: usize) -> Result<CellCertificate, CertError> {
    let y = vertex(ctx, i)?.clone();
    let lp = &ctx.lp;
    let (tight, active) = tight_and_active(ctx, &y);
    let (mat, kind) = equality_system(lp, &active);
    let keep = linalg::independent_rows(&mat);
    let ered: Vec<Vec<Q>> = keep.iter().map(|&k| mat[k].clone()).collect();
    let rows: Vec<EqRow> = keep.iter().map(|&k| kind[k]).collect();
    let r = ered.len();
    if tight.len() < r {
        return Err(CertError::NoTightBasis(format!(
            "the dual vertex has {} tight response types, fewer than the rank {r} of the equality system",
            tight.len()
        )));
    }
    let first = linalg::independent_columns(&ered, &tight);
    if first.len() < r {
        return Err(CertError::NoTightBasis(
            "the tight response types of the dual vertex do not span the equality system".into(),
        ));
    }
    let count = linalg::binomial(tight.len(), r);
    let complete = count <= MAX_COMBINATIONS;
    let make = |basis: &[usize]| -> Option<Witness> {
        let eb: Vec<Vec<Q>> = ered
            .iter()
            .map(|row| basis.iter().map(|&j| row[j].clone()).collect())
            .collect();
        linalg::inverse(&eb).map(|inverse| Witness::TightBasis {
            basis: basis.to_vec(),
            rows: rows.clone(),
            inverse,
        })
    };
    let mut witnesses = Vec::new();
    if complete {
        linalg::for_each_combination(tight.len(), r, |c| {
            let b: Vec<usize> = c.iter().map(|&k| tight[k]).collect();
            if let Some(w) = make(&b) {
                witnesses.push(w);
            }
            true
        });
    } else {
        let mut b = first.clone();
        b.sort_unstable();
        witnesses.extend(make(&b));
    }
    if witnesses.is_empty() {
        return Err(CertError::NoTightBasis(
            "the dual vertex has no invertible tight basis".into(),
        ));
    }
    Ok(CellCertificate {
        side: ctx.side,
        vertex: i,
        term: ctx.term_of_vertex[i],
        y,
        tight_columns: tight,
        active_rows: active,
        witnesses,
        witnesses_complete: complete,
        witness_candidate_count: count,
    })
}

/// The point certificate of vertex `i` at `p` (1.x `cell_certificate_at_p`): the restricted LP
/// `q ≥ 0` on the tight columns, `1ᵀq = 1`, `P q = p`, active rows at equality, other rows
/// satisfied. Fails with [`CertError::NoWitness`] if it is infeasible: the vertex is not an
/// optimal certificate at `p`, or `p` is outside the model (1.x: "no nonnegative tight-column
/// witness exists at this p").
pub fn cell_certificate_at_p(
    ctx: &CertContext,
    i: usize,
    p: &[Q],
    backend: &dyn PolyBackend,
) -> Result<CellCertificate, CertError> {
    let y = vertex(ctx, i)?.clone();
    let lp = &ctx.lp;
    if p.len() != lp.n_obs() {
        return Err(CertError::Input(format!(
            "p has {} entries, expected {}",
            p.len(),
            lp.n_obs()
        )));
    }
    let (tight, active) = tight_and_active(ctx, &y);
    if tight.is_empty() {
        return Err(CertError::NoWitness(
            "the dual vertex has no tight response types for a point witness".into(),
        ));
    }
    let force: Vec<bool> = (0..lp.rows.len()).map(|l| active.contains(&l)).collect();
    let h = lp.region(&tight, Some(p), &force, None);
    let zero = vec![num::zero(); tight.len() + 1];
    match backend
        .lp(&h, &zero, false)
        .map_err(|e| CertError::Backend(e.to_string()))?
    {
        LpOutcome::Optimal { x, .. } => {
            let mut q = vec![num::zero(); lp.n_cols()];
            for (&j, v) in tight.iter().zip(x) {
                q[j] = v;
            }
            let n_t = tight.len() as u128;
            let cert = CellCertificate {
                side: ctx.side,
                vertex: i,
                term: ctx.term_of_vertex[i],
                y,
                tight_columns: tight,
                active_rows: active,
                witnesses: vec![Witness::Point { q }],
                witnesses_complete: true,
                witness_candidate_count: n_t,
            };
            if !verify(lp, &cert, p).all() {
                return Err(CertError::Backend(
                    "point witness failed exact verification".into(),
                ));
            }
            Ok(cert)
        }
        LpOutcome::Infeasible => Err(CertError::NoWitness(
            "no nonnegative tight-column witness exists at this p".into(),
        )),
        LpOutcome::Unbounded => Err(CertError::Backend(
            "a feasibility LP with a zero objective is unbounded".into(),
        )),
    }
}

/// The result of [`verify`] (1.x: the named logical vector `nonneg`, `feasible`, `dual`,
/// `match` with attribute `witness`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checks {
    /// The chosen witness has `q ≥ 0`.
    pub nonneg: bool,
    /// The chosen witness has `1ᵀq = 1`, `P q = p` and satisfies the constraint rows.
    pub feasible: bool,
    /// `y` is dual feasible (independent of `p`).
    pub dual: bool,
    /// `αᵀq = term(y)(p)`.
    pub matches: bool,
    /// Index of the first witness passing all primal checks, if any.
    pub witness: Option<usize>,
}

impl Checks {
    /// All four checks pass.
    pub fn all(&self) -> bool {
        self.nonneg && self.feasible && self.dual && self.matches
    }
}

/// Verify a vertex certificate at `p` (1.x `verify`): dual feasibility of `y`, and for the
/// first witness that passes all primal checks (or else the one passing most), `q ≥ 0`,
/// primal feasibility and `αᵀq = term(y)(p)`. Exact products and comparisons only.
pub fn verify(lp: &BoundsLp, cert: &CellCertificate, p: &[Q]) -> Checks {
    let dual = lp.check_dual(cert.side, &cert.y).is_ok();
    if p.len() != lp.n_obs() {
        return Checks {
            nonneg: false,
            feasible: false,
            dual,
            matches: false,
            witness: None,
        };
    }
    let value = lp.eval_term(&lp.term_of(&cert.y), p);
    let checks: Vec<[bool; 3]> = cert
        .witnesses
        .iter()
        .map(|w| {
            let q = w.q_at(lp, p);
            let nonneg = q.iter().all(|x| !num_traits::Signed::is_negative(x));
            let feasible = feasible_ignoring_sign(lp, &q, p);
            let matches = lp.objective(&q) == value;
            [nonneg, feasible, matches]
        })
        .collect();
    let pass = checks.iter().position(|c| c.iter().all(|&b| b));
    let chosen = match pass {
        Some(k) => checks[k],
        None => checks
            .iter()
            .copied()
            .max_by_key(|c| c.iter().filter(|&&b| b).count())
            .unwrap_or([false; 3]),
    };
    Checks {
        nonneg: chosen[0],
        feasible: chosen[1],
        dual,
        matches: chosen[2],
        witness: pass,
    }
}

/// `1ᵀq = 1`, `P q = p`, `B q (≤|=) d` (signs of `q` not checked).
fn feasible_ignoring_sign(lp: &BoundsLp, q: &[Q], p: &[Q]) -> bool {
    if q.iter().sum::<Q>() != num::one() || lp.p_of(q) != p {
        return false;
    }
    lp.rows.iter().all(|r| {
        let v: Q = r.b.iter().zip(q).map(|(b, x)| b * x).sum();
        match r.rel {
            RowRel::Le => v <= r.d,
            RowRel::Eq => v == r.d,
        }
    })
}

/// The certified bound at `p` from vertex certificates (the max of `term(y)(p)` over the
/// lower-bound vertices, the min over the upper-bound ones), with the index of the first
/// certificate attaining it (1.x test helpers `certified_bound`, `active_cert_index`).
pub fn certified_bound(lp: &BoundsLp, certs: &[CellCertificate], p: &[Q]) -> Option<(Q, usize)> {
    best_of(certs.iter().map(|c| (c.side, &c.y)), lp, p)
}

/// [`certified_bound`] over all vertices of a context: the bound value at `p` and the first
/// vertex attaining it.
pub fn active_vertex(ctx: &CertContext, p: &[Q]) -> Option<(Q, usize)> {
    best_of(ctx.vertices.iter().map(|y| (ctx.side, y)), &ctx.lp, p)
}

fn best_of<'a>(
    ys: impl Iterator<Item = (Side, &'a Vec<Q>)>,
    lp: &BoundsLp,
    p: &[Q],
) -> Option<(Q, usize)> {
    let mut best: Option<(Q, usize)> = None;
    for (k, (side, y)) in ys.enumerate() {
        let v = lp.eval_term(&lp.term_of(y), p);
        let better = match &best {
            None => true,
            Some((b, _)) => match side {
                Side::Lower => v > *b,
                Side::Upper => v < *b,
            },
        };
        if better {
            best = Some((v, k));
        }
    }
    best
}
