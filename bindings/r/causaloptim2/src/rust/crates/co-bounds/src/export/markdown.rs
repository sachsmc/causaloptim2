//! Markdown: query, both bounds (numbered term lists with display-form observables, or LaTeX
//! math blocks with `math = true`), testable implications, the observable dictionary and the
//! provenance.

use std::fmt::Write as _;

use super::latex::{latex_term, MathNames};
use super::{constraint_text, header_lines, meaning, ExportOptions};
use crate::ast::{Bound, BoundKind, BoundResult, SharpnessLabel};

fn md_code(s: &str) -> String {
    if s.contains('`') {
        format!("`` {s} ``")
    } else {
        format!("`{s}`")
    }
}

fn display_name(b: &BoundResult) -> impl Fn(&str) -> String + '_ {
    move |s: &str| {
        b.observables.get(s).map_or_else(
            || s.to_string(),
            |o| o.display.clone().unwrap_or_else(|| o.display_form()),
        )
    }
}

fn bound_md(out: &mut String, b: &BoundResult, title: &str, bound: &Bound, o: &ExportOptions) {
    let (op, word) = match (bound.kind, o.uppercase) {
        (BoundKind::Max, false) => ("max", "maximum"),
        (BoundKind::Min, false) => ("min", "minimum"),
        (BoundKind::Max, true) => ("MAX", "maximum"),
        (BoundKind::Min, true) => ("MIN", "minimum"),
    };
    let n = bound.terms.len();
    let _ = writeln!(out, "## {title}\n");
    if o.math {
        let names = MathNames::new(b, o.notation);
        let terms: Vec<String> = bound
            .terms
            .iter()
            .map(|t| latex_term(b, t, &names, &o.prob))
            .collect();
        let op_tex = if o.uppercase {
            format!("\\operatorname{{{op}}}")
        } else {
            format!("\\{op}")
        };
        if n == 1 {
            let _ = writeln!(out, "$$\n{}\n$$\n", terms[0]);
        } else {
            let _ = writeln!(
                out,
                "$$\n{op_tex} \\left\\{{ \\begin{{array}}{{l}}\n  {}\n\\end{{array}} \\right\\}}\n$$\n",
                terms.join(", \\\\\n  ")
            );
        }
    } else {
        let name = display_name(b);
        if n == 1 {
            let _ = writeln!(out, "{}\n", md_code(&bound.terms[0].to_text(&name)));
        } else {
            let _ = writeln!(out, "The {word} (`{op}`) of {n} terms:\n");
            for (i, t) in bound.terms.iter().enumerate() {
                let _ = writeln!(out, "{}. {}", i + 1, md_code(&t.to_text(&name)));
            }
            out.push('\n');
        }
    }
}

/// The Markdown export.
pub fn render(b: &BoundResult, o: &ExportOptions) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Bounds on {}\n", md_code(&b.query));
    if let Some(e) = &b.query_expanded {
        if *e != b.query {
            let _ = writeln!(out, "Expanded query: {}\n", md_code(e));
        }
    }
    for c in &b.constraints {
        let _ = writeln!(out, "Constraint: {}\n", md_code(c));
    }
    bound_md(&mut out, b, "Lower bound", &b.lower, o);
    bound_md(&mut out, b, "Upper bound", &b.upper, o);
    if b.joint_domain.is_some() {
        out.push_str("## Joint feasibility and parameter ranges\n\n");
        for line in super::joint_lines(b) {
            let _ = writeln!(out, "- {}", md_code(&line));
        }
        out.push('\n');
    }
    let name = display_name(b);
    let _ = writeln!(out, "## Testable implications\n");
    if b.observable_constraints.is_empty() {
        let _ = writeln!(out, "None beyond the standard probability constraints.\n");
    } else {
        for c in &b.observable_constraints {
            let _ = writeln!(out, "- {}", md_code(&constraint_text(c, &name)));
        }
        out.push('\n');
    }
    let _ = writeln!(out, "## Observables\n");
    let _ = writeln!(out, "| display | identifier (code) | meaning |");
    let _ = writeln!(out, "|---|---|---|");
    for (s, ob) in &b.observables.0 {
        let _ = writeln!(
            out,
            "| {} | {} | {} |",
            md_code(&ob.display.clone().unwrap_or_else(|| ob.display_form())).replace('|', "\\|"),
            md_code(s),
            meaning(ob).replace('|', "\\|")
        );
    }
    out.push('\n');
    let label = match b.sharpness.label {
        SharpnessLabel::Sharp => "sharp",
        SharpnessLabel::ValidNotGuaranteedSharp => "valid, sharpness not guaranteed",
    };
    let _ = writeln!(out, "## Provenance\n");
    let _ = writeln!(out, "- Sharpness: {label}");
    for r in &b.sharpness.reasons {
        let _ = writeln!(out, "  - {}: {}", md_code(&r.code), r.message);
    }
    for l in header_lines(b)
        .iter()
        .skip(1)
        .filter(|l| l.starts_with("Provenance") || l.starts_with("Solved by"))
    {
        let _ = writeln!(out, "- {l}");
    }
    out
}
