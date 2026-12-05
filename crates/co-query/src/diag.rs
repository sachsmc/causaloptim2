//! Diagnostics with stable codes, byte spans and optional suggestions.
//!
//! Codes `Q101`–`Q121` (and the warnings `W106`, `W107`, `W112`) are defined in
//! `spec/query-language.md` §3. The syntax codes `Q001`–`Q006` are added by co-query (card
//! E1) and are documented in the same section.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::Span;

/// Stable diagnostic code. Serialises as its string form (`"Q101"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Code {
    /// `Q001` a character that cannot start any token (`!`, `_`, `[`, ...).
    UnexpectedChar,
    /// `Q002` an unclosed `(`/`{`, an unmatched `)`/`}`, or a mismatched pair.
    UnbalancedBracket,
    /// `Q003` a token that the grammar does not allow at this position.
    UnexpectedToken,
    /// `Q004` the input ends too early (dangling operator, missing level, ...).
    UnexpectedEnd,
    /// `Q005` a reserved word (`p`, `ATE`, `CDE`, `NDE`, `NIE`, `PNS`, `via`) used as a name.
    ReservedName,
    /// `Q006` an implementation limit: level too large for 32 bits, nesting deeper than
    /// [`MAX_DEPTH`](crate::MAX_DEPTH).
    LimitExceeded,
    /// `Q101` unknown variable name.
    UnknownVariable,
    /// `Q102` level out of range for the variable.
    LevelOutOfRange,
    /// `Q103` zero denominator in a rational literal.
    ZeroDenominator,
    /// `Q104` an argument names the term's own outcome (`Y(Y = 1)`).
    OwnOutcome,
    /// `Q105` conflicting duplicate arguments in one argument list (`M(X = 1, X = 0)`).
    ConflictingArguments,
    /// `W106` identical duplicate arguments (`M(X = 1, X = 1)`): merged.
    DuplicateArgument,
    /// `W107` an argument that is not an ancestor of the term's outcome (reported by E4).
    IneffectiveArgument,
    /// `Q108` a parameter used in a query.
    ParameterInQuery,
    /// `Q109` an undeclared parameter.
    UndeclaredParameter,
    /// `Q110` a strict relation `<`/`>` in a probability constraint.
    StrictRelation,
    /// `Q111` shorthand misuse (option not allowed, duplicate option, X = Y, mediator = X or Y).
    ShorthandMisuse,
    /// `W112` the same variable twice in one event list with different levels.
    ContradictoryEvents,
    /// `Q120` the query fails `OnlyR` (reported by E2/E4).
    NotOnlyR,
    /// `Q121` probability constraints not yet supported (reported by engines until X2).
    ProbConstraintUnsupported,
}

/// All codes, in code order.
pub const ALL_CODES: [Code; 20] = [
    Code::UnexpectedChar,
    Code::UnbalancedBracket,
    Code::UnexpectedToken,
    Code::UnexpectedEnd,
    Code::ReservedName,
    Code::LimitExceeded,
    Code::UnknownVariable,
    Code::LevelOutOfRange,
    Code::ZeroDenominator,
    Code::OwnOutcome,
    Code::ConflictingArguments,
    Code::DuplicateArgument,
    Code::IneffectiveArgument,
    Code::ParameterInQuery,
    Code::UndeclaredParameter,
    Code::StrictRelation,
    Code::ShorthandMisuse,
    Code::ContradictoryEvents,
    Code::NotOnlyR,
    Code::ProbConstraintUnsupported,
];

impl Code {
    /// The stable string form, e.g. `"Q101"`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Code::UnexpectedChar => "Q001",
            Code::UnbalancedBracket => "Q002",
            Code::UnexpectedToken => "Q003",
            Code::UnexpectedEnd => "Q004",
            Code::ReservedName => "Q005",
            Code::LimitExceeded => "Q006",
            Code::UnknownVariable => "Q101",
            Code::LevelOutOfRange => "Q102",
            Code::ZeroDenominator => "Q103",
            Code::OwnOutcome => "Q104",
            Code::ConflictingArguments => "Q105",
            Code::DuplicateArgument => "W106",
            Code::IneffectiveArgument => "W107",
            Code::ParameterInQuery => "Q108",
            Code::UndeclaredParameter => "Q109",
            Code::StrictRelation => "Q110",
            Code::ShorthandMisuse => "Q111",
            Code::ContradictoryEvents => "W112",
            Code::NotOnlyR => "Q120",
            Code::ProbConstraintUnsupported => "Q121",
        }
    }

    /// Parse the string form.
    pub fn parse(s: &str) -> Option<Code> {
        ALL_CODES.iter().copied().find(|c| c.as_str() == s)
    }

    /// The severity diagnostics with this code always have (`W` codes are warnings).
    pub const fn severity(self) -> Severity {
        match self {
            Code::DuplicateArgument | Code::IneffectiveArgument | Code::ContradictoryEvents => {
                Severity::Warning
            }
            _ => Severity::Error,
        }
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for Code {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Code {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Code::parse(&s)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown diagnostic code {s:?}")))
    }
}

/// Severity of a diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// The string cannot be used.
    Error,
    /// The string is used, possibly after a normalisation the user should know about.
    Warning,
    /// Informational.
    Info,
}

/// A text edit: replace `span` (bytes) by `text`. An empty span is an insertion.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    /// Byte range to replace.
    pub span: Span,
    /// Replacement text.
    pub text: String,
}

/// A suggested fix: a sentence for the user, and (when mechanical) the edit that applies it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggestion {
    /// One sentence, e.g. "Did you mean `Y`?".
    pub message: String,
    /// The edit for the editor's quick-fix action, if the fix is mechanical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<Edit>,
}

/// One diagnostic about a query or constraint string.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    /// Stable code.
    pub code: Code,
    /// Severity (always `code.severity()` for diagnostics created by this crate).
    pub severity: Severity,
    /// Full explanation in plain English.
    pub message: String,
    /// Byte span into the source string.
    pub span: Option<Span>,
    /// Optional suggested fix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<Suggestion>,
}

impl Diagnostic {
    /// A new diagnostic with the code's severity and no suggestion.
    pub fn new(code: Code, span: Span, message: impl Into<String>) -> Self {
        Diagnostic {
            code,
            severity: code.severity(),
            message: message.into(),
            span: Some(span),
            suggestion: None,
        }
    }

    /// Attach a suggestion without an edit.
    pub fn with_hint(mut self, message: impl Into<String>) -> Self {
        self.suggestion = Some(Suggestion {
            message: message.into(),
            edit: None,
        });
        self
    }

    /// Attach a suggestion with an edit.
    pub fn with_fix(
        mut self,
        message: impl Into<String>,
        span: Span,
        text: impl Into<String>,
    ) -> Self {
        self.suggestion = Some(Suggestion {
            message: message.into(),
            edit: Some(Edit {
                span,
                text: text.into(),
            }),
        });
        self
    }

    /// True for errors.
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// The diagnostic in the engine-API envelope shape (`spec/api.md`): `code`, `severity`,
    /// `message`, `span` in **UTF-16 code units** of `src`, `path` (a JSON pointer such as
    /// `/query` or `/constraints/0`), `fix` (the suggestion sentence), `theorem` (`null`),
    /// plus `edit` (UTF-16 span and text) when the suggestion is mechanical.
    pub fn to_api_json(&self, src: &str, path: Option<&str>) -> serde_json::Value {
        let span = self.span.map(|s| s.to_utf16(src));
        let mut v = serde_json::json!({
            "code": self.code.as_str(),
            "severity": self.severity,
            "message": self.message,
            "span": span,
            "path": path,
            "fix": self.suggestion.as_ref().map(|s| s.message.clone()),
            "theorem": serde_json::Value::Null,
        });
        if let Some(Suggestion { edit: Some(e), .. }) = &self.suggestion {
            v["edit"] = serde_json::json!({"span": e.span.to_utf16(src), "text": e.text});
        }
        v
    }

    /// A human-readable rendering with the offending source line and a caret underline.
    ///
    /// ```text
    /// error[Q101]: unknown variable `Yy`
    ///   | p{Yy(X = 1) = 1}
    ///   |   ^^
    ///   = help: Did you mean `Y`?
    /// ```
    pub fn render(&self, src: &str) -> String {
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        };
        let mut out = format!("{sev}[{}]: {}\n", self.code, self.message);
        if let Some(span) = self.span {
            let mut start = span.start.min(src.len());
            while !src.is_char_boundary(start) {
                start -= 1;
            }
            let mut end = span.end.clamp(start, src.len());
            while !src.is_char_boundary(end) {
                end -= 1;
            }
            let line_start = src[..start].rfind('\n').map_or(0, |i| i + 1);
            let line_end = src[start..].find('\n').map_or(src.len(), |i| start + i);
            let line = &src[line_start..line_end];
            let col = src[line_start..start].chars().count();
            let width = src[start..end.min(line_end).max(start)]
                .chars()
                .count()
                .max(1);
            out.push_str(&format!(
                "  | {line}\n  | {}{}\n",
                " ".repeat(col),
                "^".repeat(width)
            ));
        }
        if let Some(s) = &self.suggestion {
            out.push_str(&format!("  = help: {}\n", s.message));
        }
        out
    }
}

/// Sort diagnostics by position (diagnostics without a span last), keeping the emission
/// order for equal positions.
pub fn sort_diagnostics(diags: &mut [Diagnostic]) {
    diags.sort_by_key(|d| {
        d.span
            .map_or((usize::MAX, usize::MAX), |s| (s.start, s.end))
    });
}

/// Levenshtein distance (for "did you mean" suggestions).
pub(crate) fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let sub = prev[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            cur[j] = sub.min(prev[j] + 1).min(cur[j - 1] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// The closest candidate to `name` (case-insensitive equality, or edit distance at most 2
/// and less than the name's length), if any.
pub(crate) fn did_you_mean<'a>(
    name: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let mut best: Option<(usize, &'a str)> = None;
    for c in candidates {
        let d = if c.eq_ignore_ascii_case(name) {
            0
        } else {
            edit_distance(name, c)
        };
        if d <= 2
            && d < name.chars().count().max(c.chars().count())
            && best.is_none_or(|(bd, _)| d < bd)
        {
            best = Some((d, c));
        }
    }
    best.map(|(_, c)| c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_strings_round_trip() {
        for c in ALL_CODES {
            assert_eq!(Code::parse(c.as_str()), Some(c));
            let j = serde_json::to_string(&c).unwrap();
            assert_eq!(serde_json::from_str::<Code>(&j).unwrap(), c);
        }
        assert_eq!(Code::DuplicateArgument.severity(), Severity::Warning);
        assert_eq!(Code::UnknownVariable.severity(), Severity::Error);
    }

    #[test]
    fn suggestions() {
        assert_eq!(did_you_mean("Yy", ["X", "Y", "Z"]), Some("Y"));
        assert_eq!(did_you_mean("x", ["X", "Y"]), Some("X"));
        assert_eq!(did_you_mean("Q", ["X", "Y"]), None);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
    }

    #[test]
    fn api_json_uses_utf16() {
        let src = "Y(X = 1) ≥ Y(X = 2)";
        let d = Diagnostic::new(Code::LevelOutOfRange, Span::new(20, 21), "level");
        let v = d.to_api_json(src, Some("/constraints/0"));
        assert_eq!(v["span"]["start"], 18);
        assert_eq!(v["path"], "/constraints/0");
        assert!(d.render(src).contains("^"));
    }
}
