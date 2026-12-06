//! Exporters (card B1, proposal §3.6, `spec/api.md` §8): a [`BoundResult`] as
//!
//! * **documents**: LaTeX ([`latex`]), MathML ([`mathml`]), Markdown ([`markdown`]), plain text
//!   ([`text`]; optionally the exact causaloptim 1.x `MAX {...}` bound strings) and the
//!   bound-result JSON itself;
//! * **code** ([`code`]): functions for R (vectorised over named arguments or data-frame
//!   columns), Python (NumPy), JavaScript, Stan (a `functions` block) and Julia.
//!
//! Everything is generated from the exact AST, never by re-parsing strings. Math formats use
//! the structured observable (`P(X = 1, Y = 0 | Z = 1)` or the compact `p_{10|1}`); code uses the
//! identifier form `p_X_1_Y_0__Z_1` (`spec/observable-naming.md`). Every generated file carries
//! the observable dictionary and the provenance (model hash) in its comments.
//!
//! ```
//! use co_bounds::export::{export, ExportOptions, Format};
//! # let json = include_str!("../../tests/data/export/iv_ate.bounds.json");
//! let b = co_bounds::BoundResult::from_json_str(json).unwrap();
//! let r = export(&b, Format::R, &ExportOptions::default()).unwrap();
//! assert!(r.text.contains("bounds_lower <- function("));
//! assert_eq!(r.filename, "bounds.R");
//! ```

mod average;
pub mod code;
pub mod latex;
pub mod markdown;
pub mod mathml;
pub mod text;

use std::fmt;
use std::str::FromStr;

use num_bigint::BigInt;
use num_traits::{One, Signed, Zero};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ast::{
    AnyBoundResult, BoundNode, BoundResult, Observable, ObservableConstraint, Relation,
    SharpnessLabel, Term,
};
use crate::num::Q;

/// An export format (`spec/api.md` §8 and the `export` request of §10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// LaTeX (amsmath): `cases` or `align*` layout.
    Latex,
    /// Presentation MathML.
    Mathml,
    /// Markdown.
    Markdown,
    /// Plain text (readable report, or the 1.x bound strings with `style = "1x"`).
    Text,
    /// The bound-result JSON (`spec/bound-result.schema.json`).
    Json,
    /// R functions (vectorised).
    R,
    /// Python functions (NumPy).
    Python,
    /// JavaScript functions.
    Js,
    /// A Stan `functions` block.
    Stan,
    /// Julia functions.
    Julia,
}

impl Format {
    /// Every format, in documentation order.
    pub const ALL: [Format; 10] = [
        Format::Latex,
        Format::Mathml,
        Format::Markdown,
        Format::Text,
        Format::Json,
        Format::R,
        Format::Python,
        Format::Js,
        Format::Stan,
        Format::Julia,
    ];

    /// The canonical name (`latex`, `mathml`, …).
    pub fn name(self) -> &'static str {
        match self {
            Format::Latex => "latex",
            Format::Mathml => "mathml",
            Format::Markdown => "markdown",
            Format::Text => "text",
            Format::Json => "json",
            Format::R => "r",
            Format::Python => "python",
            Format::Js => "js",
            Format::Stan => "stan",
            Format::Julia => "julia",
        }
    }

    /// File extension (without the dot).
    pub fn extension(self) -> &'static str {
        match self {
            Format::Latex => "tex",
            Format::Mathml => "html",
            Format::Markdown => "md",
            Format::Text => "txt",
            Format::Json => "json",
            Format::R => "R",
            Format::Python => "py",
            Format::Js => "js",
            Format::Stan => "stan",
            Format::Julia => "jl",
        }
    }

    /// MIME type of the output.
    pub fn mime(self) -> &'static str {
        match self {
            Format::Latex => "application/x-latex",
            Format::Mathml => "application/mathml+xml",
            Format::Markdown => "text/markdown",
            Format::Text => "text/plain",
            Format::Json => "application/json",
            Format::R => "text/x-r",
            Format::Python => "text/x-python",
            Format::Js => "text/javascript",
            Format::Stan => "text/x-stan",
            Format::Julia => "text/x-julia",
        }
    }

    /// True for the code-generation formats.
    pub fn is_code(self) -> bool {
        matches!(
            self,
            Format::R | Format::Python | Format::Js | Format::Stan | Format::Julia
        )
    }
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Format {
    type Err = ExportError;
    fn from_str(s: &str) -> Result<Format, ExportError> {
        Ok(match s.trim().to_ascii_lowercase().as_str() {
            "latex" | "tex" => Format::Latex,
            "mathml" => Format::Mathml,
            "markdown" | "md" => Format::Markdown,
            "text" | "txt" => Format::Text,
            "json" => Format::Json,
            "r" => Format::R,
            "python" | "py" | "numpy" => Format::Python,
            "js" | "javascript" => Format::Js,
            "stan" => Format::Stan,
            "julia" | "jl" => Format::Julia,
            other => {
                return Err(ExportError(format!(
                    "unknown export format {other:?} (expected one of {})",
                    Format::ALL.map(Format::name).join(", ")
                )))
            }
        })
    }
}

/// How observables are written in math formats (LaTeX, MathML, Markdown math).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Notation {
    /// `P(X = 1, Y = 0 | Z = 1)`.
    #[default]
    Full,
    /// `p_{10|1}` with a legend `p_{xy|z} = P(X = x, Y = y | Z = z)` when every observable has
    /// the same event and conditioning variables; otherwise `p_{X=1,Y=0|Z=1}`.
    Subscript,
}

/// Display layout of a max/min in LaTeX.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// `\max \left.\begin{cases} … \end{cases}\right\}` inside `\[ … \]` (as 1.x `latex_bounds`).
    #[default]
    Cases,
    /// One `align*` environment, one term per line.
    Align,
}

/// Plain-text style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextStyle {
    /// A readable report with display-form observables (`max {` … `}`).
    #[default]
    #[serde(rename = "report")]
    Report,
    /// The two bound strings exactly as causaloptim 1.x prints them (`\nMAX {\n  …,\n  …\n}\n`),
    /// with 1.x parameter names (`p10_1`) when they are defined (see [`text::name_1x`]); readable
    /// by 1.x `interpret_bounds()`.
    #[serde(rename = "1x")]
    Causaloptim1x,
}

/// Options of [`export`]. Every field has a default; unknown keys are rejected when read from
/// JSON ([`ExportOptions::from_json`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ExportOptions {
    /// Code: the base name of the generated functions (`NAME_lower`, `NAME_upper`,
    /// `NAME_check`, `NAME`). Default `bounds`.
    pub name: String,
    /// Math: the probability symbol, `P` (default) or `Pr` (written `\Pr` in LaTeX); any other
    /// string is used verbatim.
    pub prob: String,
    /// Math: observable notation.
    pub notation: Notation,
    /// LaTeX: layout (`cases` or `align`).
    pub env: Layout,
    /// LaTeX and MathML: a complete document (`\documentclass…`, or an HTML page) instead of a
    /// fragment.
    pub standalone: bool,
    /// Documents: `MAX`/`MIN` instead of the lowercase `max`/`min`.
    pub uppercase: bool,
    /// Text: `report` (default) or `1x`.
    pub style: TextStyle,
    /// Text, `1x` style: the variable order of the 1.x graph, which fixes the digit order of
    /// the 1.x parameter names (see [`text::name_1x`]). Empty: the order of `model_used.sides`.
    pub order: Vec<String>,
    /// Markdown: write the bounds as LaTeX math blocks (`$$ … $$`) instead of term lists.
    pub math: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions {
            name: "bounds".into(),
            prob: "P".into(),
            notation: Notation::Full,
            env: Layout::Cases,
            standalone: false,
            uppercase: false,
            style: TextStyle::Report,
            order: Vec::new(),
            math: false,
        }
    }
}

impl ExportOptions {
    /// Options from a JSON object (the `options` of the `export` request); `null` gives the
    /// defaults.
    pub fn from_json(v: &Value) -> Result<ExportOptions, ExportError> {
        if v.is_null() {
            return Ok(ExportOptions::default());
        }
        serde_json::from_value(v.clone()).map_err(|e| ExportError(format!("export options: {e}")))
    }
}

/// An export: the text, its MIME type and a suggested file name (the `export` response of
/// `spec/api.md` §10).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exported {
    /// The output.
    pub text: String,
    /// MIME type.
    pub mime: String,
    /// Suggested file name.
    pub filename: String,
}

/// Why an export failed (invalid options).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportError(pub String);

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ExportError {}

/// Export affine or covariate-averaged bounds. Affine results are identical to [`export`].
pub fn export_any(
    b: &AnyBoundResult,
    format: Format,
    opts: &ExportOptions,
) -> Result<Exported, ExportError> {
    if let Ok(affine) = b.clone().into_affine() {
        return export(&affine, format, opts);
    }
    if b.joint_domain.is_some()
        || !b.parameters.is_empty()
        || b.lower.node_has_parameters()
        || b.upper.node_has_parameters()
    {
        return Err(ExportError(
            "parameterized averaged bounds are not supported".into(),
        ));
    }
    if format == Format::Text && opts.style == TextStyle::Causaloptim1x {
        return Err(ExportError(
            "1x text style cannot represent averaged bounds; use --style report instead".into(),
        ));
    }
    if format.is_code() {
        code::check_name(&opts.name, format)?;
    }
    let text = average::render(b, format, opts)?;
    let base = if format.is_code() {
        opts.name.as_str()
    } else {
        "bounds"
    };
    Ok(Exported {
        text,
        mime: format.mime().into(),
        filename: format!("{base}.{}", format.extension()),
    })
}

/// Export a bound result in `format`.
pub fn export(
    b: &BoundResult,
    format: Format,
    opts: &ExportOptions,
) -> Result<Exported, ExportError> {
    if format == Format::Text
        && opts.style == TextStyle::Causaloptim1x
        && (b.joint_domain.is_some() || !b.parameters.is_empty())
    {
        return Err(ExportError(
            "text style 1x does not support parameterized results".into(),
        ));
    }
    let base = if format.is_code() {
        code::check_name(&opts.name, format)?;
        opts.name.clone()
    } else {
        "bounds".to_string()
    };
    let text = match format {
        Format::Latex => latex::render(b, opts),
        Format::Mathml => mathml::render(b, opts),
        Format::Markdown => markdown::render(b, opts),
        Format::Text => text::render(b, opts),
        Format::Json => b.to_json_pretty(),
        Format::R => code::r(b, &opts.name),
        Format::Python => code::python(b, &opts.name),
        Format::Js => code::js(b, &opts.name),
        Format::Stan => code::stan(b, &opts.name),
        Format::Julia => code::julia(b, &opts.name),
    };
    Ok(Exported {
        text,
        mime: format.mime().into(),
        filename: format!("{base}.{}", format.extension()),
    })
}

// ---------------------------------------------------------------------------------------------
// Shared helpers.

/// One summand of an affine term: sign, absolute coefficient and the symbol (`None` for the
/// constant).
pub(crate) struct Atom<'a> {
    pub neg: bool,
    /// Absolute value (positive).
    pub abs: Q,
    pub sym: Option<&'a str>,
}

impl Atom<'_> {
    /// Numerator and denominator of the absolute value.
    pub fn parts(&self) -> (&BigInt, &BigInt) {
        (self.abs.numer(), self.abs.denom())
    }

    /// True if the coefficient of a symbol is 1 (so it is not written).
    pub fn unit(&self) -> bool {
        self.abs.is_one()
    }
}

/// The summands of `constant + Σ c·symbol`: the constant first (if nonzero, or if there is
/// nothing else), then the coefficients in symbol order. Same order as [`Term::to_text`].
pub(crate) fn atoms<'a>(
    constant: &Q,
    coefficients: impl Iterator<Item = (&'a str, &'a Q)>,
) -> Vec<Atom<'a>> {
    let mut out = Vec::new();
    let coefs: Vec<(&str, &Q)> = coefficients.collect();
    if !constant.is_zero() || coefs.is_empty() {
        out.push(Atom {
            neg: constant.is_negative(),
            abs: constant.abs(),
            sym: None,
        });
    }
    for (s, c) in coefs {
        out.push(Atom {
            neg: c.is_negative(),
            abs: c.abs(),
            sym: Some(s),
        });
    }
    out
}

pub(crate) fn term_atoms(t: &Term) -> Vec<Atom<'_>> {
    atoms(
        &t.constant.0,
        t.coefficients
            .iter()
            .chain(&t.parameter_coefficients)
            .map(|(s, c)| (s.as_str(), &c.0)),
    )
}

/// Human-readable complete joint domain, also used in document exports.
pub(crate) fn joint_lines(b: &BoundResult) -> Vec<String> {
    let mut lines = Vec::new();
    for (name, range) in &b.parameters {
        lines.push(format!("{} <= {} <= {}", range.lower, name, range.upper));
    }
    if let Some(domain) = &b.joint_domain {
        for c in domain {
            let t = Term {
                constant: c.constant.clone(),
                coefficients: c.coefficients.clone(),
                parameter_coefficients: c.parameter_coefficients.clone(),
                label: None,
                active: None,
            };
            let relation = if c.relation == Relation::Ge {
                ">="
            } else {
                "=="
            };
            lines.push(format!("{} {relation} 0", t.to_text(&|s| s.to_string())));
        }
    }
    lines
}

pub(crate) fn constraint_atoms(c: &ObservableConstraint) -> Vec<Atom<'_>> {
    atoms(
        &c.constant.0,
        c.coefficients.iter().map(|(s, c)| (s.as_str(), &c.0)),
    )
}

/// Join summands rendered by `piece` (which gets the summand with its sign stripped) with
/// `plus`/`minus` infixes; a leading negative summand gets `lead_minus`.
pub(crate) fn join_atoms(
    atoms: &[Atom<'_>],
    piece: &dyn Fn(&Atom<'_>) -> String,
    plus: &str,
    minus: &str,
    lead_minus: &str,
) -> String {
    let mut out = String::new();
    for (i, a) in atoms.iter().enumerate() {
        if i == 0 {
            if a.neg {
                out.push_str(lead_minus);
            }
        } else {
            out.push_str(if a.neg { minus } else { plus });
        }
        out.push_str(&piece(a));
    }
    out
}

/// The observable for a symbol: from the dictionary, or parsed from the identifier form.
pub(crate) fn observable(b: &BoundResult, sym: &str) -> Observable {
    b.observables
        .get(sym)
        .cloned()
        .unwrap_or_else(|| parse_identifier(sym))
}

/// Best-effort parse of an identifier `p_X_1_Y_0__Z_1` or `p_Y_1__do_X_1` (only used for symbols
/// missing from the dictionary, which a validated bound result never has).
fn parse_identifier(sym: &str) -> Observable {
    let body = sym.strip_prefix("p_").unwrap_or(sym);
    // The intervention marker `__do_` is followed by a variable name (a letter); a given item
    // `do_<level>` after `__` is followed by a digit (`spec/observable-naming.md`).
    let do_at = body.match_indices("__do_").map(|(i, _)| i).find(|&i| {
        body[i + 5..]
            .chars()
            .next()
            .is_some_and(|c| !c.is_ascii_digit())
    });
    let (body, dv) = match do_at {
        Some(i) => (&body[..i], &body[i + 5..]),
        None => (body, ""),
    };
    let (ev, gv) = body.split_once("__").unwrap_or((body, ""));
    let items = |s: &str| {
        let toks: Vec<&str> = s.split('_').filter(|t| !t.is_empty()).collect();
        toks.chunks(2)
            .filter_map(|c| match c {
                [n, l] => l.parse().ok().map(|l| (n.to_string(), l)),
                _ => None,
            })
            .collect()
    };
    Observable {
        event: items(ev),
        given: items(gv),
        intervention: items(dv),
        display: None,
    }
}

/// The given part of an observable for math output: the given items, then the intervention
/// wrapped by `wrap_do` (e.g. `do(X = 1)`), joined by `sep`. `None` when both are empty.
pub(crate) fn given_part(
    o: &Observable,
    items: &dyn Fn(&std::collections::BTreeMap<String, u32>) -> String,
    wrap_do: &dyn Fn(String) -> String,
    sep: &str,
) -> Option<String> {
    let mut parts = Vec::new();
    if !o.given.is_empty() {
        parts.push(items(&o.given));
    }
    if !o.intervention.is_empty() {
        parts.push(wrap_do(items(&o.intervention)));
    }
    (!parts.is_empty()).then(|| parts.join(sep))
}

/// The plain meaning `P(X = 1, Y = 0 | Z = 1)` of an observable (used in code comments).
pub(crate) fn meaning(o: &Observable) -> String {
    let items = |m: &std::collections::BTreeMap<String, u32>| {
        m.iter()
            .map(|(n, l)| format!("{n} = {l}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match given_part(o, &items, &|s| format!("do({s})"), ", ") {
        None => format!("P({})", items(&o.event)),
        Some(g) => format!("P({} | {g})", items(&o.event)),
    }
}

/// Lines describing the result for file headers (no comment markers): what, query, constraints,
/// sharpness, provenance.
pub(crate) fn header_lines(b: &BoundResult) -> Vec<String> {
    let mut v = vec![format!(
        "Bounds exported by causaloptim2 {} from a bound result (schema {}).",
        env!("CARGO_PKG_VERSION"),
        b.schema_version
    )];
    v.push(format!("Query: {}", one_line(&b.query)));
    if let Some(e) = &b.query_expanded {
        if *e != b.query {
            v.push(format!("Query (expanded): {}", one_line(e)));
        }
    }
    for c in &b.constraints {
        v.push(format!("Constraint: {}", one_line(c)));
    }
    let label = match b.sharpness.label {
        SharpnessLabel::Sharp => "sharp",
        SharpnessLabel::ValidNotGuaranteedSharp => "valid, sharpness not guaranteed",
    };
    let codes: Vec<&str> = b
        .sharpness
        .reasons
        .iter()
        .map(|r| r.code.as_str())
        .collect();
    v.push(format!("Sharpness: {label} ({})", codes.join(", ")));
    v.push(format!(
        "Lower bound: max of {} term(s). Upper bound: min of {} term(s).",
        b.lower.terms.len(),
        b.upper.terms.len()
    ));
    v.push(format!(
        "Provenance: model hash {}",
        b.provenance.model_hash
    ));
    let mut eng = format!(
        "Solved by: {} {}",
        b.provenance.engine, b.provenance.engine_version
    );
    if let Some(x) = &b.provenance.backend {
        eng.push_str(&format!(" (backend {x})"));
    }
    if let Some(c) = &b.provenance.created {
        eng.push_str(&format!(", {c}"));
    }
    v.push(eng);
    v
}

/// Dictionary lines `symbol = P(...)   [display]` for file headers, in dictionary order.
pub(crate) fn dictionary_lines(b: &BoundResult) -> Vec<String> {
    let w = b.observables.symbols().map(str::len).max().unwrap_or(0);
    b.observables
        .0
        .iter()
        .map(|(s, o)| {
            format!(
                "{s:<w$}  {}   [{}]",
                meaning(o),
                o.display.clone().unwrap_or_else(|| o.display_form())
            )
        })
        .collect()
}

/// A short description of an observable constraint with identifier symbols, e.g.
/// `1 - p_X_0 - p_Y_1 >= 0`.
pub(crate) fn constraint_text(c: &ObservableConstraint, name: &dyn Fn(&str) -> String) -> String {
    let t = Term {
        constant: c.constant.clone(),
        coefficients: c.coefficients.clone(),
        parameter_coefficients: Default::default(),
        label: None,
        active: None,
    };
    let rel = match c.relation {
        Relation::Ge => ">=",
        Relation::Eq => "==",
    };
    format!("{} {rel} 0", t.to_text(name))
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_names_round_trip() {
        for f in Format::ALL {
            assert_eq!(f.name().parse::<Format>().unwrap(), f);
        }
        assert!("pdf".parse::<Format>().is_err());
    }

    #[test]
    fn options_from_json() {
        let o = ExportOptions::from_json(&serde_json::json!({
            "prob": "Pr", "env": "align", "notation": "subscript", "style": "1x", "name": "iv"
        }))
        .unwrap();
        assert_eq!(o.prob, "Pr");
        assert_eq!(o.env, Layout::Align);
        assert_eq!(o.notation, Notation::Subscript);
        assert_eq!(o.style, TextStyle::Causaloptim1x);
        assert_eq!(o.name, "iv");
        assert!(ExportOptions::from_json(&serde_json::json!({"colour": 1})).is_err());
        assert_eq!(
            ExportOptions::from_json(&Value::Null).unwrap(),
            ExportOptions::default()
        );
    }

    #[test]
    fn identifier_parse_fallback() {
        let o = parse_identifier("p_X_1_Y_0__Z_12");
        assert_eq!(o.symbol(), "p_X_1_Y_0__Z_12");
        let o = parse_identifier("p_Y_1__do_X_1");
        assert_eq!(o.event.len(), 1);
        assert!(o.given.is_empty());
        assert_eq!(o.intervention["X"], 1);
        assert_eq!(o.symbol(), "p_Y_1__do_X_1");
        assert_eq!(meaning(&o), "P(Y = 1 | do(X = 1))");
        // a given variable named `do` is not an intervention
        let o = parse_identifier("p_Y_1__do_0");
        assert_eq!(o.given["do"], 0);
        assert!(o.intervention.is_empty());
        let o = parse_identifier("p_Y_1__Z_0__do_X_1");
        assert_eq!(o.given["Z"], 0);
        assert_eq!(o.intervention["X"], 1);
        assert_eq!(o.symbol(), "p_Y_1__Z_0__do_X_1");
    }

    fn iv() -> BoundResult {
        BoundResult::from_json_str(include_str!("../../tests/data/export/iv_ate.bounds.json"))
            .unwrap()
    }

    #[test]
    fn function_names_are_checked() {
        let code = [
            Format::R,
            Format::Python,
            Format::Js,
            Format::Stan,
            Format::Julia,
        ];
        for ok in [
            "bounds", "iv_ate", "B2", "a_b_c_", "tol", "ok", "p", "one", "mean", "exp",
        ] {
            for f in code {
                if f == Format::Stan && (ok == "mean" || ok == "exp") {
                    continue;
                }
                code::check_name(ok, f).unwrap();
            }
        }
        for bad in [
            "", "1x", "_a", "a-b", "a__", "p_X_0", "function", "np", "real", "max", "c", "list",
            "Math", "float", "Symbol", "include", "NA_real_", "typedef", "simplex",
        ] {
            for f in code {
                assert!(code::check_name(bad, f).is_err(), "{bad} {f}");
            }
        }
        // Stan only: Stan Math library functions and probability suffixes
        for bad in [
            "mean",
            "exp",
            "log",
            "inv",
            "minus",
            "transpose",
            "foo_lpdf",
            "foo_cdf",
        ] {
            assert!(code::check_name(bad, Format::Stan).is_err(), "{bad}");
            code::check_name(bad, Format::R).unwrap();
        }
        let b = iv();
        let o = ExportOptions {
            name: "for".into(),
            ..ExportOptions::default()
        };
        assert!(export(&b, Format::Python, &o).is_err());
        // documents ignore the name
        assert_eq!(
            export(&b, Format::Latex, &o).unwrap().filename,
            "bounds.tex"
        );
    }

    #[test]
    fn latex_notations() {
        let b = iv();
        let full = export(&b, Format::Latex, &ExportOptions::default())
            .unwrap()
            .text;
        assert!(full.contains("P(X = 0, Y = 0 \\mid Z = 0)"));
        assert!(full.contains("\\text{Lower bound} = \\max \\left.\\begin{cases}"));
        assert!(full.contains("2\\,P(X = 0, Y = 1 \\mid Z = 0)"));
        assert!(!full.contains("where"));
        let up = ExportOptions {
            uppercase: true,
            ..ExportOptions::default()
        };
        assert!(export(&b, Format::Latex, &up)
            .unwrap()
            .text
            .contains("\\operatorname{MAX}"));
        // a non-uniform dictionary and a two-digit level: explicit subscripts, no legend
        let mut odd = b.clone();
        let o = Observable {
            event: [("W1".to_string(), 12)].into_iter().collect(),
            given: Default::default(),
            intervention: Default::default(),
            display: None,
        };
        odd.observables.0.push((o.symbol(), o.clone()));
        odd.lower.terms[0].coefficients.insert(
            o.symbol(),
            crate::ast::Rat(crate::num::Q::new(1.into(), 3.into())),
        );
        let sub = ExportOptions {
            notation: Notation::Subscript,
            ..ExportOptions::default()
        };
        let t = export(&odd, Format::Latex, &sub).unwrap().text;
        assert!(t.contains("\\frac{1}{3}\\,p_{\\mathit{W1}=12}"), "{t}");
        assert!(t.contains("p_{X=0,Y=0 \\mid Z=0}"));
        assert!(!t.contains("where"));
        let m = export(&odd, Format::Mathml, &sub).unwrap().text;
        assert!(m.contains("<mfrac><mn>1</mn><mn>3</mn></mfrac>"));
        assert!(m.contains("<mi mathvariant=\"italic\">W1</mi><mo>=</mo><mn>12</mn>"));
    }

    #[test]
    fn markdown_and_text() {
        let b = iv();
        let md = export(&b, Format::Markdown, &ExportOptions::default())
            .unwrap()
            .text;
        assert!(md.starts_with("# Bounds on `p{Y(X = 1) = 1} - p{Y(X = 0) = 1}`"));
        assert!(
            md.contains("| `p[X=0,Y=0\\|Z=0]` | `p_X_0_Y_0__Z_0` | P(X = 0, Y = 0 \\| Z = 0) |")
        );
        assert!(md.contains("The maximum (`max`) of 8 terms:"));
        let t = export(&b, Format::Text, &ExportOptions::default())
            .unwrap()
            .text;
        assert!(t.contains("Lower bound = max {"));
        // the CLI's solve --format text keeps MAX
        assert!(crate::text::render(&b).contains("Lower bound = MAX {"));
    }
}
