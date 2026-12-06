//! Code generation: R (vectorised over named arguments or data-frame columns), Python
//! (NumPy, broadcasting), JavaScript (objects, row arrays or column arrays), Stan (a
//! `functions` block over a `vector`) and Julia (scalar functions plus a broadcasting wrapper).
//!
//! Every file defines, for a base name `NAME` (default `bounds`):
//!
//! * `NAME_lower`, `NAME_upper`: the bounds, with the observables as arguments in identifier
//!   form (`p_X_1_Y_0__Z_1`, `spec/observable-naming.md`) in dictionary order (Stan: one
//!   `vector p` in that order);
//! * `NAME_check`: whether the testable implications (`observable_constraints`) hold, up to a
//!   tolerance `tol` (the standard probability constraints are not checked);
//! * `NAME`: a wrapper over a data frame / mapping / rows (Stan: `[lower, upper]'`);
//! * `NAME_observables` and `NAME_model_hash` (Stan: comments only).
//!
//! Coefficients are written as exact quotients of integers (`1/3`; `1.0/3.0` in Stan and
//! Julia), so the generated code is as accurate as `f64` arithmetic on the inputs allows.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use super::{
    constraint_atoms, dictionary_lines, header_lines, join_atoms, meaning, term_atoms, Atom,
    ExportError,
};
use crate::ast::{Bound, BoundKind, BoundResult, Observable, ObservableConstraint, Rat, Relation};

/// Reserved words of R, Python, JavaScript, Julia and Stan (plus `np`, the NumPy alias) that a
/// base name may not equal.
const RESERVED: &[&str] = &[
    // R
    "if",
    "else",
    "repeat",
    "while",
    "function",
    "for",
    "in",
    "next",
    "break",
    "TRUE",
    "FALSE",
    "NULL",
    "Inf",
    "NaN",
    "NA",
    "T",
    "F",
    // Python
    "False",
    "None",
    "True",
    "and",
    "as",
    "assert",
    "async",
    "await",
    "class",
    "continue",
    "def",
    "del",
    "elif",
    "except",
    "finally",
    "from",
    "global",
    "import",
    "is",
    "lambda",
    "nonlocal",
    "not",
    "or",
    "pass",
    "raise",
    "return",
    "try",
    "with",
    "yield",
    "np",
    // JavaScript
    "case",
    "catch",
    "const",
    "debugger",
    "default",
    "delete",
    "do",
    "enum",
    "export",
    "extends",
    "false",
    "implements",
    "instanceof",
    "interface",
    "let",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "typeof",
    "var",
    "void",
    "arguments",
    "eval",
    "undefined",
    "Infinity",
    // Julia
    "baremodule",
    "begin",
    "elseif",
    "end",
    "local",
    "macro",
    "module",
    "quote",
    "struct",
    "using",
    "abstract",
    "mutable",
    "primitive",
    "type",
    "where",
    "outer",
    // Stan
    "until",
    "then",
    "target",
    "functions",
    "model",
    "data",
    "parameters",
    "quantities",
    "transformed",
    "generated",
    "profile",
    "print",
    "reject",
    "fatal_error",
    "int",
    "real",
    "complex",
    "vector",
    "row_vector",
    "matrix",
    "array",
    "tuple",
    "void",
    "lower",
    "upper",
    "offset",
    "multiplier",
    "max",
    "min",
    "abs",
    "sum",
    "auto",
    "typedef",
    "extern",
    "jacobian",
    "ordered",
    "positive_ordered",
    "simplex",
    "unit_vector",
    "sum_to_zero_vector",
    "sum_to_zero_matrix",
    "cholesky_factor_corr",
    "cholesky_factor_cov",
    "corr_matrix",
    "cov_matrix",
    "complex_vector",
    "complex_row_vector",
    "complex_matrix",
    "column_stochastic_matrix",
    "row_stochastic_matrix",
    // R constants
    "NA_integer_",
    "NA_real_",
    "NA_complex_",
    "NA_character_",
    // Julia: every module defines `include(path)`; `function include(data; tol)` would replace it
    "include",
    // Used by average exports to detect unavailable conditional cells.
    "isnan",
];

/// Free identifiers (functions, types, globals) that the generated R, Python, JavaScript and
/// Julia code refers to without defining them. The base name `NAME` is a top-level function of
/// the generated file, so it may not equal one of them: it would mask the builtin (e.g. R `c`
/// or JavaScript `Math`). Kept complete by the unit test `free_identifiers_are_rejected`, which
/// scans the generated code of every language.
const BUILTINS: &[&str] = &[
    // R (dotted names such as `is.null` cannot be base names)
    "c",
    "list",
    "names",
    "setdiff",
    "length",
    "lengths",
    "stop",
    "paste",
    "rep_len",
    "pmax",
    "pmin",
    // Python
    "float",
    "KeyError",
    "ValueError",
    // JavaScript
    "Object",
    "Number",
    "Array",
    "ArrayBuffer",
    "Math",
    "TypeError",
    "RangeError",
    // Julia
    "haskey",
    "Symbol",
    "throw",
    "getproperty",
    "isa",
    "AbstractDict",
    "AbstractString",
    "Real",
    "isfinite",
    "ArgumentError",
];

/// Function names of the Stan Math library (`stanc --dump-stan-math-signatures`): stanc rejects a
/// user function that redeclares one or overloads it by return type only.
const STAN_MATH_FUNCTIONS: &str = include_str!("stan_math_functions.txt");

/// Suffixes that make stanc treat a function as a probability function (which must return
/// `real`) or reject the name.
const STAN_SUFFIXES: &[&str] = &[
    "_lpdf", "_lupdf", "_lpmf", "_lupmf", "_cdf", "_lcdf", "_lccdf",
];

fn stan_math_function(name: &str) -> bool {
    STAN_MATH_FUNCTIONS
        .lines()
        .filter(|l| !l.starts_with('#'))
        .any(|l| l.trim() == name)
}

/// Check a base name for the functions generated in `format`: `[A-Za-z][A-Za-z0-9_]*`, at most
/// 64 characters, not ending in `__` (Stan), not starting with `p_` (observable identifiers),
/// not a reserved word of any target language and not a builtin that the generated code of any
/// language calls (names are portable across the code formats). For Stan, additionally, none of
/// `NAME`, `NAME_lower`, `NAME_upper`, `NAME_check` may be a Stan Math library function and
/// `NAME` may not end in a probability-function suffix (`_lpdf`, `_cdf`, ...).
pub fn check_name(name: &str, format: super::Format) -> Result<(), ExportError> {
    let mut ch = name.chars();
    let ok = matches!(ch.next(), Some(c) if c.is_ascii_alphabetic())
        && ch.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && name.len() <= 64
        && !name.ends_with("__")
        && !name.starts_with("p_");
    if !ok {
        return Err(ExportError(format!(
            "invalid function name {name:?}: use [A-Za-z][A-Za-z0-9_]* (at most 64 characters, \
             not starting with \"p_\", not ending in \"__\")"
        )));
    }
    if RESERVED.contains(&name) {
        return Err(ExportError(format!(
            "invalid function name {name:?}: reserved in a target language"
        )));
    }
    if BUILTINS.contains(&name) {
        return Err(ExportError(format!(
            "invalid function name {name:?}: a builtin used by the generated code"
        )));
    }
    if format == super::Format::Stan {
        if let Some(s) = STAN_SUFFIXES.iter().find(|s| name.ends_with(**s)) {
            return Err(ExportError(format!(
                "invalid function name {name:?}: Stan reserves the suffix {s} for probability functions"
            )));
        }
        for suffix in ["", "_lower", "_upper", "_check"] {
            let f = format!("{name}{suffix}");
            if stan_math_function(&f) {
                return Err(ExportError(format!(
                    "invalid function name {name:?}: {f} is a Stan Math library function"
                )));
            }
        }
    }
    Ok(())
}

/// Number style of a language.
#[derive(Clone, Copy)]
pub(crate) enum Num {
    /// `2`, `1/3` (R, Python, JavaScript: integer literals are doubles or divide exactly).
    Plain,
    /// `2.0`, `1.0/3.0` (Stan, Julia: avoid integer division and big-integer literals).
    Float,
}

fn number(a: &Atom<'_>, style: Num) -> String {
    let (n, d) = a.parts();
    let one = num_bigint::BigInt::from(1);
    match style {
        Num::Plain if d == &one => n.to_string(),
        Num::Plain => format!("{n}/{d}"),
        Num::Float if d == &one => format!("{n}.0"),
        Num::Float => format!("{n}.0/{d}.0"),
    }
}

/// An affine expression in code (identifier symbols).
pub(crate) fn expr(atoms: &[Atom<'_>], style: Num) -> String {
    let piece = |a: &Atom<'_>| match a.sym {
        None => number(a, style),
        Some(s) if a.unit() => s.to_string(),
        Some(s) => format!("{}*{s}", number(a, style)),
    };
    join_atoms(atoms, &piece, " + ", " - ", "-")
}

fn bound_symbols(b: &Bound) -> BTreeSet<&str> {
    b.symbols().collect()
}

fn constraint_symbols(cs: &[ObservableConstraint]) -> BTreeSet<&str> {
    cs.iter()
        .flat_map(|c| c.coefficients.keys().map(String::as_str))
        .collect()
}

fn kind_words(b: &Bound) -> String {
    let n = b.terms.len();
    match b.kind {
        BoundKind::Max => format!("the maximum of {n} term{}", if n == 1 { "" } else { "s" }),
        BoundKind::Min => format!("the minimum of {n} term{}", if n == 1 { "" } else { "s" }),
    }
}

/// Header block: the result description and the observable dictionary, each line prefixed.
fn header(b: &BoundResult, prefix: &str, args_note: &str, fns: &str) -> String {
    let mut s = String::new();
    for l in header_lines(b) {
        let _ = writeln!(s, "{prefix}{l}");
    }
    let _ = writeln!(s, "{}", prefix.trim_end());
    let _ = writeln!(
        s,
        "{prefix}Observables ({args_note}; identifier = meaning [display form]):"
    );
    for l in dictionary_lines(b) {
        let _ = writeln!(s, "{prefix}  {l}");
    }
    let _ = writeln!(s, "{}", prefix.trim_end());
    if b.observable_constraints.is_empty() {
        let _ = writeln!(
            s,
            "{prefix}Testable implications: none beyond the standard probability constraints."
        );
    } else {
        let _ = writeln!(
            s,
            "{prefix}Testable implications (checked by the _check function):"
        );
        for c in &b.observable_constraints {
            let _ = writeln!(
                s,
                "{prefix}  {}",
                super::constraint_text(c, &|x| x.to_string())
            );
        }
    }
    let _ = writeln!(s, "{}", prefix.trim_end());
    let _ = writeln!(s, "{prefix}{fns}");
    s
}

fn obs(b: &BoundResult) -> Vec<&str> {
    b.observables.symbols().collect()
}

fn constraint_test(c: &ObservableConstraint, style: Num) -> (String, Relation) {
    (expr(&constraint_atoms(c), style), c.relation)
}

// Reuse the mature generators by lowering each parameter to a fresh, portable input
// identifier.  It is an input coordinate, not a probability; the mapping in the
// header is the public contract and avoids collisions with keywords and local names.
fn lower_parameters(b: &BoundResult) -> (BoundResult, Vec<(String, String)>) {
    let mut out = b.clone();
    out.joint_domain = None;
    let mut mapping = Vec::new();
    let mut index = 0usize;
    for name in b.parameters.keys() {
        let alias = loop {
            let candidate = format!("p_ExportParameter_{index}");
            index += 1;
            if b.observables.get(&candidate).is_none() {
                break candidate;
            }
        };
        let ob = Observable {
            event: [("ExportParameter".into(), (index - 1) as u32)]
                .into_iter()
                .collect(),
            given: Default::default(),
            intervention: Default::default(),
            display: Some(format!("parameter {name}")),
        };
        out.observables.0.push((alias.clone(), ob));
        mapping.push((name.clone(), alias));
    }
    for t in out.lower.terms.iter_mut().chain(&mut out.upper.terms) {
        for (name, value) in std::mem::take(&mut t.parameter_coefficients) {
            let alias = &mapping
                .iter()
                .find(|(n, _)| *n == name)
                .expect("declared parameter")
                .1;
            t.coefficients.insert(alias.clone(), value);
        }
    }
    out.observable_constraints.clear();
    for c in b.joint_domain.as_deref().unwrap_or_default() {
        let mut coefficients = c.coefficients.clone();
        for (name, value) in &c.parameter_coefficients {
            let alias = &mapping
                .iter()
                .find(|(n, _)| n == name)
                .expect("declared parameter")
                .1;
            coefficients.insert(alias.clone(), value.clone());
        }
        out.observable_constraints.push(ObservableConstraint {
            relation: c.relation,
            constant: c.constant.clone(),
            coefficients,
        });
    }
    for (name, alias) in &mapping {
        let range = &b.parameters[name];
        for (constant, coefficient) in [
            (-range.lower.0.clone(), crate::num::one()),
            (range.upper.0.clone(), -crate::num::one()),
        ] {
            out.observable_constraints.push(ObservableConstraint {
                relation: Relation::Ge,
                constant: Rat(constant),
                coefficients: [(alias.clone(), Rat(coefficient))].into_iter().collect(),
            });
        }
    }
    out.parameters.clear();
    (out, mapping)
}

fn parameterized(
    b: &BoundResult,
    name: &str,
    render: fn(&BoundResult, &str, bool) -> String,
    prefix: &str,
) -> String {
    let (lowered, mapping) = lower_parameters(b);
    let mut source = render(&lowered, name, true);
    // Replace the synthetic probability dictionary entry with its actual meaning.
    for (parameter, alias) in &mapping {
        let fake = format!("P(ExportParameter = {})", alias.rsplit('_').next().unwrap());
        source = source.replace(&fake, &format!("parameter {parameter}"));
    }
    source = source
        .replace(
            "The standard probability constraints (nonnegativity, sums to one) are not checked.",
            "The complete joint domain and declared parameter ranges are checked.",
        )
        .replace(
            "The standard probability constraints are not checked.",
            "The complete joint domain and declared parameter ranges are checked.",
        );
    let mut heading = format!("{prefix}Joint-domain checks and parameter ranges are enforced by {name}_check.\n{prefix}All coordinates must be finite numbers; tolerance must be finite and nonnegative.\n{prefix}Bounds are returned even for invalid inputs; check validity before using them.\n");
    for (parameter, alias) in &mapping {
        let range = &b.parameters[parameter];
        let _ = writeln!(
            heading,
            "{prefix}Parameter {parameter}: input {alias}, range [{}, {}]",
            range.lower, range.upper
        );
    }
    heading + &source
}

// ---------------------------------------------------------------------------------------------
// R

/// R source: `NAME_lower`, `NAME_upper`, `NAME_check` (vectorised; arguments recycled as in
/// `pmax`) and `NAME(data = NULL, ..., tol = 1e-10)` returning a data frame.
pub fn r(b: &BoundResult, name: &str) -> String {
    if b.joint_domain.is_some() {
        return parameterized(b, name, r_impl, "# ");
    }
    r_impl(b, name, false)
}
fn r_impl(b: &BoundResult, name: &str, validate: bool) -> String {
    let o = obs(b);
    let mut s = header(
        b,
        "# ",
        "function arguments",
        &format!(
            "Functions: {name}_lower(), {name}_upper(), {name}_check() and {name}(data, ...); all vectorised."
        ),
    );
    s.push('\n');
    let _ = writeln!(
        s,
        "{name}_observables <- c(\n{}\n)\n",
        o.iter()
            .map(|x| format!("  \"{x}\""))
            .collect::<Vec<_>>()
            .join(",\n")
    );
    let _ = writeln!(s, "{name}_model_hash <- \"{}\"\n", b.provenance.model_hash);
    let params = |s: &mut String| {
        for (sym, ob) in &b.observables.0 {
            let _ = writeln!(s, "#' @param {sym} {}", meaning(ob));
        }
    };
    let arglist = o
        .iter()
        .map(|x| format!("    {x}"))
        .collect::<Vec<_>>()
        .join(",\n");
    for (side, bound) in [("lower", &b.lower), ("upper", &b.upper)] {
        let f = if bound.kind == BoundKind::Max {
            "pmax"
        } else {
            "pmin"
        };
        let _ = writeln!(
            s,
            "#' {} bound: {}\n#'\n#' Vectorised: the arguments are numeric vectors, recycled as in `{f}()`.\n#'",
            if side == "lower" { "Lower" } else { "Upper" },
            kind_words(bound)
        );
        params(&mut s);
        let _ = writeln!(s, "#' @return A numeric vector.");
        let terms: Vec<String> = bound
            .terms
            .iter()
            .map(|t| format!("    {}", expr(&term_atoms(t), Num::Plain)))
            .collect();
        let _ = writeln!(
            s,
            "{name}_{side} <- function(\n{arglist}) {{\n  {f}(\n{}\n  )\n}}\n",
            terms.join(",\n")
        );
    }
    let _ = writeln!(
        s,
        "#' Testable implications: TRUE where every observable constraint holds (within `tol`)\n#'\n#' The standard probability constraints (nonnegativity, sums to one) are not checked.\n#'"
    );
    params(&mut s);
    let _ = writeln!(s, "#' @param tol Tolerance.\n#' @return A logical vector.");
    let _ = writeln!(
        s,
        "{name}_check <- function(\n{arglist},\n    tol = 1e-10) {{\n  ok <- TRUE"
    );
    if validate {
        let _ = writeln!(s, "  if (!is.numeric(tol) || length(tol) != 1L || !is.finite(tol) || tol < 0) stop(\"invalid tolerance\")");
        for x in &o {
            let _ = writeln!(s, "  if (!is.numeric({x}) || length({x}) == 0L) stop(\"invalid coordinate {x}\")\n  ok <- ok & is.finite({x})");
        }
    }
    for c in &b.observable_constraints {
        let (e, rel) = constraint_test(c, Num::Plain);
        if validate {
            let _ = writeln!(s, "  ok <- ok & is.finite({e})");
        }
        match rel {
            Relation::Ge => {
                let _ = writeln!(s, "  ok <- ok & ({e} >= -tol)");
            }
            Relation::Eq => {
                let _ = writeln!(s, "  ok <- ok & (abs({e}) <= tol)");
            }
        }
    }
    let _ = writeln!(s, "  ok\n}}\n");
    let _ = writeln!(
        s,
        "#' Bounds on data: the columns of a data frame (or list) and/or named arguments
#'
#' @param data A data frame or list with one column per observable, named in identifier form
#'   (`{name}_observables`); other columns are ignored. `NULL` to use `...` only.
#' @param ... Observables as named arguments (they take precedence over columns of `data`).
#' @param tol Tolerance of `{name}_check()`.
#' @return A data frame with columns `lower`, `upper` and `valid` (testable implications hold).
{name} <- function(data = NULL, ..., tol = 1e-10) {{
  args <- if (is.null(data)) list() else as.list(data)
  dots <- list(...)
  args[names(dots)] <- dots
  missing <- setdiff({name}_observables, names(args))
  if (length(missing) > 0L) {{
    stop(\"missing observables: \", paste(missing, collapse = \", \"))
  }}
  args <- args[{name}_observables]
  n <- max(lengths(args))
  data.frame(
    lower = rep_len(do.call({name}_lower, args), n),
    upper = rep_len(do.call({name}_upper, args), n),
    valid = rep_len(do.call({name}_check, c(args, list(tol = tol))), n)
  )
}}"
    );
    s
}

// ---------------------------------------------------------------------------------------------
// Python

fn py_doc_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace("\"\"\"", "\\\"\\\"\\\"")
}

/// Python source (NumPy): `NAME_lower`, `NAME_upper`, `NAME_check` broadcast their arguments;
/// `NAME(data=None, tol=1e-10, **observables)` reads a mapping (dict, pandas DataFrame, NumPy
/// structured array) by identifier.
pub fn python(b: &BoundResult, name: &str) -> String {
    if b.joint_domain.is_some() {
        return parameterized(b, name, python_impl, "# ");
    }
    python_impl(b, name, false)
}
fn python_impl(b: &BoundResult, name: &str, validate: bool) -> String {
    let o = obs(b);
    let hdr = header(
        b,
        "",
        "function arguments",
        &format!(
            "Functions: {name}_lower, {name}_upper, {name}_check and {name}; NumPy, vectorised by broadcasting."
        ),
    );
    let mut s = format!(
        "\"\"\"{}\"\"\"\n\nimport numpy as np\n\n",
        py_doc_escape(&hdr)
    );
    let _ = writeln!(
        s,
        "{name}_observables = (\n{}\n)\n{name}_model_hash = \"{}\"\n",
        o.iter()
            .map(|x| format!("    \"{x}\","))
            .collect::<Vec<_>>()
            .join("\n"),
        b.provenance.model_hash
    );
    let sig = o
        .iter()
        .map(|x| format!("    {x},"))
        .collect::<Vec<_>>()
        .join("\n");
    let conv = |s: &mut String| {
        for x in &o {
            let _ = writeln!(s, "    {x} = np.asarray({x}, dtype=float)");
        }
        let _ = writeln!(
            s,
            "    shape = np.broadcast_shapes(\n{}\n    )",
            o.iter()
                .map(|x| format!("        {x}.shape,"))
                .collect::<Vec<_>>()
                .join("\n")
        );
    };
    for (side, bound) in [("lower", &b.lower), ("upper", &b.upper)] {
        let (f, init) = if bound.kind == BoundKind::Max {
            ("np.maximum", "-np.inf")
        } else {
            ("np.minimum", "np.inf")
        };
        let _ = writeln!(
            s,
            "\ndef {name}_{side}(\n{sig}\n):\n    \"\"\"{} bound: {}.\n\n    The arguments are numbers or arrays (broadcast together); returns a float or an array.\n    \"\"\"",
            if side == "lower" { "Lower" } else { "Upper" },
            kind_words(bound)
        );
        conv(&mut s);
        let _ = writeln!(s, "    out = np.full(shape, {init})");
        for t in &bound.terms {
            let _ = writeln!(
                s,
                "    out = {f}(out, {})",
                expr(&term_atoms(t), Num::Plain)
            );
        }
        let _ = writeln!(s, "    return out[()]\n");
    }
    let _ = writeln!(
        s,
        "\ndef {name}_check(\n{sig}\n    tol=1e-10,\n):\n    \"\"\"True where every testable implication (observable constraint) holds within tol.\n\n    The standard probability constraints (nonnegativity, sums to one) are not checked.\n    \"\"\""
    );
    if validate {
        for x in &o {
            let _ = writeln!(s, "    if np.asarray({x}).dtype.kind not in 'iuf':\n        raise TypeError('coordinate {x} must be numeric')");
        }
    }
    conv(&mut s);
    let _ = writeln!(s, "    ok = np.full(shape, True)");
    if validate {
        let _ = writeln!(s, "    if not np.isscalar(tol) or not np.isfinite(tol) or tol < 0:\n        raise ValueError('invalid tolerance')");
        for x in &o {
            let _ = writeln!(s, "    ok = ok & np.isfinite({x})");
        }
    }
    for c in &b.observable_constraints {
        let (e, rel) = constraint_test(c, Num::Plain);
        if validate {
            let _ = writeln!(s, "    ok = ok & np.isfinite({e})");
        }
        match rel {
            Relation::Ge => {
                let _ = writeln!(s, "    ok = ok & ({e} >= -tol)");
            }
            Relation::Eq => {
                let _ = writeln!(s, "    ok = ok & (np.abs({e}) <= tol)");
            }
        }
    }
    let _ = writeln!(s, "    return ok[()]\n");
    let _ = writeln!(
        s,
        "
def {name}(data=None, tol=1e-10, **observables):
    \"\"\"Bounds on data: a mapping with one column per observable (identifier names) and/or
    keyword arguments (which take precedence).

    Returns a dict with keys \"lower\", \"upper\" and \"valid\" (testable implications hold).
    \"\"\"

    def column(k):
        if k in observables:
            return observables[k]
        if data is None:
            raise KeyError(\"missing observable \" + k)
        return data[k]

    args = [column(k) for k in {name}_observables]
    return {{
        \"lower\": {name}_lower(*args),
        \"upper\": {name}_upper(*args),
        \"valid\": {name}_check(*args, tol=tol),
    }}"
    );
    s
}

// ---------------------------------------------------------------------------------------------
// JavaScript

/// JavaScript source: `NAME_lower(p)`, `NAME_upper(p)`, `NAME_check(p, tol)` take an object of
/// observables by identifier; `NAME(data, tol)` also takes an array of such objects or an
/// object of column arrays. Exports through `module.exports` when available (CommonJS/Node);
/// otherwise the functions are globals.
pub fn js(b: &BoundResult, name: &str) -> String {
    if b.joint_domain.is_some() {
        return parameterized(b, name, js_impl, "// ");
    }
    js_impl(b, name, false)
}
fn js_impl(b: &BoundResult, name: &str, validate: bool) -> String {
    let o = obs(b);
    let mut s = header(
        b,
        "// ",
        "keys of the argument object",
        &format!(
            "Functions: {name}_lower(p), {name}_upper(p), {name}_check(p, tol) and {name}(data, tol)."
        ),
    );
    let _ = writeln!(s, "\n\"use strict\";\n");
    let _ = writeln!(
        s,
        "const {name}_observables = Object.freeze([\n{}\n]);\nconst {name}_model_hash = \"{}\";\n",
        o.iter()
            .map(|x| format!("  \"{x}\","))
            .collect::<Vec<_>>()
            .join("\n"),
        b.provenance.model_hash
    );
    let _ = writeln!(
        s,
        "function {name}_value(p, k) {{
  const v = p[k];
  if (typeof v !== \"number\") {{
    throw new TypeError(\"{name}: observable \" + k + \" must be a number, got \" + typeof v);
  }}
  return v;
}}
"
    );
    let locals = |s: &mut String, used: &BTreeSet<&str>| {
        for x in o.iter().filter(|x| used.contains(**x)) {
            let _ = writeln!(s, "  const {x} = {name}_value(p, \"{x}\");");
        }
    };
    for (side, bound) in [("lower", &b.lower), ("upper", &b.upper)] {
        let f = if bound.kind == BoundKind::Max {
            "Math.max"
        } else {
            "Math.min"
        };
        let _ = writeln!(
            s,
            "/**\n * {} bound: {}.\n * @param {{Object<string, number>}} p observables by identifier ({name}_observables)\n * @returns {{number}}\n */\nfunction {name}_{side}(p) {{",
            if side == "lower" { "Lower" } else { "Upper" },
            kind_words(bound)
        );
        locals(&mut s, &bound_symbols(bound));
        let terms: Vec<String> = bound
            .terms
            .iter()
            .map(|t| format!("    {}", expr(&term_atoms(t), Num::Plain)))
            .collect();
        let _ = writeln!(s, "  return {f}(\n{}\n  );\n}}\n", terms.join(",\n"));
    }
    let _ = writeln!(
        s,
        "/**\n * Testable implications: true if every observable constraint holds within tol.\n * The standard probability constraints (nonnegativity, sums to one) are not checked.\n * @param {{Object<string, number>}} p observables by identifier\n * @param {{number}} [tol=1e-10] tolerance\n * @returns {{boolean}}\n */\nfunction {name}_check(p, tol = 1e-10) {{"
    );
    if validate {
        let _ = writeln!(s, "  if (!Number.isFinite(tol) || tol < 0 || p == null || typeof p !== 'object') return false;\n  for (const k of {name}_observables) if (!Number.isFinite(p[k])) return false;");
    }
    locals(&mut s, &constraint_symbols(&b.observable_constraints));
    let _ = writeln!(s, "  let ok = true;");
    for c in &b.observable_constraints {
        let (e, rel) = constraint_test(c, Num::Plain);
        if validate {
            let _ = writeln!(s, "  ok = ok && Number.isFinite({e});");
        }
        match rel {
            Relation::Ge => {
                let _ = writeln!(s, "  ok = ok && ({e} >= -tol);");
            }
            Relation::Eq => {
                let _ = writeln!(s, "  ok = ok && (Math.abs({e}) <= tol);");
            }
        }
    }
    let _ = writeln!(s, "  return ok;\n}}\n");
    let _ = writeln!(
        s,
        "/**
 * Bounds on data.
 * @param {{Object|Object[]}} data an object of observables (numbers), an array of such objects
 *   (rows), or an object of equally long column arrays
 * @param {{number}} [tol=1e-10] tolerance of {name}_check
 * @returns {{Object}} {{lower, upper, valid}} (numbers or arrays), or an array of them for rows
 */
function {name}(data, tol = 1e-10) {{
  const one = (p) => ({{ lower: {name}_lower(p), upper: {name}_upper(p), valid: {name}_check(p, tol) }});
  if (Array.isArray(data)) {{
    return data.map(one);
  }}
  const isCol = (c) => Array.isArray(c) || ArrayBuffer.isView(c);
  const cols = {name}_observables.filter((k) => isCol(data[k]));
  if (cols.length === 0) {{
    return one(data);
  }}
  const n = data[cols[0]].length;
  for (const k of cols) {{
    if (data[k].length !== n) {{
      throw new RangeError(\"{name}: column \" + k + \" has length \" + data[k].length + \", expected \" + n);
    }}
  }}
  const out = {{ lower: new Array(n), upper: new Array(n), valid: new Array(n) }};
  for (let i = 0; i < n; i++) {{
    const p = {{}};
    for (const k of {name}_observables) {{
      p[k] = isCol(data[k]) ? data[k][i] : data[k];
    }}
    const r = one(p);
    out.lower[i] = r.lower;
    out.upper[i] = r.upper;
    out.valid[i] = r.valid;
  }}
  return out;
}}

if (typeof module !== \"undefined\" && module.exports) {{
  module.exports = {{ {name}, {name}_lower, {name}_upper, {name}_check, {name}_observables, {name}_model_hash }};
}}"
    );
    s
}

// ---------------------------------------------------------------------------------------------
// Stan

/// A Stan `functions` block: `real NAME_lower(vector p)`, `real NAME_upper(vector p)`,
/// `int NAME_check(vector p, real tol)` and `vector NAME(vector p)` (`[lower, upper]'`), where
/// `p` holds the observables in dictionary order.
pub fn stan(b: &BoundResult, name: &str) -> String {
    if b.joint_domain.is_some() {
        return parameterized(b, name, stan_impl, "// ");
    }
    stan_impl(b, name, false)
}
fn stan_impl(b: &BoundResult, name: &str, validate: bool) -> String {
    let o = obs(b);
    let k = o.len();
    let mut s = header(
        b,
        "// ",
        &format!("the vector argument p, length {k}, in this order"),
        &format!(
            "Functions: {name}_lower(p), {name}_upper(p), {name}_check(p, tol) and {name}(p) = [lower, upper]'."
        ),
    );
    let _ = writeln!(s, "//\n// Index of each observable in p:");
    for (i, x) in o.iter().enumerate() {
        let _ = writeln!(s, "//   p[{}] = {x}", i + 1);
    }
    let _ = writeln!(s, "functions {{");
    // the length check comes first, so a short `p` is rejected with a message rather than an
    // index error
    let locals = |s: &mut String, used: &BTreeSet<&str>, f: &str| {
        let _ = writeln!(
            s,
            "    if (num_elements(p) != {k}) {{\n      reject(\"{f}: p must have {k} elements; found \", num_elements(p));\n    }}"
        );
        for (i, x) in o.iter().enumerate().filter(|(_, x)| used.contains(**x)) {
            let _ = writeln!(s, "    real {x} = p[{}];", i + 1);
        }
    };
    for (side, bound) in [("lower", &b.lower), ("upper", &b.upper)] {
        let f = if bound.kind == BoundKind::Max {
            "max"
        } else {
            "min"
        };
        let _ = writeln!(
            s,
            "  /**\n   * {} bound: {}.\n   *\n   * @param p the observables (length {k}, in the order listed above)\n   * @return the {side} bound\n   */\n  real {name}_{side}(vector p) {{",
            if side == "lower" { "Lower" } else { "Upper" },
            kind_words(bound)
        );
        locals(&mut s, &bound_symbols(bound), &format!("{name}_{side}"));
        let terms: Vec<String> = bound
            .terms
            .iter()
            .map(|t| format!("      {}", expr(&term_atoms(t), Num::Float)))
            .collect();
        let _ = writeln!(
            s,
            "    return {f}({{\n{}\n    }});\n  }}\n",
            terms.join(",\n")
        );
    }
    let _ = writeln!(
        s,
        "  /**\n   * Testable implications: 1 if every observable constraint holds within tol, else 0.\n   * The standard probability constraints are not checked.\n   *\n   * @param p the observables (length {k}, in the order listed above)\n   * @param tol tolerance\n   * @return 1 or 0\n   */\n  int {name}_check(vector p, real tol) {{"
    );
    locals(
        &mut s,
        &constraint_symbols(&b.observable_constraints),
        &format!("{name}_check"),
    );
    let _ = writeln!(s, "    int ok = 1;");
    if validate && k > 0 {
        let _ = writeln!(
            s,
            "    for (i in 1:{k}) if (is_nan(p[i]) || is_inf(p[i])) return 0;"
        );
    }
    if validate {
        let _ = writeln!(
            s,
            "    if (is_nan(tol) || is_inf(tol) || tol < 0) return 0;"
        );
    }
    for c in &b.observable_constraints {
        let (e, rel) = constraint_test(c, Num::Float);
        if validate {
            let _ = writeln!(s, "    if (is_nan({e}) || is_inf({e})) return 0;");
        }
        match rel {
            Relation::Ge => {
                let _ = writeln!(s, "    if ({e} < -tol) {{\n      ok = 0;\n    }}");
            }
            Relation::Eq => {
                let _ = writeln!(s, "    if (abs({e}) > tol) {{\n      ok = 0;\n    }}");
            }
        }
    }
    let _ = writeln!(s, "    return ok;\n  }}\n");
    let _ = writeln!(
        s,
        "  /**\n   * Both bounds.\n   *\n   * @param p the observables (length {k}, in the order listed above)\n   * @return [lower, upper]'\n   */\n  vector {name}(vector p) {{\n    return [{name}_lower(p), {name}_upper(p)]';\n  }}\n}}"
    );
    s
}

// ---------------------------------------------------------------------------------------------
// Julia

/// Julia source: scalar `NAME_lower(p_…, …)`, `NAME_upper`, `NAME_check(…; tol)` (broadcast
/// them with `.`), and `NAME(data; tol)` which broadcasts over the columns of a `NamedTuple`,
/// a `Dict` (`String` or `Symbol` keys) or any table with `getproperty` columns (DataFrame).
pub fn julia(b: &BoundResult, name: &str) -> String {
    if b.joint_domain.is_some() {
        return parameterized(b, name, julia_impl, "# ");
    }
    julia_impl(b, name, false)
}
fn julia_impl(b: &BoundResult, name: &str, validate: bool) -> String {
    let o = obs(b);
    let mut s = header(
        b,
        "# ",
        "positional arguments, in this order",
        &format!(
            "Functions: {name}_lower, {name}_upper, {name}_check (scalar; broadcast with `.`) and {name}(data)."
        ),
    );
    let _ = writeln!(
        s,
        "\nconst {name}_observables = [\n{}\n]\nconst {name}_model_hash = \"{}\"\n",
        o.iter()
            .map(|x| format!("    \"{x}\","))
            .collect::<Vec<_>>()
            .join("\n"),
        b.provenance.model_hash
    );
    let sig = o.join(", ");
    let arglist = o
        .iter()
        .map(|x| format!("    {x},"))
        .collect::<Vec<_>>()
        .join("\n");
    for (side, bound) in [("lower", &b.lower), ("upper", &b.upper)] {
        let f = if bound.kind == BoundKind::Max {
            "max"
        } else {
            "min"
        };
        let _ = writeln!(
            s,
            "\"\"\"\n    {name}_{side}({sig})\n\n{} bound: {}. Scalar arguments; broadcast with `{name}_{side}.(...)` or use `{name}(data)`.\n\"\"\"\nfunction {name}_{side}(\n{arglist}\n)",
            if side == "lower" { "Lower" } else { "Upper" },
            kind_words(bound)
        );
        let terms: Vec<String> = bound
            .terms
            .iter()
            .map(|t| expr(&term_atoms(t), Num::Float))
            .collect();
        if terms.len() == 1 {
            let _ = writeln!(s, "    return float({})\nend\n", terms[0]);
        } else {
            let _ = writeln!(
                s,
                "    return {f}(\n{}\n    )\nend\n",
                terms
                    .iter()
                    .map(|t| format!("        {t},"))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        }
    }
    let _ = writeln!(
        s,
        "\"\"\"\n    {name}_check({sig}; tol = 1e-10)\n\nTestable implications: `true` if every observable constraint holds within `tol`.\nThe standard probability constraints (nonnegativity, sums to one) are not checked.\n\"\"\"\nfunction {name}_check(\n{arglist}\n    ;\n    tol = 1e-10,\n)\n    ok = true"
    );
    if validate {
        let _ = writeln!(s, "    (tol isa Real && isfinite(tol) && tol >= 0) || throw(ArgumentError(\"invalid tolerance\"))");
        for x in &o {
            let _ = writeln!(s, "    ({x} isa Real && isfinite({x})) || return false");
        }
    }
    for c in &b.observable_constraints {
        let (e, rel) = constraint_test(c, Num::Float);
        if validate {
            let _ = writeln!(s, "    ok &= isfinite({e})");
        }
        match rel {
            Relation::Ge => {
                let _ = writeln!(s, "    ok &= ({e}) >= -tol");
            }
            Relation::Eq => {
                let _ = writeln!(s, "    ok &= abs({e}) <= tol");
            }
        }
    }
    let _ = writeln!(s, "    return ok\nend\n");
    let _ = writeln!(
        s,
        "function {name}_column(data, k::AbstractString)
    if data isa AbstractDict
        haskey(data, k) && return data[k]
        haskey(data, Symbol(k)) && return data[Symbol(k)]
        throw(KeyError(k))
    end
    return getproperty(data, Symbol(k))
end

\"\"\"
    {name}(data; tol = 1e-10)

Bounds on data: `data` has one column (or number) per observable, named in identifier form
(`{name}_observables`): a `NamedTuple`, a `Dict` with `String` or `Symbol` keys, or a table with
`getproperty` columns. Returns a `NamedTuple` `(lower, upper, valid)`.
\"\"\"
function {name}(data; tol = 1e-10)
    cols = [{name}_column(data, k) for k in {name}_observables]
    return (
        lower = {name}_lower.(cols...),
        upper = {name}_upper.(cols...),
        valid = {name}_check.(cols...; tol = tol),
    )
end"
    );
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::BoundResult;

    #[derive(Clone, Copy, PartialEq)]
    enum Lang {
        R,
        Py,
        Js,
        Jl,
    }

    /// Identifiers of `src` outside comments and string literals, except those right after a
    /// `.` (attributes, methods, broadcasting) and numeric literals.
    fn identifiers(src: &str, lang: Lang) -> BTreeSet<String> {
        let b = src.as_bytes();
        let n = b.len();
        let find = |from: usize, pat: &[u8]| {
            (from..n)
                .find(|&j| b[j..].starts_with(pat))
                .unwrap_or_else(|| panic!("unterminated literal or comment at {from}"))
        };
        let line_comment: &[u8] = if lang == Lang::Js { b"//" } else { b"#" };
        let mut out = BTreeSet::new();
        let mut i = 0;
        while i < n {
            let rest = &b[i..];
            if rest.starts_with(line_comment) {
                i = (i..n).find(|&j| b[j] == b'\n').unwrap_or(n);
            } else if lang == Lang::Js && rest.starts_with(b"/*") {
                i = find(i + 2, b"*/") + 2;
            } else if lang != Lang::Js && lang != Lang::R && rest.starts_with(b"\"\"\"") {
                i = find(i + 3, b"\"\"\"") + 3;
            } else if b[i] == b'"' || b[i] == b'\'' {
                let quote = b[i];
                i += 1;
                while b[i] != quote {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
            } else if b[i].is_ascii_digit() {
                while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'.') {
                    i += 1;
                }
            } else if b[i].is_ascii_alphabetic() || b[i] == b'_' {
                let start = i;
                while i < n
                    && (b[i].is_ascii_alphanumeric()
                        || b[i] == b'_'
                        || (lang == Lang::R && b[i] == b'.'))
                {
                    i += 1;
                }
                if start == 0 || b[start - 1] != b'.' {
                    out.insert(src[start..i].to_string());
                }
            } else {
                i += 1;
            }
        }
        out
    }

    /// Keywords and the local variables / argument labels of the generated code (the local
    /// names are shown to be safe base names by `generated_code_with_awkward_names` in
    /// `tests/export.rs`, which runs code generated under each of them).
    fn known(lang: Lang) -> &'static [&'static str] {
        match lang {
            Lang::R => &[
                "function", "if", "NULL", "TRUE", "tol", "ok", "data", "args", "dots", "missing",
                "n", "collapse", "lower", "upper", "valid",
            ],
            Lang::Py => &[
                "import",
                "numpy",
                "as",
                "np",
                "def",
                "return",
                "None",
                "True",
                "if",
                "in",
                "for",
                "raise",
                "data",
                "tol",
                "observables",
                "column",
                "k",
                "args",
                "shape",
                "out",
                "ok",
                "dtype",
            ],
            Lang::Js => &[
                "use", "const", "function", "return", "let", "if", "throw", "new", "typeof", "for",
                "of", "true", "module", "p", "k", "v", "tol", "ok", "data", "one", "isCol", "c",
                "cols", "n", "i", "out", "r", "lower", "upper", "valid",
            ],
            Lang::Jl => &[
                "const", "function", "return", "end", "if", "true", "for", "in", "data", "k",
                "cols", "tol", "ok", "lower", "upper", "valid",
            ],
        }
    }

    fn results() -> Vec<BoundResult> {
        let mut v: Vec<BoundResult> = [
            include_str!("../../tests/data/export/iv_ate.bounds.json"),
            include_str!("../../tests/data/export/iv_monotone.bounds.json"),
            include_str!("../../tests/data/export/iv_y3_true.bounds.json"),
            include_str!("../../tests/data/export/med_nde.bounds.json"),
        ]
        .iter()
        .map(|s| BoundResult::from_json_str(s).unwrap())
        .collect();
        // an equality constraint, for the `abs` paths
        let mut eq = v[0].clone();
        eq.observable_constraints[0].relation = Relation::Eq;
        v.push(eq);
        v
    }

    /// Every free identifier of the generated R, Python, JavaScript and Julia code is a
    /// keyword, a known local, or rejected as a base name (`RESERVED`, `BUILTINS`), so no
    /// accepted base name can mask something the generated code calls.
    #[test]
    fn free_identifiers_are_rejected() {
        let name = "zzname";
        let rs = results();
        assert!(rs.iter().any(|b| b.lower.terms.len() == 1));
        assert!(rs.iter().any(|b| b.lower.terms.len() > 1));
        let mut seen = BTreeSet::new();
        for b in &rs {
            for (lang, src) in [
                (Lang::R, r(b, name)),
                (Lang::Py, python(b, name)),
                (Lang::Js, js(b, name)),
                (Lang::Jl, julia(b, name)),
                (Lang::R, r_impl(b, name, true)),
                (Lang::Py, python_impl(b, name, true)),
                (Lang::Js, js_impl(b, name, true)),
                (Lang::Jl, julia_impl(b, name, true)),
            ] {
                for id in identifiers(&src, lang) {
                    if id.starts_with(name) || id.starts_with("p_") || id.contains('.') {
                        continue;
                    }
                    if known(lang).contains(&id.as_str()) {
                        continue;
                    }
                    assert!(
                        RESERVED.contains(&id.as_str()) || BUILTINS.contains(&id.as_str()),
                        "free identifier {id:?} of the generated code is an accepted base name"
                    );
                    for f in [
                        super::super::Format::R,
                        super::super::Format::Python,
                        super::super::Format::Js,
                        super::super::Format::Stan,
                        super::super::Format::Julia,
                    ] {
                        assert!(check_name(&id, f).is_err(), "{id} {f}");
                    }
                    seen.insert(id);
                }
            }
        }
        // the list has no stale entries
        for b in BUILTINS {
            assert!(
                seen.contains(*b),
                "BUILTINS entry {b:?} is not used by the generated code"
            );
        }
    }

    #[test]
    fn stan_math_list_is_parsed() {
        let names: Vec<&str> = STAN_MATH_FUNCTIONS
            .lines()
            .filter(|l| !l.starts_with('#'))
            .collect();
        assert!(names.len() > 500);
        assert!(names
            .iter()
            .all(|l| l.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')));
        for f in ["mean", "exp", "num_elements", "normal_lpdf"] {
            assert!(stan_math_function(f), "{f}");
        }
        assert!(!stan_math_function("bounds"));
    }
}
