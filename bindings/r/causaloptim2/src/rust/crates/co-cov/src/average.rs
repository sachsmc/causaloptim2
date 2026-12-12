//! Conditional bounds `L_s` and the symbolic covariate-averaged bound `L̄` for a discrete
//! covariate (proposal §6, items 2–3; `spec/api.md` §10 `condition_bounds`,
//! `average_bounds`).
//!
//! No new vertex enumeration is needed: `L_s` is the base bound with every observable
//! `p[e | g]` rewritten to `p[e | g, S = s]`, and `L̄ = Σ_s p(S = s) · L_s` is an `average`
//! node of the bound-result schema (1.1) over those conditional bounds.

use std::collections::BTreeMap;

use co_bounds::ast::{
    AnyBoundResult, Average, Bound, BoundExpr, BoundResult, Observable, ObservableConstraint,
    ObservableDict, Sharpness, SharpnessLabel, SharpnessReason, Stratum, Term, SCHEMA_VERSION_1_4,
    SCHEMA_VERSION_AVERAGE,
};
use serde_json::json;

use crate::CovError;

/// The observable `o` conditioned on `covariate = level` (`given` gains the covariate).
pub fn condition_observable(
    o: &Observable,
    covariate: &str,
    level: u32,
) -> Result<Observable, CovError> {
    if o.event.contains_key(covariate)
        || o.given.contains_key(covariate)
        || o.intervention.contains_key(covariate)
    {
        return Err(CovError::input(format!(
            "observable {} already involves the covariate {covariate}",
            o.symbol()
        )));
    }
    let mut given = o.given.clone();
    given.insert(covariate.to_string(), level);
    let mut c = Observable {
        event: o.event.clone(),
        given,
        intervention: o.intervention.clone(),
        display: None,
    };
    c.display = Some(c.display_form());
    Ok(c)
}

/// Symbol → conditioned symbol, and the conditioned dictionary, for one level.
fn conditioned_dict(
    dict: &ObservableDict,
    covariate: &str,
    level: u32,
) -> Result<(BTreeMap<String, String>, ObservableDict), CovError> {
    let mut map = BTreeMap::new();
    let mut out = Vec::with_capacity(dict.0.len());
    for (s, o) in &dict.0 {
        let c = condition_observable(o, covariate, level)?;
        let cs = c.symbol();
        map.insert(s.clone(), cs.clone());
        out.push((cs, c));
    }
    Ok((map, ObservableDict(out)))
}

fn rename_term(t: &Term, map: &BTreeMap<String, String>) -> Term {
    Term {
        constant: t.constant.clone(),
        coefficients: t
            .coefficients
            .iter()
            .map(|(s, c)| (map[s].clone(), c.clone()))
            .collect(),
        parameter_coefficients: t.parameter_coefficients.clone(),
        label: t.label.clone(),
        active: t.active.clone(),
    }
}

/// A bound with its symbols renamed (every symbol must be in `map`).
fn rename_bound(b: &Bound, map: &BTreeMap<String, String>) -> Bound {
    Bound {
        kind: b.kind,
        terms: b.terms.iter().map(|t| rename_term(t, map)).collect(),
    }
}

fn rename_constraint(
    c: &ObservableConstraint,
    map: &BTreeMap<String, String>,
) -> ObservableConstraint {
    ObservableConstraint {
        relation: c.relation,
        constant: c.constant.clone(),
        coefficients: c
            .coefficients
            .iter()
            .map(|(s, k)| (map[s].clone(), k.clone()))
            .collect(),
    }
}

fn check_base(base: &BoundResult, covariate: &str) -> Result<(), CovError> {
    // Joint feasibility cannot be obtained by merely renaming the observable
    // terms; reject instead of silently dropping parameterized constraints.
    if !base.parameters.is_empty()
        || base.joint_domain.is_some()
        || base
            .lower
            .terms
            .iter()
            .chain(&base.upper.terms)
            .any(|t| !t.parameter_coefficients.is_empty())
    {
        return Err(CovError::input(
            "covariate conditioning and averaging do not support parameterized bounds",
        ));
    }
    if !co_model::model::is_valid_name(covariate) {
        return Err(CovError::input(format!(
            "{covariate:?} is not a valid variable name"
        )));
    }
    let problems = base.validate();
    if !problems.is_empty() {
        return Err(CovError::input(format!(
            "the base bound result is invalid: {}",
            problems.join("; ")
        )));
    }
    Ok(())
}

/// The base bound result conditioned on `covariate = level`: `L_s` and `U_s`, over the
/// observables `p[e | g, S = s]`, with the conditioned observable constraints (testable
/// implications of the base model holding given `S = s`).
pub fn condition_bounds(
    base: &BoundResult,
    covariate: &str,
    level: u32,
) -> Result<BoundResult, CovError> {
    check_base(base, covariate)?;
    let (map, observables) = conditioned_dict(&base.observables, covariate, level)?;
    let mut r = base.clone();
    r.lower = rename_bound(&base.lower, &map);
    r.upper = rename_bound(&base.upper, &map);
    r.observables = observables;
    r.observable_constraints = base
        .observable_constraints
        .iter()
        .map(|c| rename_constraint(c, &map))
        .collect();
    if let Some(ext) = &mut r.extensions {
        if ext.contains_key(co_bounds::eval::NORMALIZED_GROUPS) {
            let groups = co_bounds::eval::normalized_groups(base).map_err(CovError::input)?;
            let renamed: Vec<Vec<String>> = groups
                .iter()
                .map(|g| g.iter().map(|s| map[s].clone()).collect())
                .collect();
            ext.insert(co_bounds::eval::NORMALIZED_GROUPS.into(), json!(renamed));
        }
    }
    r.certificates = None;
    r.sharpness = Sharpness {
        label: SharpnessLabel::ValidNotGuaranteedSharp,
        reasons: vec![SharpnessReason {
            code: "covariate_conditional".into(),
            message: format!(
                "The base bound with every observable conditioned on {covariate} = {level}. It bounds the conditional query given {covariate} = {level} if the base model holds conditional on {covariate} = {level} (pointwise validity, Jonzon et al. 2025 Definition 3); its sharpness refers to the base model, not to a model containing {covariate}."
            ),
            theorem: Some("Jonzon et al. (2025) Definitions 3-5".into()),
            details: Some(json!({"covariate": covariate, "level": level})),
        }],
    };
    r.provenance.note = Some(format!(
        "{covariate}-conditional bound: the base bound (model hash above) with every observable conditioned on {covariate} = {level}"
    ));
    Ok(r)
}

/// The symbol of the weight `p(S = s)`.
pub fn weight_observable(covariate: &str, level: u32) -> Observable {
    let mut o = Observable {
        event: [(covariate.to_string(), level)].into_iter().collect(),
        given: BTreeMap::new(),
        intervention: BTreeMap::new(),
        display: None,
    };
    o.display = Some(o.display_form());
    o
}

/// The symbolic covariate-averaged bound of `base` over a discrete covariate with `levels`
/// levels: `L̄ = Σ_s p(S = s) · L_s(p(· | S = s))` and `Ū` likewise, as a bound result with
/// `average` nodes (schema 1.1).
///
/// Its observables are, for each level, the weight `p[S = s]` followed by the conditioned base
/// observables; its observable constraints are the conditioned base constraints of every
/// level. Guarantee: valid if the conditional bounds are pointwise valid (Prop. 1, Lean
/// `CausalOptim.Covariates.proposition1`); sharp iff they are uniformly sharp (Prop. 2, finite
/// `S`, Lean `CausalOptim.Covariates.proposition2`), which only the audit can check.
pub fn average_bounds(
    base: &BoundResult,
    covariate: &str,
    levels: u32,
) -> Result<AnyBoundResult, CovError> {
    check_base(base, covariate)?;
    if levels < 2 {
        return Err(CovError::input(format!(
            "the covariate {covariate} needs at least 2 levels (got {levels})"
        )));
    }
    let mut observables = Vec::new();
    let mut lower = Vec::new();
    let mut upper = Vec::new();
    let mut constraints = Vec::new();
    // These weights enumerate every declared covariate level, independent of
    // whether the older base result has any normalization metadata.
    let mut normalized_groups = vec![(0..levels)
        .map(|s| weight_observable(covariate, s).symbol())
        .collect::<Vec<_>>()];
    let base_groups = co_bounds::eval::normalized_groups(base).map_err(CovError::input)?;
    for s in 0..levels {
        let w = weight_observable(covariate, s);
        let ws = w.symbol();
        observables.push((ws.clone(), w));
        let (map, dict) = conditioned_dict(&base.observables, covariate, s)?;
        normalized_groups.extend(base_groups.iter().map(|g| {
            g.iter()
                .map(|symbol| map[symbol].clone())
                .collect::<Vec<_>>()
        }));
        observables.extend(dict.0);
        lower.push(Stratum {
            level: s,
            weight: ws.clone(),
            bound: BoundExpr::Affine(rename_bound(&base.lower, &map)),
        });
        upper.push(Stratum {
            level: s,
            weight: ws,
            bound: BoundExpr::Affine(rename_bound(&base.upper, &map)),
        });
        constraints.extend(
            base.observable_constraints
                .iter()
                .map(|c| rename_constraint(c, &map)),
        );
    }
    let mut provenance = base.provenance.clone();
    let mut options = provenance.options.clone().unwrap_or_default();
    options.insert(
        "covariate".into(),
        json!({"name": covariate, "levels": levels, "role": "average"}),
    );
    provenance.options = Some(options);
    provenance.note = Some(format!(
        "Covariate-averaged bound over {covariate} ({levels} levels) of the base bound of the model with the hash above (Jonzon et al. 2025, cards V1)"
    ));
    let base_label = match base.sharpness.label {
        SharpnessLabel::Sharp => "sharp",
        SharpnessLabel::ValidNotGuaranteedSharp => "valid, not guaranteed sharp",
    };
    Ok(BoundResult {
        schema: None,
        // An embedded base model is preserved (schema 1.4); without one, the average is
        // the plain 1.1 average document.
        schema_version: if base.model.is_some() {
            SCHEMA_VERSION_1_4.to_string()
        } else {
            SCHEMA_VERSION_AVERAGE.to_string()
        },
        query: base.query.clone(),
        query_expanded: base.query_expanded.clone(),
        constraints: base.constraints.clone(),
        lower: BoundExpr::Average(Average {
            covariate: covariate.to_string(),
            strata: lower,
        }),
        upper: BoundExpr::Average(Average {
            covariate: covariate.to_string(),
            strata: upper,
        }),
        observables: ObservableDict(observables),
        observable_constraints: constraints,
        parameters: BTreeMap::new(),
        joint_domain: None,
        sharpness: Sharpness {
            label: SharpnessLabel::ValidNotGuaranteedSharp,
            reasons: vec![
                SharpnessReason {
                    code: "covariate_average_valid".into(),
                    message: format!(
                        "Covariate-averaged bound over {covariate}: valid if the {covariate}-conditional bounds are pointwise valid, i.e. if the base model ({base_label} without {covariate}) holds conditional on every level of {covariate} (Jonzon et al. 2025, Proposition 1)."
                    ),
                    theorem: Some("CausalOptim.Covariates.proposition1".into()),
                    details: None,
                },
                SharpnessReason {
                    code: "covariate_average_sharp_iff_uniform".into(),
                    message: format!(
                        "Sharp if and only if the {covariate}-conditional bounds are uniformly sharp (Jonzon et al. 2025, Proposition 2; finite {covariate}, pointwise validity, {covariate} observed). Pointwise sharpness is not enough; the covariate sharpness audit compares this bound with the covariate-optimal one."
                    ),
                    theorem: Some("CausalOptim.Covariates.proposition2".into()),
                    details: None,
                },
            ],
        },
        model_used: base.model_used.clone(),
        // The base relaxation report labels the base bound; the average has its own label
        // (Props. 1-2), so the report is not carried over (the base label is in the reasons).
        relaxation: None,
        // The base embedded model (if any) still is the model the provenance hash refers to.
        model: base.model.clone(),
        certificates: None,
        provenance,
        extensions: Some(
            [(co_bounds::eval::NORMALIZED_GROUPS.to_string(), json!(normalized_groups))]
                .into_iter()
                .collect(),
        ),
    })
}
