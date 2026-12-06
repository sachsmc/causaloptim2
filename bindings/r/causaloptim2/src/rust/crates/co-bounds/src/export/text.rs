//! Plain text: the readable report (lowercase `max {`/`min {`, or `MAX`/`MIN` with
//! `uppercase`), or the causaloptim 1.x bound strings (`style = "1x"`).

use super::{ExportOptions, TextStyle};
use crate::ast::{Bound, BoundKind, BoundResult};

/// The causaloptim 1.x parameter name of every observable (`p10_1` for `p[X=1,Y=0|Z=1]` when
/// the 1.x right variables are `(X, Y)` and the conditioning variables `(Z)`), or `None` when it
/// is not defined: the result has no `model_used.sides`, an observable's event (given)
/// variables are not exactly the right (left) side, or a level is ≥ 10.
///
/// 1.x orders the digits by the vertex order of its graph (`rightvars`, `condvars`), which a
/// bound result does not record: pass that variable order as `order` (variables not listed keep
/// the order of `model_used.sides`, after the listed ones). With an empty `order` the order of
/// `model_used.sides` is used.
pub fn name_1x(b: &BoundResult, order: &[String]) -> Option<Vec<(String, String)>> {
    let sides = b.model_used.as_ref()?.sides.as_ref()?;
    let arrange = |vs: &[String]| -> Vec<String> {
        let mut v: Vec<(usize, usize, String)> = vs
            .iter()
            .enumerate()
            .map(|(i, n)| {
                (
                    order.iter().position(|o| o == n).unwrap_or(usize::MAX),
                    i,
                    n.clone(),
                )
            })
            .collect();
        v.sort();
        v.into_iter().map(|(_, _, n)| n).collect()
    };
    let right = arrange(&sides.right);
    let left = arrange(&sides.left);
    let mut out = Vec::new();
    for (s, o) in &b.observables.0 {
        // The 1.x names `pXY_Z` cannot express an intervention (experimental arm).
        if !o.intervention.is_empty() {
            return None;
        }
        let mut ev: Vec<&String> = o.event.keys().collect();
        let mut gv: Vec<&String> = o.given.keys().collect();
        let mut r: Vec<&String> = right.iter().collect();
        let mut l: Vec<&String> = left.iter().collect();
        ev.sort();
        gv.sort();
        r.sort();
        l.sort();
        if ev != r || (!gv.is_empty() && gv != l) {
            return None;
        }
        let mut name = String::from("p");
        for v in &right {
            let lv = o.event[v];
            if lv >= 10 {
                return None;
            }
            name.push_str(&lv.to_string());
        }
        name.push('_');
        if !gv.is_empty() {
            for v in &left {
                let lv = o.given[v];
                if lv >= 10 {
                    return None;
                }
                name.push_str(&lv.to_string());
            }
        }
        out.push((s.clone(), name));
    }
    Some(out)
}

fn bound_1x(bound: &Bound, name: &dyn Fn(&str) -> String) -> String {
    let elements: Vec<String> = bound
        .terms
        .iter()
        .map(|t| format!("  {}", t.to_text(name)))
        .collect();
    let kw = match bound.kind {
        BoundKind::Max => "MAX",
        BoundKind::Min => "MIN",
    };
    format!("\n{kw} {{\n{}\n}}\n", elements.join(",\n"))
}

/// The text export.
pub fn render(b: &BoundResult, o: &ExportOptions) -> String {
    let mut result = match o.style {
        TextStyle::Report => crate::text::render_with(b, o.uppercase),
        TextStyle::Causaloptim1x => {
            let names = name_1x(b, &o.order);
            let name = |s: &str| -> String {
                names
                    .as_ref()
                    .and_then(|v| v.iter().find(|(k, _)| k == s).map(|(_, n)| n.clone()))
                    .unwrap_or_else(|| s.to_string())
            };
            format!("{}{}", bound_1x(&b.lower, &name), bound_1x(&b.upper, &name))
        }
    };
    if b.joint_domain.is_some() {
        result = result.replace(
            "Feasibility: see joint_domain in the JSON result; bounds require parameter values.\n",
            "Feasibility: bounds require parameter values.\n",
        );
        result.push_str("\nJoint feasibility and parameter ranges:\n");
        for line in super::joint_lines(b) {
            result.push_str(&format!("  {line}\n"));
        }
    }
    result
}
