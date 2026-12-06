//! Backend selection for H→V (card P2): problem features and the heuristic that picks cddlib
//! or lrslib per problem. The rule and the data it was fitted to are in
//! `spec/decisions/backend-selection.md`.

use std::collections::HashSet;
use std::fmt;
use std::str::FromStr;

use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::{One, Signed, ToPrimitive};
use serde::{Deserialize, Serialize};

use crate::error::PolyError;
use crate::rational::Rational;
use crate::rep::HRep;

/// A concrete vertex-enumeration backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackendKind {
    /// cddlib (double description), [`Cdd`](crate::Cdd).
    Cdd,
    /// lrslib (lexicographic reverse search), `Lrs` (Cargo feature `lrs`).
    Lrs,
}

impl BackendKind {
    /// Whether this backend is compiled in.
    pub fn available(self) -> bool {
        match self {
            BackendKind::Cdd => true,
            BackendKind::Lrs => cfg!(feature = "lrs"),
        }
    }

    /// The library name (`"cddlib"`, `"lrslib"`), as `PolyBackend::name` reports it.
    pub fn library(self) -> &'static str {
        match self {
            BackendKind::Cdd => "cddlib",
            BackendKind::Lrs => "lrslib",
        }
    }
}

/// The user's backend choice: a fixed backend, or `Auto` (the heuristic, [`choose`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackendChoice {
    /// Pick per problem with [`choose`] (the default).
    #[default]
    Auto,
    /// Always cddlib.
    Cdd,
    /// Always lrslib (an error if the `lrs` feature is not compiled in).
    Lrs,
}

impl BackendChoice {
    /// The backend to use for `h`: the fixed one, or the heuristic's pick.
    pub fn resolve(self, h: &HRep) -> BackendKind {
        match self {
            BackendChoice::Auto if !BackendKind::Lrs.available() => BackendKind::Cdd,
            BackendChoice::Auto => choose(&HFeatures::of(h)),
            BackendChoice::Cdd => BackendKind::Cdd,
            BackendChoice::Lrs => BackendKind::Lrs,
        }
    }

    /// The command-line spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            BackendChoice::Auto => "auto",
            BackendChoice::Cdd => "cdd",
            BackendChoice::Lrs => "lrs",
        }
    }
}

impl fmt::Display for BackendChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BackendChoice {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "auto" => Ok(BackendChoice::Auto),
            "cdd" | "cddlib" => Ok(BackendChoice::Cdd),
            "lrs" | "lrslib" => Ok(BackendChoice::Lrs),
            other => Err(format!(
                "unknown backend {other:?} (expected auto, cdd or lrs)"
            )),
        }
    }
}

/// Redundancy removal before vertex enumeration (causaloptim 1.x's `redundant` option is
/// [`Redundancy::Full`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Redundancy {
    /// Enumerate the H-representation as given.
    None,
    /// Drop rows that repeat another row up to a positive factor (and inequalities implied by
    /// an equation row with the same direction). Exact and linear-time; the default.
    #[default]
    Duplicates,
    /// Full redundancy removal with LPs (`canonicalize_h`, i.e. `rcdd::redundant`): the 1.x
    /// `redundant = TRUE` option.
    Full,
}

impl Redundancy {
    /// The command-line spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Redundancy::None => "none",
            Redundancy::Duplicates => "duplicates",
            Redundancy::Full => "full",
        }
    }
}

impl fmt::Display for Redundancy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Redundancy {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "none" | "off" => Ok(Redundancy::None),
            "duplicates" | "dup" => Ok(Redundancy::Duplicates),
            "full" | "on" => Ok(Redundancy::Full),
            other => Err(format!(
                "unknown redundancy removal {other:?} (expected none, duplicates or full)"
            )),
        }
    }
}

/// `r` scaled by a positive factor so that its first nonzero entry is `±1`, with the sign
/// flipped as well if `either_sign` (for equations). `None` for a zero row.
fn normalized(r: &[Rational], either_sign: bool) -> Option<Vec<Rational>> {
    let lead = r.iter().find(|x| !x.is_zero())?;
    let s = if either_sign {
        lead.clone()
    } else {
        lead.abs()
    };
    if s == Rational::one() {
        return Some(r.to_vec());
    }
    Some(r.iter().map(|x| x / &s).collect())
}

impl HRep {
    /// The H-representation without duplicate rows: an inequality row is dropped if an
    /// earlier inequality, or any equation, has the same direction up to a positive factor
    /// (an equation also up to sign); an equation row is dropped if an earlier equation has
    /// the same direction up to any nonzero factor. The polyhedron is unchanged, and the kept
    /// rows keep their order. Zero rows are kept.
    pub fn without_duplicate_rows(&self) -> HRep {
        let mut eqs: HashSet<Vec<Rational>> = HashSet::new();
        let mut keep = vec![true; self.len()];
        for (i, r) in self.rows().iter().enumerate() {
            if self.is_linearity(i) {
                if let Some(n) = normalized(r, true) {
                    if !eqs.insert(n) {
                        keep[i] = false;
                    }
                }
            }
        }
        let mut ineqs: HashSet<Vec<Rational>> = HashSet::new();
        for (i, r) in self.rows().iter().enumerate() {
            if self.is_linearity(i) {
                continue;
            }
            let Some(n) = normalized(r, false) else {
                continue;
            };
            let as_eq = normalized(&n, true).expect("nonzero row");
            if eqs.contains(&as_eq) || !ineqs.insert(n) {
                keep[i] = false;
            }
        }
        if keep.iter().all(|&k| k) {
            return self.clone();
        }
        let mut rows = Vec::with_capacity(self.len());
        let mut lin = Vec::new();
        for (i, r) in self.rows().iter().enumerate() {
            if keep[i] {
                if self.is_linearity(i) {
                    lin.push(rows.len());
                }
                rows.push(r.clone());
            }
        }
        HRep::new(self.dim(), rows, lin).expect("subset of a valid H-representation")
    }
}

/// What [`h_to_v_with`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Enumeration {
    /// The backend that enumerated.
    pub backend: BackendKind,
    /// Rows of the input.
    pub rows: usize,
    /// Rows after redundancy removal (the rows the backend saw).
    pub rows_enumerated: usize,
}

/// H→V with redundancy removal and backend selection: the production path of
/// `co_bounds::AutoBackend` and of the P1/P2 enumeration benchmarks.
pub fn h_to_v_with(
    h: &HRep,
    choice: BackendChoice,
    redundancy: Redundancy,
) -> Result<(crate::VRep, Enumeration), PolyError> {
    use crate::backend::PolyBackend as _;
    let reduced;
    let h2 = match redundancy {
        Redundancy::None => h,
        Redundancy::Duplicates => {
            reduced = h.without_duplicate_rows();
            &reduced
        }
        Redundancy::Full => {
            reduced = crate::Cdd.canonicalize_h(h)?.rep;
            &reduced
        }
    };
    let backend = choice.resolve(h2);
    let v = match backend {
        BackendKind::Cdd => crate::Cdd.h_to_v(h2)?,
        #[cfg(feature = "lrs")]
        BackendKind::Lrs => crate::Lrs.h_to_v(h2)?,
        #[cfg(not(feature = "lrs"))]
        BackendKind::Lrs => {
            return Err(PolyError::Unsupported {
                backend: "lrslib",
                op: "h_to_v (co-poly was built without the `lrs` feature)",
            })
        }
    };
    Ok((
        v,
        Enumeration {
            backend,
            rows: h.len(),
            rows_enumerated: h2.len(),
        },
    ))
}

/// Cheap features of an H-representation: sizes, ranks and the coefficient type.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HFeatures {
    /// Ambient dimension `d`.
    pub dim: usize,
    /// Number of inequality rows.
    pub inequalities: usize,
    /// Number of equation (linearity) rows.
    pub equations: usize,
    /// Dimension estimate `d − rank(A)`, with rank over a 61-bit prime field.
    pub lineality: usize,
    /// Effective dimension estimate `rank(A) − rank(A_eq)` modulo that prime: the dimension
    /// modulo lineality and explicit equations, except for implicit equations or a bad prime.
    pub effective_dim: usize,
    /// Whether every coefficient (columns `1..=d`) is `-1`, `0` or `1` (0/1-type systems,
    /// typically highly degenerate).
    pub unit_coefficients: bool,
}

/// The prime `2^61 − 1` of [`rank_mod_p`].
const P61: u64 = (1 << 61) - 1;

fn mul_mod(a: u64, b: u64) -> u64 {
    ((a as u128 * b as u128) % P61 as u128) as u64
}

fn pow_mod(mut a: u64, mut e: u64) -> u64 {
    let mut r = 1;
    while e > 0 {
        if e & 1 == 1 {
            r = mul_mod(r, a);
        }
        a = mul_mod(a, a);
        e >>= 1;
    }
    r
}

/// `x mod 2^61 − 1`, in `0..P61`.
fn big_mod(x: &BigInt) -> u64 {
    if let Some(v) = x.to_i64() {
        return v.rem_euclid(P61 as i64) as u64;
    }
    let p = BigInt::from(P61);
    let r = x % &p;
    let r = if r.is_negative() { r + p } else { r };
    r.to_u64().expect("reduced modulo a 61-bit prime")
}

/// Row `r` as integers modulo `2^61 − 1`, after multiplying it by the lcm of its denominators
/// (which changes no rank).
fn row_mod_p(r: &[Rational]) -> Vec<u64> {
    let one = BigInt::one();
    let l = r.iter().fold(one.clone(), |l, x| {
        if x.denom().is_one() {
            l
        } else {
            l.lcm(x.denom())
        }
    });
    r.iter()
        .map(|x| {
            if l.is_one() {
                big_mod(x.numer())
            } else {
                big_mod(&(x.numer() * (&l / x.denom())))
            }
        })
        .collect()
}

/// Rank of `rows` over the field `Z / (2^61 − 1)` (Gaussian elimination). It is at most the
/// rank over the rationals, and equal to it unless the prime divides every maximal nonzero
/// minor, which the integer matrices met here never make happen (and the result only steers a
/// heuristic). Exact and scale-free, unlike a floating-point rank, which loses rank on
/// Vandermonde-like inputs (e.g. the cyclic-polytope benchmarks).
fn rank_mod_p(mut rows: Vec<Vec<u64>>) -> usize {
    let Some(ncol) = rows.first().map(Vec::len) else {
        return 0;
    };
    let mut rank = 0;
    for c in 0..ncol {
        let Some(p) = (rank..rows.len()).find(|&i| rows[i][c] != 0) else {
            continue;
        };
        rows.swap(rank, p);
        let inv = pow_mod(rows[rank][c], P61 - 2);
        let pivot: Vec<u64> = rows[rank].iter().map(|&x| mul_mod(x, inv)).collect();
        for r in rows.iter_mut().skip(rank + 1) {
            let f = r[c];
            if f != 0 {
                for (x, &y) in r.iter_mut().zip(&pivot).skip(c) {
                    // x − f·y (mod p)
                    *x = (*x + P61 - mul_mod(f, y)) % P61;
                }
            }
        }
        rank += 1;
        if rank == rows.len() {
            break;
        }
    }
    rank
}

impl HFeatures {
    /// The features of `h`: one pass over the entries plus two exact ranks modulo a prime
    /// (`O(m d²)`, negligible next to any enumeration).
    pub fn of(h: &HRep) -> HFeatures {
        let d = h.dim();
        let unit = h.rows().iter().all(|r| {
            r[1..]
                .iter()
                .all(|x| x.is_zero() || (x.denom().is_one() && x.numer().magnitude().is_one()))
        });
        let (rank_all, rank_eq) = if d == 0 {
            (0, 0)
        } else {
            let all: Vec<Vec<u64>> = h.rows().iter().map(|r| row_mod_p(&r[1..])).collect();
            let eqs: Vec<Vec<u64>> = h.linearity().iter().map(|&i| all[i].clone()).collect();
            (rank_mod_p(all), rank_mod_p(eqs))
        };
        HFeatures {
            dim: d,
            inequalities: h.len() - h.linearity().len(),
            equations: h.linearity().len(),
            lineality: d - rank_all,
            effective_dim: rank_all.saturating_sub(rank_eq),
            unit_coefficients: unit,
        }
    }
}

/// Up to this [`HFeatures::effective_dim`], [`choose`] always picks lrslib. Fitted to the card
/// P2 benchmarks (`spec/decisions/backend-selection.md`).
pub const LRS_MAX_EFFECTIVE_DIM: usize = 12;

/// Above [`LRS_MAX_EFFECTIVE_DIM`], a bounded system (no lineality) with unit coefficients and
/// more than this many rows per effective dimension counts as highly degenerate, and
/// [`choose`] picks cddlib (`spec/decisions/backend-selection.md`: the benchmarks only bound it
/// from below).
pub const CDD_MIN_ROWS_PER_DIM: usize = 4;

/// The heuristic: which backend to use for an H→V problem with features `f`. Never returns a
/// backend that is not compiled in.
///
/// lrslib, except for degenerate 0/1 systems in higher dimension: cddlib if
/// `effective_dim > LRS_MAX_EFFECTIVE_DIM`, the coefficients are all `-1`, `0`, `1`, and either
/// the polyhedron has a nontrivial lineality space (like the larger causaloptim duals) or more
/// than [`CDD_MIN_ROWS_PER_DIM`] rows (inequalities and equations) per effective dimension.
/// See `spec/decisions/backend-selection.md` for the benchmark data and the rationale.
pub fn choose(f: &HFeatures) -> BackendKind {
    if !BackendKind::Lrs.available() {
        return BackendKind::Cdd;
    }
    let rows = f.inequalities + f.equations;
    let degenerate01 = f.effective_dim > LRS_MAX_EFFECTIVE_DIM
        && f.unit_coefficients
        && (f.lineality > 0 || rows > CDD_MIN_ROWS_PER_DIM * f.effective_dim);
    if degenerate01 {
        BackendKind::Cdd
    } else {
        BackendKind::Lrs
    }
}
