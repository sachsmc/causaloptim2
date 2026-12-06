//! Plain-text rendering of a bound result (`causaloptim2 solve --format text`).

use std::fmt::Write as _;

use crate::ast::{Bound, BoundKind, BoundResult, Relation, SharpnessLabel};

fn display_name(b: &BoundResult) -> impl Fn(&str) -> String + '_ {
    move |s: &str| {
        b.observables.get(s).map_or_else(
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
    uppercase: bool,
) {
    let kw = match (bound.kind, uppercase) {
        (BoundKind::Max, true) => "MAX",
        (BoundKind::Min, true) => "MIN",
        (BoundKind::Max, false) => "max",
        (BoundKind::Min, false) => "min",
    };
    let _ = writeln!(out, "{title} = {kw} {{");
    let n = bound.terms.len();
    for (i, t) in bound.terms.iter().enumerate() {
        let _ = writeln!(
            out,
            "  {}{}",
            t.to_text(name),
            if i + 1 < n { "," } else { "" }
        );
    }
    let _ = writeln!(out, "}}");
}

/// The bound result as readable text (display-form observables, `MAX {`/`MIN {`).
pub fn render(b: &BoundResult) -> String {
    render_with(b, true)
}

/// [`render`] with the choice of `MAX`/`MIN` (`uppercase`) or `max`/`min`.
pub fn render_with(b: &BoundResult, uppercase: bool) -> String {
    let name = display_name(b);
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
    bound_text(&mut out, "Lower bound", &b.lower, &name, uppercase);
    let _ = writeln!(out);
    bound_text(&mut out, "Upper bound", &b.upper, &name, uppercase);
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Terms: {} lower, {} upper. Observables: {}.",
        b.lower.terms.len(),
        b.upper.terms.len(),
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
    out
}
