//! The lrslib backend (Cargo feature `lrs`): H→V and V→H by lexicographic reverse search over
//! the vendored lrslib 7.3a (`vendor/lrslib`, GPL-2.0-or-later, like the rest of this crate).
//!
//! # Arithmetic
//!
//! lrslib is compiled three times, as its own hybrid `lrs` binary is: 64-bit integers with
//! overflow checks, 128-bit integers with overflow checks (where the C compiler has `__int128`),
//! and GMP (or mini-gmp with the `mini-gmp` feature). A computation starts in 64-bit arithmetic
//! (or straight in GMP if an input number does not fit in 62 bits) and restarts from scratch in
//! the next wider arithmetic when lrslib reports an overflow. Every result is exact.
//!
//! # What goes through lrslib
//!
//! [`Lrs::h_to_v`] and [`Lrs::v_to_h`] run lrslib. Redundancy removal and LP are delegated to
//! [`Cdd`](crate::Cdd) (lrslib's `redund`/LP add nothing the cddlib ones lack here), so
//! [`Lrs`] is a complete [`PolyBackend`].
//!
//! # Output conventions (differences from cddlib)
//!
//! The *polyhedron* is the same as cddlib's, but its description differs in ways that do not
//! change it:
//!
//! * order: points, then rays, then lines (lrslib's reverse-search order within each kind);
//! * vertex representatives: with a nontrivial lineality space, lrslib's vertices are those
//!   with zero in its "redundant columns", cddlib's are different representatives of the same
//!   classes modulo the lineality space; the lineality bases differ in the same way;
//! * rays and facets are scaled to primitive integer vectors and de-duplicated (lrslib can
//!   emit a ray more than once, "Duplicate rays may be present").
//!
//! Use [`VRep::equivalent`](crate::VRep::equivalent) / [`HRep::equivalent`](crate::HRep::equivalent)
//! to compare results across backends.
//!
//! # Global state
//!
//! lrslib keeps globals (arithmetic setup, its list of problem data blocks, the output stream,
//! the overflow flag), so every call runs under one process-wide mutex of its own (separate
//! from cddlib's). lrslib's warnings go to a null device, never to the host's stdout.

use std::collections::HashSet;
use std::ffi::{c_char, c_int, c_long, c_void, CStr, CString};
use std::sync::Mutex;

use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::{One, Signed, Zero};

use crate::backend::{Canonical, PolyBackend};
use crate::error::PolyError;
use crate::lp::{Lp, LpSolution};
use crate::rational::Rational;
use crate::rep::{Generator, HRep, VRep};

type EmitFn = extern "C" fn(*mut c_void, c_int, c_long, *const *const c_char);

mod ffi {
    use super::*;
    extern "C" {
        pub fn co_lrs_run_1(
            m: c_long,
            n: c_long,
            hull: c_int,
            cells: *const *const c_char,
            eq: *const c_int,
            emit: EmitFn,
            ctx: *mut c_void,
        ) -> c_int;
        #[cfg(co_lrs_b128_yes)]
        pub fn co_lrs_run_2(
            m: c_long,
            n: c_long,
            hull: c_int,
            cells: *const *const c_char,
            eq: *const c_int,
            emit: EmitFn,
            ctx: *mut c_void,
        ) -> c_int;
        pub fn co_lrs_run_gmp(
            m: c_long,
            n: c_long,
            hull: c_int,
            cells: *const *const c_char,
            eq: *const c_int,
            emit: EmitFn,
            ctx: *mut c_void,
        ) -> c_int;
    }
}

static LRS_LOCK: Mutex<()> = Mutex::new(());

/// The arithmetic an lrslib computation finished in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LrsArithmetic {
    /// 64-bit integers (with overflow checks).
    Long64,
    /// 128-bit integers (with overflow checks).
    Long128,
    /// GMP (or mini-gmp) arbitrary precision.
    Gmp,
}

impl LrsArithmetic {
    fn next(self) -> Option<LrsArithmetic> {
        match self {
            LrsArithmetic::Long64 => {
                if cfg!(co_lrs_b128_yes) {
                    Some(LrsArithmetic::Long128)
                } else {
                    Some(LrsArithmetic::Gmp)
                }
            }
            LrsArithmetic::Long128 => Some(LrsArithmetic::Gmp),
            LrsArithmetic::Gmp => None,
        }
    }
}

/// Rows collected by the emit callback.
#[derive(Default)]
struct Collected {
    /// lrslib's linearity matrix (kind 0).
    lin: Vec<Vec<BigInt>>,
    /// Reverse-search output rows (kind 1).
    out: Vec<Vec<BigInt>>,
    /// The first unparsable value, if any (never panic across the FFI boundary).
    error: Option<String>,
}

extern "C" fn emit(ctx: *mut c_void, kind: c_int, n: c_long, values: *const *const c_char) {
    // SAFETY: ctx is the &mut Collected passed to co_lrs_run_* by `run`, alive for the call;
    // values points to n NUL-terminated strings owned by the shim for this call.
    let c = unsafe { &mut *(ctx as *mut Collected) };
    if c.error.is_some() {
        return;
    }
    let mut row = Vec::with_capacity(n.max(0) as usize);
    for j in 0..n.max(0) as usize {
        let s = unsafe { CStr::from_ptr(*values.add(j)) };
        match s
            .to_str()
            .ok()
            .and_then(|t| t.trim().parse::<BigInt>().ok())
        {
            Some(v) => row.push(v),
            None => {
                c.error = Some(format!("lrslib emitted a non-integer {s:?}"));
                return;
            }
        }
    }
    if kind == 0 {
        c.lin.push(row);
    } else {
        c.out.push(row);
    }
}

/// Outcome of one lrslib run.
enum Run {
    Done(Collected, LrsArithmetic),
    /// lrslib found no starting basis: an empty polyhedron (or a failure; callers check).
    NoBasis,
}

fn fits_long(q: &Rational) -> bool {
    q.numer().bits() <= 62 && q.denom().bits() <= 62
}

/// Run lrslib on `rows` (cdd layout, `n` columns each), restarting in wider arithmetic on
/// overflow.
fn run(rows: &[Vec<Rational>], eq: &[bool], hull: bool) -> Result<Run, PolyError> {
    let m = rows.len();
    let n = rows.first().map_or(0, Vec::len);
    let cstrings: Vec<CString> = rows
        .iter()
        .flatten()
        .map(|q| CString::new(q.to_string()).expect("rational string contains NUL"))
        .collect();
    let cells: Vec<*const c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
    let eqs: Vec<c_int> = eq.iter().map(|&e| e as c_int).collect();
    let mut arith = if rows.iter().flatten().all(fits_long) {
        LrsArithmetic::Long64
    } else {
        LrsArithmetic::Gmp
    };
    let _g = LRS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        let mut c = Collected::default();
        let f = match arith {
            LrsArithmetic::Long64 => ffi::co_lrs_run_1,
            #[cfg(co_lrs_b128_yes)]
            LrsArithmetic::Long128 => ffi::co_lrs_run_2,
            #[cfg(not(co_lrs_b128_yes))]
            LrsArithmetic::Long128 => unreachable!("no 128-bit lrslib on this target"),
            LrsArithmetic::Gmp => ffi::co_lrs_run_gmp,
        };
        // SAFETY: lock held; `cells` has m*n valid C strings and `eqs` m entries, both alive
        // for the call; `emit` only touches `c` through ctx during the call.
        let rc = unsafe {
            f(
                m as c_long,
                n as c_long,
                hull as c_int,
                cells.as_ptr(),
                eqs.as_ptr(),
                emit,
                &mut c as *mut Collected as *mut c_void,
            )
        };
        match rc {
            0 => {
                if let Some(e) = c.error {
                    return Err(PolyError::Backend(e));
                }
                return Ok(Run::Done(c, arith));
            }
            1 => match arith.next() {
                Some(a) => arith = a,
                None => {
                    return Err(PolyError::Backend(
                        "lrslib reported an overflow in GMP arithmetic".into(),
                    ))
                }
            },
            2 => return Ok(Run::NoBasis),
            _ => {
                return Err(PolyError::Backend(format!(
                    "lrslib failed (allocation or input error, code {rc})"
                )))
            }
        }
    }
}

/// `v` divided by the gcd of its entries (a primitive integer vector; zero stays zero).
fn primitive(v: &[BigInt]) -> Vec<BigInt> {
    let g = v.iter().fold(BigInt::zero(), |g, x| g.gcd(x));
    if g.is_zero() || g.is_one() {
        return v.to_vec();
    }
    v.iter().map(|x| x / &g).collect()
}

fn ints(v: &[BigInt]) -> Vec<Rational> {
    v.iter()
        .map(|x| Rational::from_integer(x.clone()))
        .collect()
}

/// The lrslib backend. See the [module docs](self) for its arithmetic, its global state and
/// how its output conventions differ from cddlib's.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lrs;

impl Lrs {
    /// H→V, also reporting the arithmetic lrslib finished in.
    pub fn h_to_v_arith(&self, h: &HRep) -> Result<(VRep, LrsArithmetic), PolyError> {
        if h.dim() == 0 || h.is_empty() {
            // R^0, or no constraints (the whole space): nothing for reverse search to do.
            return Ok((crate::Cdd.h_to_v(h)?, LrsArithmetic::Long64));
        }
        let eq: Vec<bool> = (0..h.len()).map(|i| h.is_linearity(i)).collect();
        let (c, arith) = match run(h.rows(), &eq, false)? {
            Run::Done(c, a) => (c, a),
            Run::NoBasis => return no_basis(h),
        };
        let d = h.dim();
        let mut gens = Vec::new();
        let mut seen_rays: HashSet<Vec<BigInt>> = HashSet::new();
        let mut seen_points: HashSet<Vec<Rational>> = HashSet::new();
        let mut rays = Vec::new();
        for row in &c.out {
            if row.len() != d + 1 {
                return Err(PolyError::Backend(
                    "lrslib output row of wrong length".into(),
                ));
            }
            if row[0].is_zero() {
                let r = primitive(&row[1..]);
                if r.iter().all(Zero::is_zero) {
                    continue;
                }
                if seen_rays.insert(r.clone()) {
                    rays.push(Generator::Ray(ints(&r)));
                }
            } else {
                let den = &row[0];
                let p: Vec<Rational> = row[1..]
                    .iter()
                    .map(|x| Rational::new(x.clone(), den.clone()))
                    .collect();
                if seen_points.insert(p.clone()) {
                    gens.push(Generator::Point(p));
                }
            }
        }
        if gens.is_empty() {
            // a nonempty cone: lrslib lists only rays and lines; make the apex explicit (as
            // `Cdd::h_to_v` does)
            gens.push(Generator::Point(vec![Rational::zero(); d]));
        }
        gens.extend(rays);
        for row in &c.lin {
            if row.len() != d + 1 {
                return Err(PolyError::Backend(
                    "lrslib linearity row of wrong length".into(),
                ));
            }
            let l = primitive(&row[1..]);
            if !l.iter().all(Zero::is_zero) {
                gens.push(Generator::Line(ints(&l)));
            }
        }
        Ok((VRep::new(d, gens)?, arith))
    }

    /// V→H, also reporting the arithmetic lrslib finished in.
    pub fn v_to_h_arith(&self, v: &VRep) -> Result<(HRep, LrsArithmetic), PolyError> {
        if v.is_empty() || v.points().next().is_none() || v.dim() == 0 {
            // the empty set, invalid input, or R^0: cddlib's answer (or error) is the one
            return Ok((crate::Cdd.v_to_h(v)?, LrsArithmetic::Long64));
        }
        let (rows, lin) = v.to_cdd_rows();
        let eq: Vec<bool> = (0..rows.len()).map(|i| lin.contains(&i)).collect();
        let (c, arith) = match run(&rows, &eq, true)? {
            Run::Done(c, a) => (c, a),
            Run::NoBasis => {
                return Err(PolyError::Backend(
                    "lrslib found no starting basis for a nonempty V-representation".into(),
                ))
            }
        };
        let d = v.dim();
        let mut out_rows = Vec::new();
        let mut linearity = Vec::new();
        let mut seen: HashSet<Vec<BigInt>> = HashSet::new();
        for row in &c.out {
            if row.len() != d + 1 {
                return Err(PolyError::Backend(
                    "lrslib facet row of wrong length".into(),
                ));
            }
            let f = primitive(row);
            if !f.iter().all(Zero::is_zero) && seen.insert(f.clone()) {
                out_rows.push(ints(&f));
            }
        }
        for row in &c.lin {
            if row.len() != d + 1 {
                return Err(PolyError::Backend(
                    "lrslib linearity row of wrong length".into(),
                ));
            }
            let mut f = primitive(row);
            // equations: fix the sign so that the first nonzero entry is positive
            if f.iter()
                .find(|x| !x.is_zero())
                .is_some_and(|x| x.is_negative())
            {
                f.iter_mut().for_each(|x| *x = -x.clone());
            }
            if !f.iter().all(Zero::is_zero) {
                linearity.push(out_rows.len());
                out_rows.push(ints(&f));
            }
        }
        Ok((HRep::new(d, out_rows, linearity)?, arith))
    }
}

/// lrslib found no starting basis for `h`: confirm emptiness with cddlib's exact LP.
fn no_basis(h: &HRep) -> Result<(VRep, LrsArithmetic), PolyError> {
    let lp = Lp::new(
        h.clone(),
        vec![Rational::zero(); h.dim() + 1],
        crate::Sense::Minimize,
    )?;
    let s = crate::Cdd.solve_lp(&lp)?;
    use crate::LpStatus::*;
    match s.status {
        Inconsistent | StrucInconsistent | DualUnbounded => {
            Ok((VRep::new(h.dim(), Vec::new())?, LrsArithmetic::Long64))
        }
        _ => Err(PolyError::Backend(
            "lrslib found no starting basis, but the polyhedron is not empty".into(),
        )),
    }
}

impl PolyBackend for Lrs {
    fn name(&self) -> &'static str {
        "lrslib"
    }

    /// H→V by reverse search. The same polyhedron as [`Cdd`](crate::Cdd)'s output, in
    /// lrslib's conventions (see the [module docs](self)). An empty polyhedron gives an empty
    /// [`VRep`]; a nonempty cone gets the origin as its point.
    fn h_to_v(&self, h: &HRep) -> Result<VRep, PolyError> {
        Ok(self.h_to_v_arith(h)?.0)
    }

    /// V→H by reverse search: facets (primitive integer rows) and, as linearity rows, the
    /// equations of the affine hull.
    fn v_to_h(&self, v: &VRep) -> Result<HRep, PolyError> {
        Ok(self.v_to_h_arith(v)?.0)
    }

    /// Delegated to cddlib.
    fn canonicalize_h(&self, h: &HRep) -> Result<Canonical<HRep>, PolyError> {
        crate::Cdd.canonicalize_h(h)
    }

    /// Delegated to cddlib.
    fn canonicalize_v(&self, v: &VRep) -> Result<Canonical<VRep>, PolyError> {
        crate::Cdd.canonicalize_v(v)
    }

    /// Delegated to cddlib.
    fn solve_lp(&self, lp: &Lp) -> Result<LpSolution, PolyError> {
        crate::Cdd.solve_lp(lp)
    }
}
