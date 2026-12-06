//! Errors.

use std::fmt;

use crate::rational::ParseRationalError;

/// cddlib's `dd_ErrorType`, in declaration order (`cddtypes.h`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum CddError {
    DimensionTooLarge,
    ImproperInputFormat,
    NegativeMatrixSize,
    EmptyVrepresentation,
    EmptyHrepresentation,
    EmptyRepresentation,
    IFileNotFound,
    OFileNotOpen,
    NoLPObjective,
    NoRealNumberSupport,
    NotAvailForH,
    NotAvailForV,
    CannotHandleLinearity,
    RowIndexOutOfRange,
    ColIndexOutOfRange,
    LPCycling,
    NumericallyInconsistent,
    /// A code outside cddlib's enum (should not happen).
    Unknown(i32),
}

impl CddError {
    /// Map a raw `dd_ErrorType`; `None` for `dd_NoError` (17).
    pub(crate) fn from_code(code: i32) -> Option<CddError> {
        use CddError::*;
        Some(match code {
            0 => DimensionTooLarge,
            1 => ImproperInputFormat,
            2 => NegativeMatrixSize,
            3 => EmptyVrepresentation,
            4 => EmptyHrepresentation,
            5 => EmptyRepresentation,
            6 => IFileNotFound,
            7 => OFileNotOpen,
            8 => NoLPObjective,
            9 => NoRealNumberSupport,
            10 => NotAvailForH,
            11 => NotAvailForV,
            12 => CannotHandleLinearity,
            13 => RowIndexOutOfRange,
            14 => ColIndexOutOfRange,
            15 => LPCycling,
            16 => NumericallyInconsistent,
            17 => return None,
            c => Unknown(c),
        })
    }
}

/// Errors from this crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolyError {
    /// Malformed input (dimensions, linearity indices, text format).
    InvalidInput(String),
    /// A string was not a rational.
    Parse(ParseRationalError),
    /// cddlib reported an error.
    Cdd {
        /// The operation that failed.
        op: &'static str,
        /// cddlib's error code.
        error: CddError,
    },
    /// cddlib returned something this crate did not expect (e.g. an allocation failure).
    Backend(String),
    /// The backend does not implement this operation.
    Unsupported {
        /// Backend name.
        backend: &'static str,
        /// Operation name.
        op: &'static str,
    },
}

impl fmt::Display for PolyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PolyError::InvalidInput(m) => write!(f, "invalid input: {m}"),
            PolyError::Parse(e) => write!(f, "{e}"),
            PolyError::Cdd { op, error } => write!(f, "cddlib error in {op}: {error:?}"),
            PolyError::Backend(m) => write!(f, "backend error: {m}"),
            PolyError::Unsupported { backend, op } => {
                write!(f, "backend {backend} does not support {op}")
            }
        }
    }
}

impl std::error::Error for PolyError {}

impl From<ParseRationalError> for PolyError {
    fn from(e: ParseRationalError) -> Self {
        PolyError::Parse(e)
    }
}
