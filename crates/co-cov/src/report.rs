//! JSON and text forms of a [`CovariateAnalysis`] (the `covariates` CLI subcommand and the
//! engine `covariates` call).

use std::fmt::Write as _;

use co_bounds::num::{self, Q};
use co_bounds::text::{render, render_any};
use serde_json::{json, Map, Value};

use crate::analysis::{
    Audit, CoStatus, Comparison, CovariateAnalysis, Interval, SharpnessCounterexample,
    ValidityCounterexample,
};
use crate::hint::HINT_LABEL;

fn n(q: &Q, exact: bool) -> Value {
    if exact {
        json!(num::to_string(q))
    } else {
        json!(num::to_f64(q))
    }
}

fn iv(i: &Interval, exact: bool) -> Value {
    json!([n(&i.lower, exact), n(&i.upper, exact)])
}

fn named(q: &[(String, Q)], exact: bool) -> Value {
    let mut m = Map::new();
    for (k, v) in q {
        m.insert(k.clone(), n(v, exact));
    }
    Value::Object(m)
}

fn comparison_json(c: &Comparison, exact: bool) -> Value {
    json!({
        "cm": iv(&c.cm, exact),
        "ca": iv(&c.ca, exact),
        "co": c.co.as_ref().map(|i| iv(i, exact)),
        "strata": c.strata.iter().map(|(l, w, i)| json!({
            "level": l, "weight": n(w, exact), "bound": i.as_ref().map(|i| iv(i, exact)),
        })).collect::<Vec<_>>(),
        "violations": {"cm": c.cm_violations, "ca": c.ca_violations, "co": c.co_violations},
        "gaps": c.gaps().map(|(l, u)| json!({"lower": n(&l, exact), "upper": n(&u, exact)})),
    })
}

fn validity_cx_json(c: &ValidityCounterexample, exact: bool) -> Value {
    json!({
        "bound": c.bound,
        "level": c.level,
        "value": n(&c.value, exact),
        "truth": n(&c.truth, exact),
        "draw": c.draw,
        "observed": c.joint.to_json(exact),
        "response_types": named(&c.q, exact),
    })
}

fn sharpness_cx_json(c: &SharpnessCounterexample, exact: bool) -> Value {
    json!({
        "draw": c.draw,
        "observed": c.joint.to_json(exact),
        "response_types": named(&c.q, exact),
        "ca": iv(&c.ca, exact),
        "co": iv(&c.co, exact),
        "gap_lower": n(&c.gap_lower, exact),
        "gap_upper": n(&c.gap_upper, exact),
        "co_attained": c.co_attained.as_ref().map(|a| json!({
            "side": a.side, "value": n(&a.value, exact), "co_response_types": named(&a.q, exact),
        })),
    })
}

fn audit_json(a: &Audit, exact: bool) -> Value {
    let k = &a.containment;
    json!({
        "requested": a.requested,
        "used": a.used,
        "rejected": a.rejected,
        "skipped": a.skipped,
        "seed": a.seed,
        "average_matches_numeric": a.average_matches,
        "validity": {
            "strata_checked": a.validity.strata_checked,
            "conditional_violations": a.validity.conditional_violations,
            "ca_violations": a.validity.ca_violations,
            "cm_violations": a.validity.cm_violations,
            "co_violations": a.validity.co_violations,
            "counterexample": a.validity.counterexample.as_ref().map(|c| validity_cx_json(c, exact)),
        },
        "sharpness": a.sharpness.as_ref().map(|s| json!({
            "gap_draws": s.gap_draws,
            "lower_gaps": s.lower_gaps,
            "upper_gaps": s.upper_gaps,
            "ca_narrower": s.ca_narrower,
            "max_gap_lower": n(&s.max_gap_lower, exact),
            "max_gap_upper": n(&s.max_gap_upper, exact),
            "counterexample": s.counterexample.as_ref().map(|c| sharpness_cx_json(c, exact)),
            "narrower_counterexample": s.narrower_counterexample.as_ref().map(|c| sharpness_cx_json(c, exact)),
        })),
        "containment": {
            "n": k.n,
            "ca_in_cm": k.ca_in_cm,
            "ca_eq_cm": k.ca_eq_cm,
            "co_in_cm": k.co_in_cm,
            "co_in_ca": k.co_in_ca,
            "co_eq_ca": k.co_eq_ca,
            "co_eq_cm": k.co_eq_cm,
            "mean_width_ratio": {
                "co_cm": k.width_co_cm, "co_ca": k.width_co_ca, "ca_cm": k.width_ca_cm,
            },
            "ca_not_in_cm_example": k.ca_not_in_cm.as_ref().map(|e| json!({
                "draw": e.draw,
                "observed": e.joint.to_json(exact),
                "cm": iv(&e.cm, exact),
                "ca": iv(&e.ca, exact),
            })),
        },
    })
}

impl CovariateAnalysis {
    /// The analysis as JSON. Bound results are embedded as bound-result documents (always
    /// exact); other numbers are rational strings when `exact`, numbers otherwise.
    pub fn to_json(&self, exact: bool) -> Value {
        let co = match &self.co {
            CoStatus::Available(s) => json!({
                "status": "available",
                "label": s.result.sharpness.label,
                "result": s.result,
            }),
            CoStatus::Unavailable {
                reason,
                diagnostics,
            } => json!({"status": "unavailable", "reason": reason, "diagnostics": diagnostics}),
            CoStatus::NotApplicable => json!({"status": "not_applicable"}),
        };
        json!({
            "covariate": self.covariate,
            "levels": self.levels,
            "role": self.role.as_str(),
            "base_derived": self.base_derived,
            "cm": self.cm.result,
            "ca": self.ca,
            "co": co,
            "co_constraints_checked": self.co.constraints_checked(),
            "hint": self.hint.as_ref().map(|h| h.to_json()),
            "at_data": self.at_data.as_ref().map(|c| comparison_json(c, exact)),
            "audit": self.audit.as_ref().map(|a| audit_json(a, exact)),
            "verdicts": {
                "ordering": self.ordering(),
                "validity": self.validity_verdict(),
                "sharpness": self.sharpness_verdict(),
            },
            "notes": self.notes,
        })
    }

    /// The analysis as readable text.
    pub fn to_text(&self) -> String {
        let s = &self.covariate;
        let mut out = String::new();
        let _ = writeln!(
            out,
            "Covariate {s} ({} levels), role {}.",
            self.levels,
            self.role.as_str()
        );
        for note in &self.notes {
            let _ = writeln!(out, "Note: {note}");
        }
        let _ = writeln!(out, "\n== cm: covariate-marginal (base bound) ==");
        out.push_str(&render(&self.cm.result));
        let _ = writeln!(out, "\n== ca: covariate-averaged over {s} ==");
        out.push_str(&render_any(&self.ca));
        let _ = writeln!(out, "\n== co: covariate-optimal (S-augmented model) ==");
        match &self.co {
            CoStatus::Available(solved) => out.push_str(&render(&solved.result)),
            CoStatus::Unavailable {
                reason,
                diagnostics,
            } => {
                let _ = writeln!(out, "{reason}");
                for d in diagnostics {
                    let _ = writeln!(out, "  {}: {}", d.code, d.message);
                }
            }
            CoStatus::NotApplicable => {
                let _ = writeln!(out, "not applicable (role ancillary: no S-augmented model)");
            }
        }
        if let Some(h) = &self.hint {
            let _ = writeln!(out, "\n== validity hint ({HINT_LABEL}) ==");
            for c in &h.checks {
                let _ = writeln!(
                    out,
                    "  [{}] {}: {}",
                    if c.holds { "ok" } else { "FAILS" },
                    c.code,
                    c.message
                );
            }
        }
        if let Some(c) = &self.at_data {
            let f = |i: &Interval| {
                format!(
                    "[{}, {}]  ({:.6}, {:.6})",
                    num::to_string(&i.lower),
                    num::to_string(&i.upper),
                    num::to_f64(&i.lower),
                    num::to_f64(&i.upper)
                )
            };
            let _ = writeln!(out, "\n== at the data ==");
            let _ = writeln!(out, "  cm = {}", f(&c.cm));
            let _ = writeln!(out, "  ca = {}", f(&c.ca));
            if let Some(co) = &c.co {
                let _ = writeln!(out, "  co = {}", f(co));
            }
            for (l, w, i) in &c.strata {
                let _ = writeln!(
                    out,
                    "    {s} = {l}: p = {}, conditional bound {}",
                    num::to_string(w),
                    i.as_ref().map_or("(not evaluated)".into(), f)
                );
            }
            for (name, v) in [
                ("cm", &c.cm_violations),
                ("ca", &c.ca_violations),
                ("co", &c.co_violations),
            ] {
                if !v.is_empty() {
                    let _ = writeln!(
                        out,
                        "  the data violate observable constraints {v:?} of {name}"
                    );
                }
            }
        }
        if let Some(a) = &self.audit {
            let _ = writeln!(
                out,
                "\n== audit: {} of {} draws used ({} rejected, {} skipped; seed {}) ==",
                a.used, a.requested, a.rejected, a.skipped, a.seed
            );
            let k = &a.containment;
            let r = |x: Option<f64>| x.map_or("-".into(), |x| format!("{x:.3}"));
            let _ = writeln!(
                out,
                "  mean width ratios: co/cm {}, co/ca {}, ca/cm {}",
                r(k.width_co_cm),
                r(k.width_co_ca),
                r(k.width_ca_cm)
            );
            let _ = writeln!(
                out,
                "  symbolic ca = numeric averaging at {} of {} draws",
                a.average_matches, a.used
            );
            let joint_text = |j: &crate::joint::Joint| {
                let total = j.total();
                j.cells
                    .iter()
                    .filter(|(_, p)| !num_traits::Zero::is_zero(*p))
                    .map(|(k, p)| {
                        format!(
                            "{}={}",
                            k.iter().map(u32::to_string).collect::<String>(),
                            num::to_string(&(p / &total))
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            if let Some(cx) = &a.validity.counterexample {
                let _ = writeln!(
                    out,
                    "  validity counterexample (draw {}): {}{} = {} but the true value is {}",
                    cx.draw,
                    cx.bound,
                    cx.level.map_or(String::new(), |l| format!(" at {s} = {l}")),
                    num::to_string(&cx.value),
                    num::to_string(&cx.truth)
                );
                let _ = writeln!(
                    out,
                    "    P({}) = {{{}}}",
                    cx.joint.variables.join(", "),
                    joint_text(&cx.joint)
                );
            }
            for (label, cx) in a
                .sharpness
                .iter()
                .flat_map(|s| {
                    [
                        ("positive-gap counterexample", s.counterexample.as_ref()),
                        ("negative-gap witness", s.narrower_counterexample.as_ref()),
                    ]
                })
                .filter_map(|(label, cx)| cx.map(|cx| (label, cx)))
            {
                let _ = writeln!(
                    out,
                    "  {label} (draw {}): ca = [{}, {}], co = [{}, {}], gap {} (lower), {} (upper)",
                    cx.draw,
                    num::to_string(&cx.ca.lower),
                    num::to_string(&cx.ca.upper),
                    num::to_string(&cx.co.lower),
                    num::to_string(&cx.co.upper),
                    num::to_string(&cx.gap_lower),
                    num::to_string(&cx.gap_upper)
                );
                let _ = writeln!(
                    out,
                    "    P({}) = {{{}}}",
                    cx.joint.variables.join(", "),
                    joint_text(&cx.joint)
                );
            }
        }
        let _ = writeln!(out, "\n== verdicts ==");
        let _ = writeln!(out, "  ordering:  {}", self.ordering());
        let _ = writeln!(out, "  validity:  {}", self.validity_verdict());
        let _ = writeln!(out, "  sharpness: {}", self.sharpness_verdict());
        out
    }
}
