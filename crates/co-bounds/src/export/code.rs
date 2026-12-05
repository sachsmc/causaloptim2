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
use crate::ast::{Bound, BoundKind, BoundResult, ObservableConstraint, Relation};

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
];

/// Check a base name for generated functions: `[A-Za-z][A-Za-z0-9_]*`, at most 64 characters,
/// not ending in `__` (Stan), not starting with `p_` (observable identifiers) and not a
/// reserved word of a target language.
pub fn check_name(name: &str) -> Result<(), ExportError> {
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
    Ok(())
}

/// Number style of a language.
#[derive(Clone, Copy)]
enum Num {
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
fn expr(atoms: &[Atom<'_>], style: Num) -> String {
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

// ---------------------------------------------------------------------------------------------
// R

/// R source: `NAME_lower`, `NAME_upper`, `NAME_check` (vectorised; arguments recycled as in
/// `pmax`) and `NAME(data = NULL, ..., tol = 1e-10)` returning a data frame.
pub fn r(b: &BoundResult, name: &str) -> String {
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
    for c in &b.observable_constraints {
        let (e, rel) = constraint_test(c, Num::Plain);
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
    conv(&mut s);
    let _ = writeln!(s, "    ok = np.full(shape, True)");
    for c in &b.observable_constraints {
        let (e, rel) = constraint_test(c, Num::Plain);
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
    locals(&mut s, &constraint_symbols(&b.observable_constraints));
    let _ = writeln!(s, "  let ok = true;");
    for c in &b.observable_constraints {
        let (e, rel) = constraint_test(c, Num::Plain);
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
    for c in &b.observable_constraints {
        let (e, rel) = constraint_test(c, Num::Float);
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
    for c in &b.observable_constraints {
        let (e, rel) = constraint_test(c, Num::Float);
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
