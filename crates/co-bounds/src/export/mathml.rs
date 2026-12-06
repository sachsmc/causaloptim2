//! Presentation MathML: one `<math display="block">` per bound (a `{`-fenced `<mtable>` of the
//! terms), optionally wrapped in an HTML page.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::latex::MathNames;
use super::{given_part, header_lines, observable, term_atoms, Atom, ExportOptions, Notation};
use crate::ast::{Bound, BoundKind, BoundResult, Observable, Term};

/// Escape XML text.
pub(crate) fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn mi(s: &str) -> String {
    if s.chars().count() > 1 {
        format!("<mi mathvariant=\"italic\">{}</mi>", esc(s))
    } else {
        format!("<mi>{}</mi>", esc(s))
    }
}

fn prob(p: &str) -> String {
    if p == "Pr" {
        "<mi>Pr</mi>".into()
    } else {
        mi(p)
    }
}

pub(crate) fn observable_ml(o: &Observable, names: &MathNames, p: &str) -> String {
    let items = |m: &BTreeMap<String, u32>| {
        m.iter()
            .map(|(n, l)| format!("{}<mo>=</mo><mn>{l}</mn>", mi(n)))
            .collect::<Vec<_>>()
            .join("<mo separator=\"true\">,</mo>")
    };
    let wrap_do = |s: String| {
        format!("<mi mathvariant=\"normal\">do</mi><mo stretchy=\"false\">(</mo>{s}<mo stretchy=\"false\">)</mo>")
    };
    let sep = "<mo separator=\"true\">,</mo>";
    match names.notation {
        Notation::Full => {
            let mut s = format!(
                "{}<mo stretchy=\"false\">(</mo>{}",
                prob(p),
                items(&o.event)
            );
            if let Some(g) = given_part(o, &items, &wrap_do, sep) {
                let _ = write!(s, "<mo>|</mo>{g}");
            }
            s.push_str("<mo stretchy=\"false\">)</mo>");
            format!("<mrow>{s}</mrow>")
        }
        Notation::Subscript => {
            let sub = if names.uniform.is_some() {
                let d = |m: &BTreeMap<String, u32>| {
                    let v: Vec<String> = m.values().map(u32::to_string).collect();
                    if names.concat {
                        format!("<mn>{}</mn>", v.join(""))
                    } else {
                        v.iter()
                            .map(|x| format!("<mn>{x}</mn>"))
                            .collect::<Vec<_>>()
                            .join("<mo separator=\"true\">,</mo>")
                    }
                };
                if o.given.is_empty() {
                    d(&o.event)
                } else {
                    format!("{}<mo>|</mo>{}", d(&o.event), d(&o.given))
                }
            } else {
                match given_part(o, &items, &wrap_do, sep) {
                    None => items(&o.event),
                    Some(g) => format!("{}<mo>|</mo>{g}", items(&o.event)),
                }
            };
            format!("<msub><mi>p</mi><mrow>{sub}</mrow></msub>")
        }
    }
}

fn number_ml(a: &Atom<'_>) -> String {
    let (n, d) = a.parts();
    if d == &num_bigint::BigInt::from(1) {
        format!("<mn>{n}</mn>")
    } else {
        format!("<mfrac><mn>{n}</mn><mn>{d}</mn></mfrac>")
    }
}

pub(crate) fn term_ml(b: &BoundResult, t: &Term, names: &MathNames, p: &str) -> String {
    let mut s = String::from("<mrow>");
    for (i, a) in term_atoms(t).iter().enumerate() {
        if i > 0 {
            s.push_str(if a.neg {
                "<mo>&#x2212;</mo>"
            } else {
                "<mo>+</mo>"
            });
        } else if a.neg {
            s.push_str("<mo>&#x2212;</mo>");
        }
        match a.sym {
            None => s.push_str(&number_ml(a)),
            Some(sym) => {
                if !a.unit() {
                    s.push_str(&number_ml(a));
                    s.push_str("<mo>&#x2062;</mo>");
                }
                s.push_str(&if b.parameters.contains_key(sym) {
                    mi(sym)
                } else {
                    observable_ml(&observable(b, sym), names, p)
                });
            }
        }
    }
    s.push_str("</mrow>");
    s
}

fn bound_ml(
    b: &BoundResult,
    label: &str,
    bound: &Bound,
    names: &MathNames,
    o: &ExportOptions,
) -> String {
    let op = match (bound.kind, o.uppercase) {
        (BoundKind::Max, false) => "max",
        (BoundKind::Min, false) => "min",
        (BoundKind::Max, true) => "MAX",
        (BoundKind::Min, true) => "MIN",
    };
    let terms: Vec<String> = bound
        .terms
        .iter()
        .map(|t| term_ml(b, t, names, &o.prob))
        .collect();
    let rhs = if terms.len() == 1 {
        terms[0].clone()
    } else {
        let n = terms.len();
        let rows: Vec<String> = terms
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let comma = if i + 1 < n { "<mo>,</mo>" } else { "" };
                format!("      <mtr><mtd><mrow>{t}{comma}</mrow></mtd></mtr>")
            })
            .collect();
        format!(
            "<mrow><mi>{op}</mi><mo>&#x2061;</mo><mrow><mo>{{</mo><mtable columnalign=\"left\">\n{}\n    </mtable><mo>}}</mo></mrow></mrow>",
            rows.join("\n")
        )
    };
    format!(
        "<math xmlns=\"http://www.w3.org/1998/Math/MathML\" display=\"block\">\n  <mrow>\n    <mtext>{label}</mtext><mo>=</mo>{rhs}\n  </mrow>\n</math>\n"
    )
}

fn legend_ml(names: &MathNames, p: &str) -> Option<String> {
    if names.notation != Notation::Subscript {
        return None;
    }
    let (ev, gv) = names.uniform.as_ref()?;
    let ph: BTreeMap<String, String> = ev
        .iter()
        .chain(gv)
        .map(|n| {
            let single = ev.iter().chain(gv).all(|m| m.len() == 1);
            (
                n.clone(),
                if single {
                    n.to_ascii_lowercase()
                } else {
                    format!("v{n}")
                },
            )
        })
        .collect();
    let sub = |vs: &[String]| vs.iter().map(|n| mi(&ph[n])).collect::<String>();
    let eq = |vs: &[String]| {
        vs.iter()
            .map(|n| format!("{}<mo>=</mo>{}", mi(n), mi(&ph[n])))
            .collect::<Vec<_>>()
            .join("<mo separator=\"true\">,</mo>")
    };
    let (lsub, rhs) = if gv.is_empty() {
        (sub(ev), eq(ev))
    } else {
        (
            format!("{}<mo>|</mo>{}", sub(ev), sub(gv)),
            format!("{}<mo>|</mo>{}", eq(ev), eq(gv)),
        )
    };
    Some(format!(
        "<math xmlns=\"http://www.w3.org/1998/Math/MathML\" display=\"block\">\n  <mrow><mtext>where&#xA0;</mtext><msub><mi>p</mi><mrow>{lsub}</mrow></msub><mo>=</mo>{}<mo stretchy=\"false\">(</mo>{rhs}<mo stretchy=\"false\">)</mo></mrow>\n</math>\n",
        prob(p)
    ))
}

/// The MathML export.
pub fn render(b: &BoundResult, o: &ExportOptions) -> String {
    let names = MathNames::new(b, o.notation);
    let mut body = String::new();
    body.push_str(&bound_ml(b, "Lower bound", &b.lower, &names, o));
    body.push_str(&bound_ml(b, "Upper bound", &b.upper, &names, o));
    if let Some(l) = legend_ml(&names, &o.prob) {
        body.push_str(&l);
    }
    if b.joint_domain.is_some() {
        body.push_str("<p>Joint feasibility and parameter ranges:</p>\n");
        for line in super::joint_lines(b) {
            let _ = writeln!(body, "<p><code>{}</code></p>", esc(&line));
        }
    }
    let comment: String = header_lines(b)
        .iter()
        .map(|l| format!("  {}\n", comment_safe(l)))
        .collect();
    if o.standalone {
        format!(
            "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\"/>\n<title>Bounds</title>\n</head>\n<body>\n<!--\n{comment}-->\n<p>Query: <code>{}</code></p>\n{body}<p>Model hash: <code>{}</code></p>\n</body>\n</html>\n",
            esc(&b.query),
            esc(&b.provenance.model_hash)
        )
    } else {
        format!("<!--\n{comment}-->\n<div class=\"causaloptim2-bounds\">\n{body}</div>\n")
    }
}

/// Text for inside an XML comment: no `--` anywhere (a space between consecutive dashes) and
/// no trailing `-`.
fn comment_safe(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c == '-' && out.ends_with('-') {
            out.push(' ');
        }
        out.push(c);
    }
    if out.ends_with('-') {
        out.push(' ');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::comment_safe;

    #[test]
    fn comments_never_contain_double_dashes() {
        for s in ["a--b", "---", "a----b-", "-", "x - y", "--->"] {
            let t = comment_safe(s);
            assert!(!t.contains("--") && !t.ends_with('-'), "{s:?} -> {t:?}");
            assert_eq!(t.replace(' ', ""), s.replace(' ', ""));
        }
    }
}
