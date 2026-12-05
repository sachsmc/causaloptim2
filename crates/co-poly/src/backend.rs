//! The backend abstraction.
//!
//! Every polyhedral operation goes through [`PolyBackend`], so that P2 can add an lrslib backend
//! behind a Cargo feature (e.g. `lrs`) without touching callers. [`Cdd`](crate::Cdd) is the
//! default and, for now, the only backend; [`default_backend`] returns it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::PolyError;
use crate::lp::{Lp, LpSolution};
use crate::rep::{HRep, VRep};

/// What happened to one input row during canonicalisation (cddlib's `newpos`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RowFate {
    /// Kept, at this 0-based row index of the output.
    Kept(usize),
    /// Removed as redundant.
    Removed,
    /// Removed as a duplicate of this 0-based input row.
    DuplicateOf(usize),
}

/// A representation in canonical form, with the bookkeeping `rcdd::redundant` returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Canonical<T> {
    /// The canonical representation: no redundant rows, all implicit linearities explicit.
    pub rep: T,
    /// 0-based input rows found to be implicit linearities (equalities for an H-rep, lines for
    /// a V-rep).
    pub implied_linearity: BTreeSet<usize>,
    /// 0-based input rows removed as redundant.
    pub redundant: BTreeSet<usize>,
    /// For every input row, where it went.
    pub new_position: Vec<RowFate>,
}

/// Exact polyhedral computation.
///
/// Implementations must be exact (rational arithmetic) and safe to call from several threads
/// (serialising internally if the underlying library is not thread-safe).
pub trait PolyBackend: Send + Sync {
    /// Short name, e.g. `"cddlib"`.
    fn name(&self) -> &'static str;

    /// H→V: the generators (points, rays, lines) of an H-representation (`rcdd::scdd` on an
    /// H-matrix).
    fn h_to_v(&self, h: &HRep) -> Result<VRep, PolyError>;

    /// V→H: the inequalities and equalities of a V-representation (`rcdd::scdd` on a V-matrix).
    fn v_to_h(&self, v: &VRep) -> Result<HRep, PolyError>;

    /// Redundancy removal and implicit-linearity detection for an H-representation
    /// (`rcdd::redundant`).
    fn canonicalize_h(&self, h: &HRep) -> Result<Canonical<HRep>, PolyError>;

    /// Redundancy removal and implicit-linearity detection for a V-representation
    /// (`rcdd::redundant`).
    fn canonicalize_v(&self, v: &VRep) -> Result<Canonical<VRep>, PolyError>;

    /// Exact LP (`rcdd::lpcdd`).
    fn solve_lp(&self, lp: &Lp) -> Result<LpSolution, PolyError>;
}

/// The default backend (cddlib).
pub fn default_backend() -> &'static dyn PolyBackend {
    &crate::cdd::Cdd
}
