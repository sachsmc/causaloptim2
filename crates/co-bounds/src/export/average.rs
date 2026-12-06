//! Export of recursive weighted bound expressions.
use super::{code, latex, mathml, observable, term_atoms, ExportError, ExportOptions, Format};
use crate::ast::{AnyBoundResult, Bound, BoundExpr, BoundKind, BoundResult, Rat, Term};

fn expression(e: &BoundExpr, b: &BoundResult, f: Format, o: &ExportOptions) -> String {
    let names = latex::MathNames::new(b, o.notation);
    match e {
        BoundExpr::Affine(a) => {
            let terms: Vec<String> = a
                .terms
                .iter()
                .map(|t| match f {
                    Format::Latex => latex::latex_term(b, t, &names, &o.prob),
                    Format::Mathml => mathml::term_ml(b, t, &names, &o.prob),
                    Format::Text if o.style == super::TextStyle::Causaloptim1x => {
                        let names = super::text::name_1x(b, &o.order);
                        t.to_text(&|s| {
                            names
                                .as_ref()
                                .and_then(|v| {
                                    v.iter().find(|(k, _)| k == s).map(|(_, n)| n.clone())
                                })
                                .unwrap_or_else(|| s.to_string())
                        })
                    }
                    Format::Text | Format::Markdown => {
                        t.to_text(&|s| observable(b, s).display_form())
                    }
                    _ => code::expr(
                        &term_atoms(t),
                        if matches!(f, Format::Stan | Format::Julia) {
                            code::Num::Float
                        } else {
                            code::Num::Plain
                        },
                    ),
                })
                .collect();
            let max = a.kind == BoundKind::Max;
            if terms.len() == 1 {
                return terms[0].clone();
            }
            match f {
                Format::Latex => format!(
                    "{}\\left\\{{{}\\right\\}}",
                    match (max, o.uppercase) {
                        (true, false) => "\\max",
                        (false, false) => "\\min",
                        (true, true) => "\\operatorname{MAX}",
                        (false, true) => "\\operatorname{MIN}",
                    },
                    terms.join(", ")
                ),
                Format::Mathml => format!(
                    "<mrow><mi>{}</mi><mo>(</mo>{}<mo>)</mo></mrow>",
                    match (max, o.uppercase) {
                        (true, false) => "max",
                        (false, false) => "min",
                        (true, true) => "MAX",
                        (false, true) => "MIN",
                    },
                    terms.join("<mo>,</mo>")
                ),
                Format::Text if o.style == super::TextStyle::Causaloptim1x => format!(
                    "{} {{{}}}",
                    if max { "MAX" } else { "MIN" },
                    terms.join(", ")
                ),
                Format::Text | Format::Markdown => format!(
                    "{} {{{}}}",
                    match (max, o.uppercase) {
                        (true, false) => "max",
                        (false, false) => "min",
                        (true, true) => "MAX",
                        (false, true) => "MIN",
                    },
                    terms.join(", ")
                ),
                Format::R => format!(
                    "{}({})",
                    if max { "pmax" } else { "pmin" },
                    terms.join(", ")
                ),
                Format::Python => terms.iter().skip(1).fold(terms[0].clone(), |acc, t| {
                    format!("np.{}({acc}, {t})", if max { "maximum" } else { "minimum" })
                }),
                Format::Js => format!(
                    "Math.{}({})",
                    if max { "max" } else { "min" },
                    terms.join(", ")
                ),
                Format::Stan => format!(
                    "{}({{{}}})",
                    if max { "max" } else { "min" },
                    terms.join(", ")
                ),
                Format::Julia => {
                    format!("{}({})", if max { "max" } else { "min" }, terms.join(", "))
                }
                Format::Json => unreachable!(),
            }
        }
        BoundExpr::Average(a) => {
            let parts: Vec<_> = a
                .strata
                .iter()
                .map(|s| {
                    let v = expression(&s.bound, b, f, o);
                    let w = &s.weight;
                    match f {
                        Format::Latex => format!(
                            "{}\\,\\left({v}\\right)",
                            latex::latex_observable(&observable(b, w), &names, &o.prob)
                        ),
                        Format::Mathml => format!(
                            "<mrow>{}<mo>&#x2062;</mo><mo>(</mo>{v}<mo>)</mo></mrow>",
                            mathml::observable_ml(&observable(b, w), &names, &o.prob)
                        ),
                        Format::Text if o.style == super::TextStyle::Causaloptim1x => {
                            let names = super::text::name_1x(b, &o.order);
                            let name = names
                                .as_ref()
                                .and_then(|v| {
                                    v.iter().find(|(k, _)| k == w).map(|(_, n)| n.as_str())
                                })
                                .unwrap_or(w);
                            format!("{name} * ({v})")
                        }
                        Format::Text | Format::Markdown => {
                            format!("{} * ({v})", observable(b, w).display_form())
                        }
                        Format::R => format!("ifelse({w} == 0, 0, {w} * ({v}))"),
                        Format::Python => format!("np.where({w} == 0, 0, {w} * ({v}))"),
                        Format::Js | Format::Stan | Format::Julia => {
                            format!("({w} == 0 ? 0 : {w} * ({v}))")
                        }
                        Format::Json => unreachable!(),
                    }
                })
                .collect();
            if f == Format::Mathml {
                format!("<mrow>{}</mrow>", parts.join("<mo>+</mo>"))
            } else {
                parts.join(" + ")
            }
        }
    }
}

/// Render using the existing format wrappers, replacing uniquely marked affine expressions.
pub(crate) fn render(
    b: &AnyBoundResult,
    f: Format,
    o: &ExportOptions,
) -> Result<String, ExportError> {
    if f == Format::Json {
        return Ok(b.to_json_pretty());
    }
    let marker = |n: i64, kind: BoundKind| Bound {
        kind,
        terms: vec![Term {
            constant: Rat(crate::num::Q::from_integer(n.into())),
            coefficients: b
                .observables
                .symbols()
                .map(|s| (s.to_string(), Rat(crate::num::Q::from_integer(0.into()))))
                .collect(),
            label: None,
            active: None,
        }],
    };
    let mut base = b.clone().map_bounds(|_| marker(918273645, BoundKind::Max));
    base.upper = marker(918273646, BoundKind::Min);
    // Empty coefficients in documents produce compact and unambiguous markers.
    if !f.is_code() {
        base.lower.terms[0].coefficients.clear();
        base.upper.terms[0].coefficients.clear();
    }
    let mut out = super::export(&base, f, o)?.text;
    for (node, term) in [
        (&b.lower, &base.lower.terms[0]),
        (&b.upper, &base.upper.terms[0]),
    ] {
        let pat = match f {
            Format::Latex => latex::latex_term(
                &base,
                term,
                &latex::MathNames::new(&base, o.notation),
                &o.prob,
            ),
            Format::Mathml => mathml::term_ml(
                &base,
                term,
                &latex::MathNames::new(&base, o.notation),
                &o.prob,
            ),
            Format::Text | Format::Markdown => term.to_text(&|s| s.to_string()),
            _ => code::expr(
                &term_atoms(term),
                if matches!(f, Format::Stan | Format::Julia) {
                    code::Num::Float
                } else {
                    code::Num::Plain
                },
            ),
        };
        let actual_format = if f == Format::Markdown && o.math {
            Format::Latex
        } else {
            f
        };
        out = out.replace(&pat, &expression(node, &base, actual_format, o));
    }
    // A missing column is represented as unavailable; weighted branches with zero weight
    // and implications involving unavailable inputs can then be skipped.
    match f {
        Format::Python => {
            out = out.replace(
                "        if data is None:\n            raise KeyError(\"missing observable \" + k)\n        return data[k]",
                "        if data is None:\n            return np.nan\n        try:\n            return data[k]\n        except KeyError:\n            return np.nan",
            );
        }
        Format::R => {
            out = out.replace(
                "  if (length(missing) > 0L) {\n    stop(\"missing observables: \", paste(missing, collapse = \", \"))\n  }",
                "  for (k in missing) args[[k]] <- NA_real_",
            );
        }
        Format::Js => {
            let weights: Vec<String> = [&b.lower, &b.upper]
                .iter()
                .flat_map(|node| match node {
                    BoundExpr::Average(a) => a
                        .strata
                        .iter()
                        .map(|s| format!("k === \"{}\"", s.weight))
                        .collect::<Vec<_>>(),
                    BoundExpr::Affine(_) => Vec::new(),
                })
                .collect();
            out = out.replace(
                "  const v = p[k];\n  if (typeof v !== \"number\") {",
                &format!("  const v = p[k];\n  if (v === undefined && !({})) return NaN;\n  if (typeof v !== \"number\") {{", if weights.is_empty() { "false".to_string() } else { weights.join(" || ") }),
            );
        }
        Format::Julia => {
            out = out.replace("        throw(KeyError(k))", "        return NaN");
            out = out.replace(
                "    return getproperty(data, Symbol(k))",
                "    return hasproperty(data, Symbol(k)) ? getproperty(data, Symbol(k)) : NaN",
            );
        }
        _ => {}
    }
    // Conditional cells of an empty stratum may be represented by NaN/NA. As in
    // evaluate_any, an implication is skipped if one of its inputs is unavailable.
    for c in &b.observable_constraints {
        let syms: Vec<_> = c.coefficients.keys().collect();
        if syms.is_empty() {
            continue;
        }
        let e = code::expr(
            &super::constraint_atoms(c),
            if matches!(f, Format::Stan | Format::Julia) {
                code::Num::Float
            } else {
                code::Num::Plain
            },
        );
        let eq = c.relation == crate::ast::Relation::Eq;
        let (old, new) = match f {
            Format::R => {
                let test = if eq {
                    format!("abs({e}) <= tol")
                } else {
                    format!("{e} >= -tol")
                };
                (
                    format!("ok <- ok & ({test})"),
                    format!(
                        "ok <- ok & ({} | ({test}))",
                        syms.iter()
                            .map(|x| format!("is.na({x})"))
                            .collect::<Vec<_>>()
                            .join(" | ")
                    ),
                )
            }
            Format::Python => {
                let test = if eq {
                    format!("np.abs({e}) <= tol")
                } else {
                    format!("{e} >= -tol")
                };
                (
                    format!("ok = ok & ({test})"),
                    format!(
                        "ok = ok & ({} | ({test}))",
                        syms.iter()
                            .map(|x| format!("np.isnan({x})"))
                            .collect::<Vec<_>>()
                            .join(" | ")
                    ),
                )
            }
            Format::Js => {
                let test = if eq {
                    format!("Math.abs({e}) <= tol")
                } else {
                    format!("{e} >= -tol")
                };
                (
                    format!("ok = ok && ({test});"),
                    format!(
                        "ok = ok && ({} || ({test}));",
                        syms.iter()
                            .map(|x| format!("{x} !== {x}"))
                            .collect::<Vec<_>>()
                            .join(" || ")
                    ),
                )
            }
            Format::Julia => {
                let test = if eq {
                    format!("abs({e}) <= tol")
                } else {
                    format!("({e}) >= -tol")
                };
                (
                    format!("ok &= {test}"),
                    format!(
                        "ok &= ({} || ({test}))",
                        syms.iter()
                            .map(|x| format!("isnan({x})"))
                            .collect::<Vec<_>>()
                            .join(" || ")
                    ),
                )
            }
            // Stan comparisons with NaN are false, already skipping the implication.
            _ => continue,
        };
        out = out.replace(&old, &new);
    }
    out = out.replace(
        "Lower bound: max of 1 term(s). Upper bound: min of 1 term(s).",
        "Bounds: weighted sums of stratum bounds.",
    );
    out = out.replace(
        "bound: the maximum of 1 term",
        "bound: a weighted sum of stratum bounds",
    );
    out = out.replace(
        "bound: the minimum of 1 term",
        "bound: a weighted sum of stratum bounds",
    );
    out = out.replace(
        "Terms: 1 lower, 1 upper.",
        "Bounds: weighted sums of stratum bounds.",
    );
    Ok(out)
}
