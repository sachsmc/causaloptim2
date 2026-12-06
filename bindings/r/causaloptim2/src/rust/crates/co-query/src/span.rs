//! Source spans: half-open byte ranges into the parsed string.

use serde::{Deserialize, Serialize};

/// A half-open range `start..end` of **byte** offsets into the source string.
///
/// The engine API (`spec/api.md`, "Envelope") reports spans in UTF-16 code units for the
/// editor (CodeMirror positions); use [`Span::to_utf16`] or
/// [`Diagnostic::to_api_json`](crate::Diagnostic::to_api_json) for that.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct Span {
    /// First byte (inclusive).
    pub start: usize,
    /// One past the last byte (exclusive).
    pub end: usize,
}

impl Span {
    /// The span used for synthesised nodes (generated ASTs, tests).
    pub const DUMMY: Span = Span { start: 0, end: 0 };

    /// A new span.
    pub const fn new(start: usize, end: usize) -> Self {
        Span { start, end }
    }

    /// The smallest span covering both.
    pub fn join(self, other: Span) -> Span {
        Span::new(self.start.min(other.start), self.end.max(other.end))
    }

    /// Length in bytes.
    pub fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }

    /// True for an empty span.
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// The same range in UTF-16 code units of `src` (out-of-range or non-boundary offsets
    /// are clamped down to the previous character boundary).
    pub fn to_utf16(self, src: &str) -> Span {
        Span::new(byte_to_utf16(src, self.start), byte_to_utf16(src, self.end))
    }

    /// The text covered by the span (empty if the span does not fit `src`).
    pub fn slice(self, src: &str) -> &str {
        src.get(self.start..self.end).unwrap_or("")
    }
}

fn byte_to_utf16(src: &str, byte: usize) -> usize {
    let mut b = byte.min(src.len());
    while !src.is_char_boundary(b) {
        b -= 1;
    }
    src[..b].encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_conversion() {
        let s = "a ≥ b";
        // '≥' is 3 bytes, 1 UTF-16 unit.
        assert_eq!(Span::new(2, 5).to_utf16(s), Span::new(2, 3));
        assert_eq!(Span::new(6, 7).to_utf16(s), Span::new(4, 5));
        assert_eq!(Span::new(3, 100).to_utf16(s), Span::new(2, 5));
    }
}
