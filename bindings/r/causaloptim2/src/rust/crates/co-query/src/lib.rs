//! `co-query`: the causaloptim2 query and constraint language.
//!
//! * [`parse_query`] / [`parse_constraint`]: a hand-written recursive-descent parser for
//!   `spec/query-grammar.ebnf`, producing a typed AST with byte spans ([`ast`]), or syntax
//!   diagnostics (`Q001`–`Q006`, `Q103`).
//! * [`check_query`] / [`check_constraint`]: model-independent well-formedness
//!   (`Q005`, `Q104`, `Q105`, `W106`, `Q108`, `Q110`, `Q111`, `W112`).
//! * [`resolve_query`] / [`resolve_constraint`]: name and level resolution against a
//!   [`Vocabulary`] (`Q101`, `Q102`, `Q109`), producing the resolved AST with shorthands
//!   expanded and like terms combined ([`ResolvedQuery`], [`ResolvedConstraint`]).
//! * [`analyze_query`] / [`analyze_constraint`]: all of the above in one call, for the
//!   editor (`spec/api.md` `parse`).
//! * `Display` on every AST node: the canonical printer of `spec/query-language.md` §8,
//!   byte-identical to `spec/tools/ebnf.py`.
//!
//! Path completion (Rule P) and `OnlyR` need the graph and live in later cards (E4).
//!
//! ```
//! use co_query::{analyze_query, Vocabulary};
//! let vocab = Vocabulary::new([("Z", 2), ("X", 2), ("Y", 2)]);
//! let a = analyze_query("p{Y(X=1)=1}-p{Y(X=0)=1}", Some(&vocab));
//! assert_eq!(a.canonical.as_deref(), Some("p{Y(X = 1) = 1} - p{Y(X = 0) = 1}"));
//! assert!(a.is_ok());
//! let a = analyze_query("2*ATE(X -> Y; treat = 1)", Some(&vocab));
//! assert_eq!(a.resolved.unwrap().print(&vocab), "2*p{Y(X = 1) = 1} - 2*p{Y(X = 0) = 1}");
//! ```

pub mod ast;
mod check;
mod diag;
mod expand;
mod lexer;
mod parser;
mod print;
mod rational;
mod resolve;
mod span;

use serde::Serialize;

pub use ast::{
    CfArg, CfTerm, Constraint, Event, Factor, Group, Level, LinExpr, Name, OptionName, Prob,
    ProbConstraint, Query, Rel, RelOp, RtConstraint, RtRhs, SetArg, ShOption, Shorthand,
    ShorthandKind, Sign, Term, TermBody,
};
pub use check::{check_constraint, check_query};
pub(crate) use diag::did_you_mean;
pub use diag::{sort_diagnostics, Code, Diagnostic, Edit, Severity, Suggestion, ALL_CODES};
pub use parser::{
    parse_constraint_ast as parse_constraint, parse_query_ast as parse_query, MAX_DEPTH,
};
pub use rational::{NumberError, Rational};
pub use resolve::{
    resolve_constraint, resolve_query, LinearForm, ParamId, RArg, REvent, RLinTerm, RParamTerm,
    RProb, RRhs, RTerm, Resolved, ResolvedConstraint, ResolvedQuery, VarId, Variable, Vocabulary,
};
pub use span::Span;

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-query";

/// Everything the editor needs about one string (`spec/api.md` `parse`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Analysis<T, R> {
    /// Canonical printing (`print∘parse`), if the string parses.
    pub canonical: Option<String>,
    /// The typed AST, if the string parses.
    pub ast: Option<T>,
    /// The resolved AST, if a vocabulary was given and there are no errors.
    pub resolved: Option<R>,
    /// Syntax, well-formedness and (with a vocabulary) resolution diagnostics, by position.
    pub diagnostics: Vec<Diagnostic>,
}

impl<T, R> Analysis<T, R> {
    /// True if no diagnostic is an error.
    pub fn is_ok(&self) -> bool {
        !self.diagnostics.iter().any(Diagnostic::is_error)
    }
}

/// Parse, check and (with a vocabulary) resolve a query.
pub fn analyze_query(src: &str, vocab: Option<&Vocabulary>) -> Analysis<Query, ResolvedQuery> {
    match parse_query(src) {
        Err(diagnostics) => Analysis {
            canonical: None,
            ast: None,
            resolved: None,
            diagnostics,
        },
        Ok(q) => {
            let (resolved, diagnostics) = match vocab {
                Some(v) => {
                    let r = resolve_query(&q, v);
                    (r.resolved, r.diagnostics)
                }
                None => (None, check_query(&q)),
            };
            Analysis {
                canonical: Some(q.to_string()),
                ast: Some(q),
                resolved,
                diagnostics,
            }
        }
    }
}

/// Parse, check and (with a vocabulary) resolve a constraint.
pub fn analyze_constraint(
    src: &str,
    vocab: Option<&Vocabulary>,
) -> Analysis<Constraint, ResolvedConstraint> {
    match parse_constraint(src) {
        Err(diagnostics) => Analysis {
            canonical: None,
            ast: None,
            resolved: None,
            diagnostics,
        },
        Ok(c) => {
            let (resolved, diagnostics) = match vocab {
                Some(v) => {
                    let r = resolve_constraint(&c, v);
                    (r.resolved, r.diagnostics)
                }
                None => (None, check_constraint(&c)),
            };
            Analysis {
                canonical: Some(c.to_string()),
                ast: Some(c),
                resolved,
                diagnostics,
            }
        }
    }
}

/// Canonical form of a query string (`spec/query-language.md` §8), or its syntax errors.
pub fn canonicalize_query(src: &str) -> Result<String, Vec<Diagnostic>> {
    parse_query(src).map(|q| q.to_string())
}

/// Canonical form of a constraint string, or its syntax errors.
pub fn canonicalize_constraint(src: &str) -> Result<String, Vec<Diagnostic>> {
    parse_constraint(src).map(|c| c.to_string())
}

#[cfg(test)]
mod tests;
