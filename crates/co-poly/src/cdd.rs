//! The cddlib backend: safe wrappers over the vendored cddlib (exact `GMPRATIONAL` build).
//!
//! # Global state and thread safety
//!
//! cddlib is not thread-safe. It keeps process-wide state:
//!
//! * the arithmetic constants `dd_zero`, `dd_one`, `dd_minusone`, `dd_purezero`, `dd_minuszero`
//!   (and their floating-point twins `ddf_*`), which must be initialised by
//!   `dd_set_global_constants()` before any other call, and which rcdd frees again after every
//!   call;
//! * statistics counters (`dd_statBApivots`, `dd_statDS1pivots`, …) and solver choices
//!   (`dd_choiceLPSolverDefault`, …) that are written during computations.
//!
//! This module therefore:
//!
//! 1. initialises the constants exactly once per process (`std::sync::Once`) and never frees
//!    them (unlike rcdd, which re-initialises around each call; the values are immutable after
//!    initialisation, so once is enough);
//! 2. serialises **every** cddlib call — including matrix construction, reading and freeing —
//!    behind one global [`Mutex`]. Concurrent callers (e.g. Tauri's multithreaded engine) simply
//!    queue; parallelism across polyhedra is not available with this backend.
//!
//! A panic while the lock is held (only possible from this crate's own bugs, not from cddlib)
//! poisons the mutex; the lock is recovered rather than propagated, because the guarded state is
//! cddlib's, which a Rust panic cannot leave half-updated.
//!
//! cddlib aborts the process on allocation failure, and GMP does on overflow of its own size
//! limits; neither is recoverable from Rust.

use std::collections::BTreeSet;
use std::ffi::{c_char, c_int, c_long, c_void, CStr, CString};
use std::sync::{Mutex, MutexGuard, Once};

use crate::backend::{Canonical, PolyBackend, RowFate};
use crate::error::{CddError, PolyError};
use crate::lp::{Lp, LpSolution, LpSolver, LpStatus, Sense};
use crate::rational::Rational;
use crate::rep::{HRep, VRep};

#[allow(dead_code)]
mod ffi {
    use super::*;
    extern "C" {
        pub fn cop_init() -> c_int;
        pub fn cop_arith() -> *const c_char;
        pub fn cop_mat_new(m: c_long, d: c_long, rep: c_int) -> *mut c_void;
        pub fn cop_mat_free(m: *mut c_void);
        pub fn cop_mat_set(m: *mut c_void, i: c_long, j: c_long, q: *const c_char) -> c_int;
        pub fn cop_mat_set_lin(m: *mut c_void, i: c_long);
        pub fn cop_mat_set_obj(m: *mut c_void, j: c_long, q: *const c_char) -> c_int;
        pub fn cop_mat_set_sense(m: *mut c_void, sense: c_int);
        pub fn cop_mat_rows(m: *mut c_void) -> c_long;
        pub fn cop_mat_cols(m: *mut c_void) -> c_long;
        pub fn cop_mat_rep(m: *mut c_void) -> c_int;
        pub fn cop_mat_is_lin(m: *mut c_void, i: c_long) -> c_int;
        pub fn cop_mat_get(m: *mut c_void, i: c_long, j: c_long) -> *mut c_char;
        pub fn cop_free_str(s: *mut c_char);
        pub fn cop_dd(m: *mut c_void, err: *mut c_int, empty: *mut c_int) -> *mut c_void;
        pub fn cop_canonicalize(
            m: *mut c_void,
            err: *mut c_int,
            implied: *mut c_int,
            redundant: *mut c_int,
            newpos: *mut c_long,
        ) -> *mut c_void;
        pub fn cop_lp_solve(m: *mut c_void, solver: c_int, err: *mut c_int) -> *mut c_void;
        pub fn cop_lp_free(lp: *mut c_void);
        pub fn cop_lp_status(lp: *mut c_void) -> c_int;
        pub fn cop_lp_d(lp: *mut c_void) -> c_long;
        pub fn cop_lp_m(lp: *mut c_void) -> c_long;
        pub fn cop_lp_re(lp: *mut c_void) -> c_long;
        pub fn cop_lp_nbindex(lp: *mut c_void, j: c_long) -> c_long;
        pub fn cop_lp_sol(lp: *mut c_void, j: c_long) -> *mut c_char;
        pub fn cop_lp_dsol(lp: *mut c_void, j: c_long) -> *mut c_char;
        pub fn cop_lp_optvalue(lp: *mut c_void) -> *mut c_char;
    }
}

static CDD_LOCK: Mutex<()> = Mutex::new(());
static CDD_INIT: Once = Once::new();

/// Proof that the caller holds the global cddlib lock (and that cddlib is initialised).
struct CddGuard {
    _g: MutexGuard<'static, ()>,
}

fn lock() -> CddGuard {
    let g = CDD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    CDD_INIT.call_once(|| {
        // SAFETY: first cddlib call of the process, made under the global lock.
        unsafe {
            ffi::cop_init();
        }
    });
    CddGuard { _g: g }
}

/// The arithmetic cddlib was compiled with (`"GMP rational"` for both the `gmp` and the
/// `mini-gmp` feature).
pub fn cdd_arithmetic() -> String {
    let _g = lock();
    // SAFETY: returns a pointer to a static string literal.
    unsafe { CStr::from_ptr(ffi::cop_arith()) }
        .to_string_lossy()
        .into_owned()
}

/// Read and free a string returned by the shim.
///
/// # Safety
/// `p` must be a malloc'd NUL-terminated string from `mpq_get_str`, not used afterwards.
unsafe fn take_rational(p: *mut c_char) -> Result<Rational, PolyError> {
    if p.is_null() {
        return Err(PolyError::Backend("cddlib returned a null string".into()));
    }
    let r = CStr::from_ptr(p)
        .to_str()
        .map_err(|e| PolyError::Backend(e.to_string()))
        .and_then(|s| s.parse::<Rational>().map_err(PolyError::from));
    ffi::cop_free_str(p);
    r
}

fn cstring(q: &Rational) -> CString {
    // A Rational's Display form never contains NUL.
    CString::new(q.to_string()).expect("rational string contains NUL")
}

/// Owned `dd_MatrixPtr`. Only created and dropped while the lock is held.
struct Mat<'g> {
    ptr: *mut c_void,
    _guard: &'g CddGuard,
}

#[derive(Clone, Copy)]
enum RepKind {
    H = 1,
    V = 2,
}

/// A matrix read back from cddlib: rows, linearity set, number of columns.
type RawMatrix = (Vec<Vec<Rational>>, BTreeSet<usize>, usize);

impl<'g> Mat<'g> {
    fn new(
        g: &'g CddGuard,
        kind: RepKind,
        rows: &[Vec<Rational>],
        lin: &BTreeSet<usize>,
        ncol: usize,
    ) -> Result<Self, PolyError> {
        // SAFETY: lock held; the shim allocates an m x d matrix.
        let ptr = unsafe { ffi::cop_mat_new(rows.len() as c_long, ncol as c_long, kind as c_int) };
        if ptr.is_null() {
            return Err(PolyError::Backend("dd_CreateMatrix failed".into()));
        }
        let m = Mat { ptr, _guard: g };
        for (i, r) in rows.iter().enumerate() {
            debug_assert_eq!(r.len(), ncol);
            for (j, x) in r.iter().enumerate() {
                let s = cstring(x);
                // SAFETY: indices are within the m x d matrix; s outlives the call.
                let rc = unsafe { ffi::cop_mat_set(m.ptr, i as c_long, j as c_long, s.as_ptr()) };
                if rc != 0 {
                    return Err(PolyError::Backend(format!(
                        "cddlib rejected the rational {x}"
                    )));
                }
            }
        }
        for &i in lin {
            // SAFETY: i < m (checked by HRep/VRep construction).
            unsafe { ffi::cop_mat_set_lin(m.ptr, i as c_long) };
        }
        Ok(m)
    }

    /// Wrap a matrix returned by cddlib (or fail with `op`'s error code).
    fn from_raw(
        g: &'g CddGuard,
        ptr: *mut c_void,
        err: c_int,
        op: &'static str,
    ) -> Result<Self, PolyError> {
        if let Some(error) = CddError::from_code(err) {
            if !ptr.is_null() {
                // SAFETY: lock held; ptr is a matrix we own.
                unsafe { ffi::cop_mat_free(ptr) };
            }
            return Err(PolyError::Cdd { op, error });
        }
        if ptr.is_null() {
            return Err(PolyError::Backend(format!("{op} returned no matrix")));
        }
        Ok(Mat { ptr, _guard: g })
    }

    /// (rows, linearity, number of columns).
    fn read(&self) -> Result<RawMatrix, PolyError> {
        // SAFETY: lock held; ptr is a valid matrix; indices within bounds.
        unsafe {
            let m = ffi::cop_mat_rows(self.ptr).max(0) as usize;
            let d = ffi::cop_mat_cols(self.ptr).max(0) as usize;
            let mut rows = Vec::with_capacity(m);
            let mut lin = BTreeSet::new();
            for i in 0..m {
                let mut r = Vec::with_capacity(d);
                for j in 0..d {
                    r.push(take_rational(ffi::cop_mat_get(
                        self.ptr,
                        i as c_long,
                        j as c_long,
                    ))?);
                }
                rows.push(r);
                if ffi::cop_mat_is_lin(self.ptr, i as c_long) != 0 {
                    lin.insert(i);
                }
            }
            Ok((rows, lin, d))
        }
    }

    fn is_generator(&self) -> bool {
        // SAFETY: lock held; valid matrix.
        unsafe { ffi::cop_mat_rep(self.ptr) == RepKind::V as c_int }
    }
}

impl Drop for Mat<'_> {
    fn drop(&mut self) {
        // SAFETY: the guard borrowed by `self` proves the lock is held; we own ptr.
        unsafe { ffi::cop_mat_free(self.ptr) };
    }
}

fn h_mat<'g>(g: &'g CddGuard, h: &HRep) -> Result<Mat<'g>, PolyError> {
    Mat::new(g, RepKind::H, h.rows(), h.linearity(), h.dim() + 1)
}

fn v_mat<'g>(g: &'g CddGuard, v: &VRep) -> Result<Mat<'g>, PolyError> {
    let (rows, lin) = v.to_cdd_rows();
    Mat::new(g, RepKind::V, &rows, &lin, v.dim() + 1)
}

fn hrep_from(mat: &Mat<'_>, dim: usize) -> Result<HRep, PolyError> {
    let (rows, lin, d) = mat.read()?;
    if rows.is_empty() {
        // cddlib may report 0 columns for an empty matrix
        return HRep::new(dim, rows, lin);
    }
    HRep::new(d - 1, rows, lin)
}

fn vrep_from(mat: &Mat<'_>, dim: usize) -> Result<VRep, PolyError> {
    let (rows, lin, d) = mat.read()?;
    if rows.is_empty() {
        return VRep::new(dim, Vec::new());
    }
    VRep::from_cdd_rows(d - 1, rows, &lin)
}

/// Run the double description method (lexmin order) on a matrix; returns the output matrix
/// and whether cddlib found the region empty.
fn dd<'g>(
    g: &'g CddGuard,
    input: &Mat<'g>,
    op: &'static str,
) -> Result<(Mat<'g>, bool), PolyError> {
    let mut err: c_int = 0;
    let mut empty: c_int = 0;
    // SAFETY: lock held; valid input matrix; out-params are valid pointers.
    let out = unsafe { ffi::cop_dd(input.ptr, &mut err, &mut empty) };
    Ok((Mat::from_raw(g, out, err, op)?, empty != 0))
}

type CanonParts<'g> = (Mat<'g>, BTreeSet<usize>, BTreeSet<usize>, Vec<RowFate>);

fn canonicalize<'g>(
    g: &'g CddGuard,
    input: &Mat<'g>,
    m: usize,
) -> Result<CanonParts<'g>, PolyError> {
    let mut err: c_int = 0;
    let mut implied = vec![0 as c_int; m.max(1)];
    let mut redundant = vec![0 as c_int; m.max(1)];
    let mut newpos = vec![0 as c_long; m.max(1)];
    // SAFETY: lock held; arrays have at least m entries.
    let out = unsafe {
        ffi::cop_canonicalize(
            input.ptr,
            &mut err,
            implied.as_mut_ptr(),
            redundant.as_mut_ptr(),
            newpos.as_mut_ptr(),
        )
    };
    let mat = Mat::from_raw(g, out, err, "dd_MatrixCanonicalize")?;
    let pick = |v: &[c_int]| -> BTreeSet<usize> {
        v.iter()
            .take(m)
            .enumerate()
            .filter(|(_, &x)| x != 0)
            .map(|(i, _)| i)
            .collect()
    };
    let fates = newpos
        .iter()
        .take(m)
        .map(|&k| match k {
            k if k > 0 => RowFate::Kept(k as usize - 1),
            0 => RowFate::Removed,
            k => RowFate::DuplicateOf((-k) as usize - 1),
        })
        .collect();
    Ok((mat, pick(&implied), pick(&redundant), fates))
}

/// The cddlib backend (exact rationals, lexicographic-minimum row order).
///
/// Output order is cddlib's, which is also rcdd's: the same input gives row-for-row the same
/// output as `rcdd::scdd`, `rcdd::redundant` and `rcdd::lpcdd`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cdd;

impl PolyBackend for Cdd {
    fn name(&self) -> &'static str {
        "cddlib"
    }

    /// H→V. The output is cddlib's (= rcdd's) generator matrix in its order, with one
    /// deliberate difference: for a non-empty *cone* (every `b_i = 0`) cddlib lists only rays
    /// and lines and leaves the apex implicit; this method then appends the origin as a
    /// [`Generator::Point`](crate::Generator::Point), so the result always means
    /// `conv(points) + cone(rays) + span(lines)`. (The causaloptim dual H-representations are
    /// never cones, so corpus outputs are row-for-row rcdd's.) An empty polyhedron gives an
    /// empty [`VRep`].
    fn h_to_v(&self, h: &HRep) -> Result<VRep, PolyError> {
        if h.dim() == 0 {
            // R^0 = {()}: a single point if every row 0 <= b (or 0 = b) holds, else empty.
            let ok = h.rows().iter().enumerate().all(|(i, r)| {
                if h.is_linearity(i) {
                    r[0].is_zero()
                } else {
                    !r[0].is_negative()
                }
            });
            let gens = if ok {
                vec![crate::Generator::Point(Vec::new())]
            } else {
                Vec::new()
            };
            return VRep::new(0, gens);
        }
        let g = lock();
        let m = h_mat(&g, h)?;
        let (out, empty) = dd(&g, &m, "dd_DDMatrix2Poly2 (H to V)")?;
        if !out.is_generator() {
            return Err(PolyError::Backend("H to V returned an H-matrix".into()));
        }
        let v = vrep_from(&out, h.dim())?;
        if empty || v.points().next().is_some() {
            return Ok(v);
        }
        let mut gens = v.generators().to_vec();
        gens.push(crate::Generator::Point(vec![Rational::zero(); h.dim()]));
        VRep::new(h.dim(), gens)
    }

    fn v_to_h(&self, v: &VRep) -> Result<HRep, PolyError> {
        let g = lock();
        if v.is_empty() {
            // The empty set: 0 >= 1. (cddlib rejects an empty V-matrix.)
            let mut row = vec![Rational::zero(); v.dim() + 1];
            row[0] = Rational::from(-1);
            return HRep::new(v.dim(), vec![row], []);
        }
        if v.points().next().is_none() {
            return Err(PolyError::InvalidInput(
                "a V-representation needs at least one point (add the origin for a cone)".into(),
            ));
        }
        let m = v_mat(&g, v)?;
        let (out, _) = dd(&g, &m, "dd_DDMatrix2Poly2 (V to H)")?;
        if out.is_generator() {
            return Err(PolyError::Backend("V to H returned a V-matrix".into()));
        }
        hrep_from(&out, v.dim())
    }

    fn canonicalize_h(&self, h: &HRep) -> Result<Canonical<HRep>, PolyError> {
        let g = lock();
        if h.is_empty() {
            return Ok(Canonical {
                rep: h.clone(),
                implied_linearity: BTreeSet::new(),
                redundant: BTreeSet::new(),
                new_position: Vec::new(),
            });
        }
        let m = h_mat(&g, h)?;
        let (out, implied_linearity, redundant, new_position) = canonicalize(&g, &m, h.len())?;
        Ok(Canonical {
            rep: hrep_from(&out, h.dim())?,
            implied_linearity,
            redundant,
            new_position,
        })
    }

    fn canonicalize_v(&self, v: &VRep) -> Result<Canonical<VRep>, PolyError> {
        let g = lock();
        if v.is_empty() {
            return Ok(Canonical {
                rep: v.clone(),
                implied_linearity: BTreeSet::new(),
                redundant: BTreeSet::new(),
                new_position: Vec::new(),
            });
        }
        let m = v_mat(&g, v)?;
        let (out, implied_linearity, redundant, new_position) = canonicalize(&g, &m, v.len())?;
        Ok(Canonical {
            rep: vrep_from(&out, v.dim())?,
            implied_linearity,
            redundant,
            new_position,
        })
    }

    fn solve_lp(&self, lp: &Lp) -> Result<LpSolution, PolyError> {
        let h = &lp.constraints;
        if lp.objective.len() != h.dim() + 1 {
            return Err(PolyError::InvalidInput(format!(
                "objective has {} entries, expected {}",
                lp.objective.len(),
                h.dim() + 1
            )));
        }
        if h.dim() == 0 {
            return Err(PolyError::InvalidInput("LP in dimension 0".into()));
        }
        let g = lock();
        let m = h_mat(&g, h)?;
        for (j, c) in lp.objective.iter().enumerate() {
            let s = cstring(c);
            // SAFETY: lock held; j < d.
            if unsafe { ffi::cop_mat_set_obj(m.ptr, j as c_long, s.as_ptr()) } != 0 {
                return Err(PolyError::Backend(format!(
                    "cddlib rejected the rational {c}"
                )));
            }
        }
        // SAFETY: lock held; valid matrix.
        unsafe {
            ffi::cop_mat_set_sense(
                m.ptr,
                match lp.sense {
                    Sense::Maximize => 1,
                    Sense::Minimize => 2,
                },
            )
        };
        let solver = match lp.solver {
            LpSolver::CrissCross => 0,
            LpSolver::DualSimplex => 1,
        };
        let mut err: c_int = 0;
        // SAFETY: lock held; valid matrix.
        let lpp = unsafe { ffi::cop_lp_solve(m.ptr, solver, &mut err) };
        if let Some(error) = CddError::from_code(err) {
            return Err(PolyError::Cdd {
                op: "dd_LPSolve",
                error,
            });
        }
        if lpp.is_null() {
            return Err(PolyError::Backend("dd_LPSolve returned no LP".into()));
        }
        let res = read_lp(lpp, h);
        // SAFETY: lock still held; we own lpp.
        unsafe { ffi::cop_lp_free(lpp) };
        res
    }
}

/// Extract an `rcdd::lpcdd`-style result from a solved `dd_LPPtr` (lock held by the caller).
fn read_lp(lpp: *mut c_void, h: &HRep) -> Result<LpSolution, PolyError> {
    // SAFETY (whole function): the caller holds the lock and lpp is a solved LP whose d equals
    // the matrix's column count; all indices below are within cddlib's array bounds
    // (sol/dsol: 0..d-1, nbindex: 1..d).
    unsafe {
        let status = LpStatus::from_code(ffi::cop_lp_status(lpp))?;
        let d = ffi::cop_lp_d(lpp) as usize;
        if d != h.dim() + 1 {
            return Err(PolyError::Backend(format!(
                "LP dimension changed: {d} != {}",
                h.dim() + 1
            )));
        }
        let nrow = h.len();
        let lin: Vec<usize> = h.linearity().iter().copied().collect();
        // LP row r (1-based) -> (input row, sign); cf. dd_Matrix2LP and rcdd's lpcdd.c.
        let map_row = |r: usize| -> Option<(usize, bool)> {
            if (1..=nrow).contains(&r) {
                Some((r - 1, true))
            } else if r > nrow && r - nrow <= lin.len() {
                Some((lin[r - nrow - 1], false))
            } else {
                None
            }
        };
        let read_vec = |f: unsafe extern "C" fn(*mut c_void, c_long) -> *mut c_char,
                        range: std::ops::Range<usize>|
         -> Result<Vec<Rational>, PolyError> {
            range.map(|j| take_rational(f(lpp, j as c_long))).collect()
        };
        let duals = || -> Result<Vec<Rational>, PolyError> {
            let mut y = vec![Rational::zero(); nrow];
            for j in 2..=d {
                let r = ffi::cop_lp_nbindex(lpp, j as c_long);
                if r > 0 {
                    let (row, plus) = map_row(r as usize).ok_or_else(|| {
                        PolyError::Backend(format!("dual index {r} out of range"))
                    })?;
                    let v = take_rational(ffi::cop_lp_dsol(lpp, (j - 1) as c_long))?;
                    if plus {
                        y[row] += v;
                    } else {
                        y[row] -= v;
                    }
                }
            }
            Ok(y)
        };
        let mut sol = LpSolution {
            status,
            optimum: None,
            primal: None,
            dual: None,
            primal_direction: None,
            dual_direction: None,
        };
        match status {
            LpStatus::Optimal => {
                sol.primal = Some(read_vec(ffi::cop_lp_sol, 1..d)?);
                sol.dual = Some(duals()?);
                sol.optimum = Some(take_rational(ffi::cop_lp_optvalue(lpp))?);
            }
            LpStatus::Inconsistent => {
                let mut y = duals()?;
                let re = ffi::cop_lp_re(lpp);
                let (row, plus) = usize::try_from(re)
                    .ok()
                    .and_then(map_row)
                    .ok_or_else(|| PolyError::Backend(format!("evidence row {re} out of range")))?;
                y[row] = Rational::from(if plus { 1 } else { -1 });
                sol.dual_direction = Some(y);
            }
            LpStatus::DualInconsistent | LpStatus::StrucDualInconsistent => {
                sol.primal_direction = Some(read_vec(ffi::cop_lp_sol, 1..d)?);
            }
            _ => {}
        }
        Ok(sol)
    }
}
