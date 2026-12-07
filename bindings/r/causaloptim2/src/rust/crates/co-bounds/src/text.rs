//! Plain-text rendering of a bound result (`causaloptim2 solve --format text`), including
//! covariate-averaged bounds (bound kind `average`).

use std::fmt::Write as _;

use crate::ast::{
    AnyBoundResult, Bound, BoundExpr, BoundKind, BoundResult, ObservableDict, Relation,
    SharpnessLabel,
};

fn display_name(d: &ObservableDict) -> impl Fn(&str) -> String + '_ {
    move |s: &str| {
        d.get(s).map_or_else(
            || s.to_string(),
            |o| o.display.clone().unwrap_or_else(|| o.display_form()),
        )
    }
}

fn bound_text(
    out: &mut String,
    title: &str,
    bound: &Bound,
    name: &dyn Fn(&str) -> String,
    indent: &str,
    uppercase: bool,
) {
    let kw = match (bound.kind, uppercase) {
        (BoundKind::Max, true) => "MAX",
        (BoundKind::Min, true) => "MIN",
        (BoundKind::Max, false) => "max",
        (BoundKind::Min, false) => "min",
    };
    let _ = writeln!(out, "{title}{kw} {{");
    let n = bound.terms.len();
    for (i, t) in bound.terms.iter().enumerate() {
        let _ = writeln!(
            out,
            "{indent}  {}{}",
            t.to_text(name),
            if i + 1 < n { "," } else { "" }
        );
    }
    let _ = writeln!(out, "{indent}}}");
}

/// `title` is written before the expression on its first line; nested lines are indented.
fn expr_text(
    out: &mut String,
    title: &str,
    e: &BoundExpr,
    name: &dyn Fn(&str) -> String,
    indent: &str,
    uppercase: bool,
) {
    match e {
        BoundExpr::Affine(b) => bound_text(out, title, b, name, indent, uppercase),
        BoundExpr::Average(a) => {
            let _ = writeln!(out, "{title}AVERAGE over {} {{", a.covariate);
            let inner = format!("{indent}  ");
            for (i, s) in a.strata.iter().enumerate() {
                let head = format!(
                    "{inner}{}{} * ",
                    if i == 0 { "" } else { "+ " },
                    name(&s.weight)
                );
                expr_text(out, &head, &s.bound, name, &inner, uppercase);
            }
            let _ = writeln!(out, "{indent}}}");
        }
    }
}

/// The bound result as readable text (display-form observables, `MAX {`/`MIN {`).
pub fn render(b: &BoundResult) -> String {
    render_with(b, true)
}

/// [`render`] with the choice of `MAX`/`MIN` (`uppercase`) or `max`/`min`.
pub fn render_with(b: &BoundResult, uppercase: bool) -> String {
    render_any_with(&b.to_any(), uppercase)
}

/// [`render`] for a result of any kind: averaged bounds print as
/// `AVERAGE over S { p[S=0] * MAX {…} + p[S=1] * MAX {…} }`.
pub fn render_any(b: &AnyBoundResult) -> String {
    render_any_with(b, true)
}

/// [`render_any`] with the choice of `MAX`/`MIN` or `max`/`min` in every stratum.
pub fn render_any_with(b: &AnyBoundResult, uppercase: bool) -> String {
    let name = display_name(&b.observables);
    let mut out = String::new();
    let _ = writeln!(out, "Query:    {}", b.query);
    if let Some(e) = &b.query_expanded {
        if *e != b.query {
            let _ = writeln!(out, "Expanded: {e}");
        }
    }
    for c in &b.constraints {
        let _ = writeln!(out, "Constraint: {c}");
    }
    let _ = writeln!(out);
    expr_text(&mut out, "Lower bound = ", &b.lower, &name, "", uppercase);
    let _ = writeln!(out);
    expr_text(&mut out, "Upper bound = ", &b.upper, &name, "", uppercase);
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Terms: {} lower, {} upper. Observables: {}.",
        b.lower.n_terms(),
        b.upper.n_terms(),
        b.observables.0.len()
    );
    if b.joint_domain.is_some() {
        let _ = writeln!(
            out,
            "Feasibility: see joint_domain in the JSON result; bounds require parameter values."
        );
    } else if b.observable_constraints.is_empty() {
        let _ = writeln!(
            out,
            "Observable constraints: none beyond the standard probability constraints."
        );
    } else {
        let _ = writeln!(out, "Observable constraints (testable implications):");
        for c in &b.observable_constraints {
            let t = crate::ast::Term {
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
            let _ = writeln!(out, "  {} {rel} 0", t.to_text(&name));
        }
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
    let _ = writeln!(out, "Sharpness: {label} ({})", codes.join(", "));
    if let Some(r) = &b.relaxation {
        let _ = writeln!(out, "Relaxation: {}", r.summary);
        if !r.enlarged_by.is_empty() {
            let _ = writeln!(
                out,
                "  outcome side enlarged by {}",
                r.enlarged_by.join(", ")
            );
        }
        for a in &r.added_confounding {
            let _ = writeln!(
                out,
                "  added confounding ({} side): {{{}}}",
                a.side,
                a.members.join(", ")
            );
        }
        for d in &r.dropped_assumptions {
            let _ = writeln!(out, "  assumption not used: {}", d.statement);
        }
        for n in &r.notes {
            let _ = writeln!(out, "  note [{}]: {}", n.code, n.message);
        }
    }
    if let Some(mu) = &b.model_used {
        if let Some(s) = &mu.sides {
            let _ = writeln!(
                out,
                "Sides: left {{{}}}, right {{{}}}",
                s.left.join(", "),
                s.right.join(", ")
            );
        }
        if let (Some(q), Some(p)) = (mu.n_response_types, mu.n_observables) {
            let _ = writeln!(
                out,
                "Size: {q} response types (after merging), {p} observables"
            );
        }
    }
    let _ = writeln!(out, "Model hash: {}", b.provenance.model_hash);
    let _ = writeln!(
        out,
        "Engine: {} {}{}",
        b.provenance.engine,
        b.provenance.engine_version,
        b.provenance
            .backend
            .as_deref()
            .map_or(String::new(), |x| format!(" ({x})"))
    );
    if let Some(n) = &b.provenance.note {
        let _ = writeln!(out, "Note: {n}");
    }
    out
}
