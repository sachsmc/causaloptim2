//! Diagnostics of the construction stage, and conversion of the co-query / co-model ones into
//! one shape (the engine API envelope of `spec/api.md` §12: code, severity, message, span,
//! path, fix).

use serde::Serialize;

pub use co_query::{Severity, Span};

/// Codes added by co-lp (card E4). `Q120` and `W107` are the co-query codes of
/// `spec/query-language.md` §3, which co-lp reports because they need the graph.
pub mod codes {
    /// `Q120`: a probability fails `OnlyR` for the partition (and the sides are fixed).
    pub const NOT_ONLY_R: &str = "Q120";
    /// `W107`: an argument that is not an ancestor of its term's outcome (dropped).
    pub const INEFFECTIVE_ARGUMENT: &str = "W107";
    /// `L201`: a response-type constraint depends on response functions of both sides.
    pub const CONSTRAINT_SPANS_SIDES: &str = "L201";
    /// `L202`: a response-type constraint couples several left-side variables.
    pub const CONSTRAINT_COUPLES_LEFT: &str = "L202";
    /// `L203`: the response-type restrictions remove every response type of a variable or of
    /// the right side.
    pub const EMPTY_MODEL: &str = "L203";
    /// `L204`: too many response functions or response types to enumerate.
    pub const TOO_LARGE: &str = "L204";
    /// `L205` (info): an observable is structurally zero under the model (its row of `P` is
    /// zero); it is dropped from `P`, as causaloptim 1.x does.
    pub const STRUCTURAL_ZERO: &str = "L205";
    /// `L206`: the exact `OnlyR` enumeration exceeds the work limit.
    pub const ONLY_R_LIMIT: &str = "L206";
    /// `L207` (info): the right side was enlarged because a probability failed `OnlyR` or a
    /// constraint involved left-side response functions (a valid relaxation, proposal §3.3).
    pub const RIGHT_SIDE_ENLARGED: &str = "L207";
    /// `L208`: the model has no query (the objective is empty).
    pub const NO_QUERY: &str = "L208";
    /// `L209`: an observed table omits a conditioning-side variable that is not a deterministic
    /// function of the other conditioning-side variables, so its cells pool several strata
    /// (with data-dependent weights `p{W_L}`, not a linear map of `p(W_R | W_L)`), and the
    /// sides are fixed.
    pub const TABLE_POOLS_STRATA: &str = "L209";
    /// `L210` (info): an observed table has no outcome-side variable; it only describes the
    /// conditioning side, carries no information about the bounds and is ignored.
    pub const TABLE_WITHOUT_OUTCOMES: &str = "L210";
}

/// One diagnostic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    /// Stable code (`Q…`, `W…`, `M…`, `L…`).
    pub code: String,
    /// Severity.
    pub severity: Severity,
    /// Full explanation in plain English.
    pub message: String,
    /// Byte span into the string at `path` (query or constraint strings only).
    pub span: Option<Span>,
    /// JSON pointer into the `.cobound` document (`/query`, `/constraints/0`, `/edges/2`).
    pub path: Option<String>,
    /// Suggested fix, one sentence.
    pub fix: Option<String>,
    /// Variables to highlight, sorted by name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
}

impl Diagnostic {
    /// A new diagnostic.
    pub fn new(code: &str, severity: Severity, message: impl Into<String>) -> Self {
        Diagnostic {
            code: code.to_string(),
            severity,
            message: message.into(),
            span: None,
            path: None,
            fix: None,
            nodes: Vec::new(),
        }
    }

    /// An error.
    pub fn error(code: &str, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Error, message)
    }

    /// Set the JSON pointer.
    pub fn at(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// Set the span.
    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    /// Set the fix.
    pub fn with_fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }

    /// Set the variables to highlight (sorted and deduplicated).
    pub fn with_nodes<I, S>(mut self, nodes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut v: Vec<String> = nodes.into_iter().map(Into::into).collect();
        v.sort();
        v.dedup();
        self.nodes = v;
        self
    }

    /// True for errors.
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// Convert a co-query diagnostic about the string at `path`.
    pub fn from_query(d: co_query::Diagnostic, path: &str) -> Self {
        Diagnostic {
            code: d.code.as_str().to_string(),
            severity: d.severity,
            message: d.message,
            span: d.span,
            path: Some(path.to_string()),
            fix: d.suggestion.map(|s| s.message),
            nodes: Vec::new(),
        }
    }

    /// Convert a co-model diagnostic.
    pub fn from_model(d: co_model::Diagnostic) -> Self {
        Diagnostic {
            code: d.code.to_string(),
            severity: match d.severity {
                co_model::Severity::Error => Severity::Error,
                co_model::Severity::Warning => Severity::Warning,
                co_model::Severity::Info => Severity::Info,
            },
            message: d.message,
            span: None,
            path: d.path,
            fix: d.fix,
            nodes: d.nodes,
        }
    }
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

/// Construction failed; the diagnostics say why (errors first, then any warnings collected
/// before the failure).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CompileError {
    /// All diagnostics (at least one error).
    pub diagnostics: Vec<Diagnostic>,
}

impl CompileError {
    /// The codes of all error diagnostics.
    pub fn error_codes(&self) -> Vec<&str> {
        self.diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| d.code.as_str())
            .collect()
    }
}

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let msgs: Vec<String> = self
            .diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(ToString::to_string)
            .collect();
        f.write_str(&msgs.join("; "))
    }
}

impl std::error::Error for CompileError {}
