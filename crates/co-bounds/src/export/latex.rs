//! LaTeX (amsmath): `cases` (1.x `latex_bounds` look) or `align*` layout, `P`/`Pr`, full or
//! compact subscript notation, lowercase `\max`/`\min` (or `MAX`/`MIN`), fragment or standalone
//! document.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::{
    given_part, header_lines, join_atoms, observable, term_atoms, Atom, ExportOptions, Layout,
    Notation,
};
use crate::ast::{Bound, BoundKind, BoundResult, Observable};

/// How every observable of a result is written in math, with an optional legend
/// (shared by LaTeX and MathML).
pub(crate) struct MathNames {
    /// Compact notation: the common event and given variables (if uniform).
    pub uniform: Option<(Vec<String>, Vec<String>)>,
    /// Digits are concatenated (all levels < 10).
    pub concat: bool,
    pub notation: Notation,
}

impl MathNames {
    pub fn new(b: &BoundResult, notation: Notation) -> MathNames {
        let keys = |o: &Observable| {
            (
                o.event.keys().cloned().collect::<Vec<_>>(),
                o.given.keys().cloned().collect::<Vec<_>>(),
            )
        };
        let mut it = b.observables.0.iter().map(|(_, o)| keys(o));
        let first = it.next();
        // Interventional observables (experimental arms) are always written with explicit
        // subscripts: the compact legend has no place for `do(...)`.
        let interventional = b
            .observables
            .0
            .iter()
            .any(|(_, o)| !o.intervention.is_empty());
        let uniform = match first {
            Some(f) if !interventional && it.all(|k| k == f) => Some(f),
            _ => None,
        };
        let concat = b.observables.0.iter().all(|(_, o)| {
            o.event
                .values()
                .chain(o.given.values())
                .chain(o.intervention.values())
                .all(|&l| l < 10)
        });
        MathNames {
            uniform,
            concat,
            notation,
        }
    }

    /// Placeholder of a variable in the legend: lowercase for single-letter names (when the
    /// lowercase letters are distinct), otherwise `v_{Name}`.
    pub fn placeholders(&self) -> BTreeMap<String, String> {
        let Some((ev, gv)) = &self.uniform else {
            return BTreeMap::new();
        };
        let all: Vec<&String> = ev.iter().chain(gv).collect();
        let single = all.iter().all(|n| n.len() == 1);
        let lower: std::collections::BTreeSet<String> =
            all.iter().map(|n| n.to_ascii_lowercase()).collect();
        let simple = single && lower.len() == all.len();
        all.into_iter()
            .map(|n| {
                let p = if simple {
                    n.to_ascii_lowercase()
                } else {
                    format!("v_{{{}}}", latex_var(n))
                };
                (n.clone(), p)
            })
            .collect()
    }
}

/// A variable name in LaTeX math: single letters as is, longer names upright-italic.
pub(crate) fn latex_var(n: &str) -> String {
    if n.chars().count() == 1 {
        n.to_string()
    } else {
        format!("\\mathit{{{n}}}")
    }
}

fn prob_symbol(prob: &str) -> String {
    match prob {
        "Pr" => "\\Pr".into(),
        "P" => "P".into(),
        other => other.into(),
    }
}

/// One observable in LaTeX.
pub(crate) fn latex_observable(o: &Observable, names: &MathNames, prob: &str) -> String {
    let items = |m: &BTreeMap<String, u32>| {
        m.iter()
            .map(|(n, l)| format!("{} = {l}", latex_var(n)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let wrap_do = |s: String| format!("\\mathrm{{do}}({s})");
    match names.notation {
        Notation::Full => match given_part(o, &items, &wrap_do, ", ") {
            None => format!("{}({})", prob_symbol(prob), items(&o.event)),
            Some(g) => format!("{}({} \\mid {g})", prob_symbol(prob), items(&o.event)),
        },
        Notation::Subscript => {
            if names.uniform.is_some() {
                let digits = |m: &BTreeMap<String, u32>| {
                    let v: Vec<String> = m.values().map(u32::to_string).collect();
                    v.join(if names.concat { "" } else { "," })
                };
                if o.given.is_empty() {
                    format!("p_{{{}}}", digits(&o.event))
                } else {
                    format!("p_{{{} \\mid {}}}", digits(&o.event), digits(&o.given))
                }
            } else {
                let it = |m: &BTreeMap<String, u32>| {
                    m.iter()
                        .map(|(n, l)| format!("{}={l}", latex_var(n)))
                        .collect::<Vec<_>>()
                        .join(",")
                };
                match given_part(o, &it, &wrap_do, ",") {
                    None => format!("p_{{{}}}", it(&o.event)),
                    Some(g) => format!("p_{{{} \\mid {g}}}", it(&o.event)),
                }
            }
        }
    }
}

/// The legend `p_{xy \mid z} = P(X = x, Y = y \mid Z = z)` of the compact notation.
fn legend(names: &MathNames, prob: &str) -> Option<String> {
    if names.notation != Notation::Subscript {
        return None;
    }
    let (ev, gv) = names.uniform.as_ref()?;
    let ph = names.placeholders();
    let sub = |vs: &[String]| {
        vs.iter()
            .map(|n| ph[n].clone())
            .collect::<Vec<_>>()
            .join(if names.concat { "" } else { "," })
    };
    let eq = |vs: &[String]| {
        vs.iter()
            .map(|n| format!("{} = {}", latex_var(n), ph[n]))
            .collect::<Vec<_>>()
            .join(", ")
    };
    Some(if gv.is_empty() {
        format!("p_{{{}}} = {}({})", sub(ev), prob_symbol(prob), eq(ev))
    } else {
        format!(
            "p_{{{} \\mid {}}} = {}({} \\mid {})",
            sub(ev),
            sub(gv),
            prob_symbol(prob),
            eq(ev),
            eq(gv)
        )
    })
}

fn latex_number(a: &Atom<'_>) -> String {
    let (n, d) = a.parts();
    if d == &num_bigint::BigInt::from(1) {
        n.to_string()
    } else {
        format!("\\frac{{{n}}}{{{d}}}")
    }
}

/// One affine term in LaTeX.
pub(crate) fn latex_term(
    b: &BoundResult,
    t: &crate::ast::Term,
    names: &MathNames,
    prob: &str,
) -> String {
    let piece = |a: &Atom<'_>| match a.sym {
        None => latex_number(a),
        Some(s) => {
            let o = if b.parameters.contains_key(s) {
                latex_var(s)
            } else {
                latex_observable(&observable(b, s), names, prob)
            };
            if a.unit() {
                o
            } else {
                format!("{}\\,{o}", latex_number(a))
            }
        }
    };
    join_atoms(&term_atoms(t), &piece, " + ", " - ", "-")
}

fn operator(kind: BoundKind, uppercase: bool) -> &'static str {
    match (kind, uppercase) {
        (BoundKind::Max, false) => "\\max",
        (BoundKind::Min, false) => "\\min",
        (BoundKind::Max, true) => "\\operatorname{MAX}",
        (BoundKind::Min, true) => "\\operatorname{MIN}",
    }
}

fn cases_bound(
    b: &BoundResult,
    label: &str,
    bound: &Bound,
    names: &MathNames,
    o: &ExportOptions,
) -> String {
    let terms: Vec<String> = bound
        .terms
        .iter()
        .map(|t| latex_term(b, t, names, &o.prob))
        .collect();
    if terms.len() == 1 {
        return format!("\\[\n{label} = {}\n\\]\n", terms[0]);
    }
    format!(
        "\\[\n{label} = {} \\left.\\begin{{cases}}\n  {}\n\\end{{cases}}\\right\\}}\n\\]\n",
        operator(bound.kind, o.uppercase),
        terms.join(", \\\\\n  ")
    )
}

fn align_bound(
    b: &BoundResult,
    label: &str,
    bound: &Bound,
    names: &MathNames,
    o: &ExportOptions,
) -> String {
    let terms: Vec<String> = bound
        .terms
        .iter()
        .map(|t| latex_term(b, t, names, &o.prob))
        .collect();
    if terms.len() == 1 {
        return format!("{label} = {{}} & {}", terms[0]);
    }
    let mut s = format!(
        "{label} = {} \\bigl\\{{ & {}",
        operator(bound.kind, o.uppercase),
        terms[0]
    );
    for t in &terms[1..] {
        let _ = write!(s, ", \\\\\n  & {t}");
    }
    s.push_str(" \\bigr\\}");
    s
}

/// Escape text for LaTeX text mode.
pub(crate) fn escape_text(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' | '}' | '#' | '$' | '%' | '&' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            '~' => out.push_str("\\textasciitilde{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            '<' => out.push_str("\\textless{}"),
            '>' => out.push_str("\\textgreater{}"),
            '|' => out.push_str("\\textbar{}"),
            c if c.is_whitespace() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// The LaTeX export.
pub fn render(b: &BoundResult, o: &ExportOptions) -> String {
    let names = MathNames::new(b, o.notation);
    let mut out = String::new();
    for l in header_lines(b) {
        let _ = writeln!(out, "% {l}");
    }
    let mut body = String::new();
    let (ll, ul) = ("\\text{Lower bound}", "\\text{Upper bound}");
    match o.env {
        Layout::Cases => {
            body.push_str(&cases_bound(b, ll, &b.lower, &names, o));
            body.push_str(&cases_bound(b, ul, &b.upper, &names, o));
        }
        Layout::Align => {
            let _ = writeln!(
                body,
                "\\begin{{align*}}\n{}, \\\\[1ex]\n{}\n\\end{{align*}}",
                align_bound(b, ll, &b.lower, &names, o),
                align_bound(b, ul, &b.upper, &names, o)
            );
        }
    }
    if let Some(l) = legend(&names, &o.prob) {
        let _ = writeln!(body, "where\n\\[\n{l}.\n\\]");
    }
    if b.joint_domain.is_some() {
        body.push_str("\\paragraph{Joint feasibility and parameter ranges.}\n");
        for line in super::joint_lines(b) {
            let _ = writeln!(body, "\\noindent\\texttt{{{}}}\\\\", escape_text(&line));
        }
    }
    if o.standalone {
        out.push_str(
            "\\documentclass{article}\n\\usepackage{amsmath}\n\\usepackage[landscape,margin=1.5cm]{geometry}\n\\allowdisplaybreaks\n\\begin{document}\n",
        );
        let _ = writeln!(
            out,
            "\\section*{{Bounds}}\n\\noindent Query: \\texttt{{{}}}\\\\",
            escape_text(&b.query)
        );
        for c in &b.constraints {
            let _ = writeln!(out, "Constraint: \\texttt{{{}}}\\\\", escape_text(c));
        }
        let _ = writeln!(
            out,
            "Model hash: \\texttt{{\\small {}}}\n",
            escape_text(&b.provenance.model_hash)
        );
        out.push_str(&body);
        out.push_str("\\end{document}\n");
    } else {
        out.push_str(&body);
    }
    out
}
