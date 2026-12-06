//! Model construction and the graph/query editor endpoints.
use co_lp::{CompileOptions, Diagnostic};
use serde_json::{json, Value};

use crate::{error, model, ApiResult};

// co-lp diagnostics carry byte offsets. Translate at this boundary, where the
// original model strings are still available. Paths are relative to the model.
fn model_spans(mut diagnostics: Vec<Diagnostic>, m: &co_model::Model) -> Vec<Diagnostic> {
    for d in &mut diagnostics {
        let source = match d.path.as_deref() {
            Some("/query") => m.query(),
            Some(p) => p
                .strip_prefix("/constraints/")
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(|i| m.constraints().get(i).map(String::as_str)),
            _ => None,
        };
        if let (Some(span), Some(source)) = (d.span, source) {
            d.span = Some(span.to_utf16(source));
        }
    }
    diagnostics
}

pub(crate) fn compile(req: &Value) -> ApiResult {
    let m = model(req)?;
    let options = req.get("options");
    if options.is_some_and(|v| !v.is_object() && !v.is_null()) {
        return Err(error("E001", "options must be an object"));
    }
    if let Some(map) = options.and_then(Value::as_object) {
        if let Some(key) = map
            .keys()
            .find(|k| !["hyperarc", "merge_columns"].contains(&k.as_str()))
        {
            return Err(error("E001", format!("unknown compile option {key:?}")));
        }
    }
    let option_bool = |key: &str, default: bool| -> Result<bool, Vec<Diagnostic>> {
        match options.and_then(|v| v.get(key)) {
            None => Ok(default),
            Some(v) => v
                .as_bool()
                .ok_or_else(|| error("E001", format!("options.{key} must be a boolean"))),
        }
    };
    let hyperarc = option_bool("hyperarc", false)?;
    let opts = CompileOptions {
        merge_columns: option_bool("merge_columns", true)?,
        ..CompileOptions::default()
    };
    let c = co_lp::compile(&m, &opts).map_err(|e| model_spans(e.diagnostics, &m))?;
    let hash = co_bounds::model_hash(m.document())
        .map_err(|e| error("E001", format!("cannot hash model: {e}")))?;
    let constraints: Vec<String> = m
        .constraints()
        .iter()
        .enumerate()
        .map(|(i, text)| {
            co_query::canonicalize_constraint(text).map_err(|ds| {
                let path = format!("/constraints/{i}");
                let ds = ds
                    .into_iter()
                    .map(|d| Diagnostic::from_query(d, &path))
                    .collect();
                model_spans(ds, &m)
            })
        })
        .collect::<Result<_, _>>()?;

    // Alternatives can be exponentially numerous. Bound the interactive work,
    // and explicitly report truncation rather than implying an exhaustive list.
    const ALTERNATIVE_LIMIT: usize = 128;
    let mut alternatives = m.alternative_right_sides(&c.sides.outcomes, ALTERNATIVE_LIMIT + 1);
    let truncated = alternatives.len() > ALTERNATIVE_LIMIT;
    alternatives.truncate(ALTERNATIVE_LIMIT);
    let all = m.all_vars();
    let alternatives: Vec<Value> = alternatives
        .iter()
        .map(|right| {
            let left: co_model::VarSet = all.difference(right).copied().collect();
            let estimate = m.size_estimate(right);
            let mut item = json!({"left": m.names(&left), "right": m.names(right)});
            if let Some(n) = estimate
                .n_response_types
                .and_then(|n| u64::try_from(n).ok())
            {
                item["n_response_types"] = json!(n);
            }
            item
        })
        .collect();
    let only_r: Vec<Value> = c
        .only_r
        .iter()
        .map(|p| {
            json!({
                "term": p.text, "holds": p.check.holds,
                "path": p.path, "expanded": p.expanded, "syntactic": p.check.syntactic
            })
        })
        .collect();
    let mut reason_codes = c.sharpness_reasons.clone();
    if !c.only_r.is_empty() && !reason_codes.iter().any(|r| r == "only_r_holds") {
        reason_codes.push("only_r_holds".to_string());
    }
    let reasons: Vec<Value> = reason_codes.iter().map(|code| {
        let message = match code.as_str() {
            "conditions_hold" => "Conditions 1–4 hold for the drawn model.",
            "r_confounding_added" => "The per-side merge adds right-side confounding; bounds are valid but may not be sharp for the drawn model.",
            "l_confounding_added" => "The per-side merge adds left-side confounding; this does not affect sharpness.",
            "only_r_holds" => "Every probability passes the exact OnlyR check for the selected sides.",
            "regime_linear_map" => "The observation regime is represented by a linear observation map.",
            _ => "See the construction diagnostics for this sharpness reason.",
        };
        json!({"code":code, "message":message})
    }).collect();
    let label = if c
        .sharpness_reasons
        .iter()
        .any(|r| r == "r_confounding_added")
    {
        "valid_not_guaranteed_sharp"
    } else {
        "sharp"
    };
    let n_response_types = if hyperarc {
        if !m.parameters().is_empty() {
            return Err(error(
                "B307",
                "hyperarc encoding is not supported with symbolic parameters",
            ));
        }
        c.hyperarc_encoding(10_000_000)
            .map_err(|e| error("B306", e.to_string()))?
            .groups
            .len()
    } else {
        c.problem().n_cols()
    };
    let result = json!({
        "model_hash": hash,
        "query_expanded": c.query_expanded,
        "constraints_canonical": constraints,
        "sides": c.model_used.sides,
        "alternatives": alternatives,
        "model_used": c.model_used,
        "sizes": {"n_response_types": n_response_types, "n_observables": c.problem().p.n_rows()},
        "only_r": only_r,
        "sharpness_preview": {"label": label, "reasons": reasons},
    });
    let mut diagnostics = model_spans(c.diagnostics, &m);
    if truncated {
        diagnostics.push(Diagnostic::new(
            "W200",
            co_lp::diag::Severity::Warning,
            format!("Alternative sides are limited to the first {ALTERNATIVE_LIMIT} partitions."),
        ));
    }
    Ok((result, diagnostics))
}

pub(crate) fn check(req: &Value) -> ApiResult {
    // Graph checking must not depend on a query (even a partially edited one)
    // or on unrelated constraint / parameter / observation content.
    let mut raw = req
        .get("model")
        .cloned()
        .ok_or_else(|| error("M001", "model is required"))?;
    if let Some(obj) = raw.as_object_mut() {
        for key in ["query", "constraints", "parameters", "observation"] {
            obj.remove(key);
        }
    }
    let diagnostics = match co_model::Model::from_json_value(raw) {
        Ok(m) => m.sides_report(&m.role_outcomes()).diagnostics,
        Err(e) => e.diagnostics,
    };
    // Preserve the model diagnostic's theorem and structured editor fixes; the
    // shared co-lp diagnostic type does not carry these fields.
    Ok((json!({"diagnostics": diagnostics}), vec![]))
}

// Serialize ASTs and convert all spans (including coefficient_span/name_span),
// rather than only the top-level diagnostic, to the editor's UTF-16 offsets.
fn ast_to_utf16(value: &mut Value, source: &str) {
    match value {
        Value::Object(map) => {
            for (key, v) in map.iter_mut() {
                if key == "span" || key.ends_with("_span") {
                    if let (Some(start), Some(end)) = (
                        v.get("start").and_then(Value::as_u64),
                        v.get("end").and_then(Value::as_u64),
                    ) {
                        let span =
                            co_query::Span::new(start as usize, end as usize).to_utf16(source);
                        *v = json!({"start":span.start, "end":span.end});
                    }
                } else {
                    ast_to_utf16(v, source);
                }
            }
        }
        Value::Array(a) => {
            for v in a {
                ast_to_utf16(v, source);
            }
        }
        _ => {}
    }
}

pub(crate) fn parse(req: &Value) -> ApiResult {
    let text = req
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| error("E001", "text must be a string"))?;
    let start = req
        .get("start")
        .and_then(Value::as_str)
        .ok_or_else(|| error("E001", "start must be 'query' or 'constraint'"))?;
    let vocab = match req.get("model") {
        None => None,
        Some(value) => Some(
            co_query::Vocabulary::from_cobound(value)
                .map_err(|e| error("M001", format!("invalid model vocabulary: {e}")))?,
        ),
    };
    let (canonical, mut ast, diagnostics) = match start {
        "query" => {
            let a = co_query::analyze_query(text, vocab.as_ref());
            (a.canonical, json!(a.ast), a.diagnostics)
        }
        "constraint" => {
            let a = co_query::analyze_constraint(text, vocab.as_ref());
            (a.canonical, json!(a.ast), a.diagnostics)
        }
        _ => return Err(error("E001", "start must be 'query' or 'constraint'")),
    };
    ast_to_utf16(&mut ast, text);
    let diagnostics: Vec<Value> = diagnostics
        .into_iter()
        .map(|d| {
            let mut d = Diagnostic::from_query(d, "/text");
            d.span = d.span.map(|s| s.to_utf16(text));
            let mut value = json!(d);
            value["theorem"] = Value::Null;
            value
        })
        .collect();
    Ok((
        json!({"canonical":canonical, "ast":ast, "diagnostics":diagnostics}),
        vec![],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iv() -> Value {
        serde_json::from_str(include_str!("../../../spec/examples/balke-pearl.cobound")).unwrap()
    }

    #[test]
    fn compile_iv_and_options() {
        let (v, _) = compile(&json!({"model":iv()})).unwrap();
        assert_eq!(
            v["model_hash"],
            "sha256:5207d63fe39b2482c6d14d534520b29283c5583a2d5bc455ab7260ea36ef0ca8"
        );
        assert_eq!(v["sides"]["right"], json!(["X", "Y"]));
        assert_eq!(v["sizes"]["n_observables"], 8);
        assert!(v["only_r"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["holds"] == true && p["term"].is_string()));
        assert_eq!(v["sharpness_preview"]["label"], "sharp");
        let (hyper, _) = compile(&json!({"model":iv(),"options":{"hyperarc":true}})).unwrap();
        let parsed = model(&json!({"model":iv()})).unwrap();
        let compiled = co_lp::compile(&parsed, &CompileOptions::default()).unwrap();
        assert_eq!(
            hyper["sizes"]["n_response_types"],
            compiled.hyperarc_encoding(10_000_000).unwrap().groups.len()
        );
        assert!(compile(&json!({"model":iv(),"options":{"merge_columns":"yes"}})).is_err());
        assert!(compile(&json!({"model":iv(),"options":{"merge_colums":true}})).is_err());
        let mut m = iv();
        m["constraints"] = json!(["X(Z=1)>=X(Z=0)"]);
        let (v, _) = compile(&json!({"model":m,"options":{"merge_columns":false}})).unwrap();
        assert_eq!(v["constraints_canonical"], json!(["X(Z = 1) >= X(Z = 0)"]));
    }

    #[test]
    fn check_ignores_query_and_reports_graph_errors_in_result() {
        let mut m = iv();
        m.as_object_mut().unwrap().remove("query");
        let (result, _) = check(&json!({"model":m})).unwrap();
        assert!(!result["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["severity"] == "error"));
        let mut m = iv();
        m["query"] = json!("unfinished!");
        let (result, _) = check(&json!({"model":m})).unwrap();
        assert!(!result["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["severity"] == "error"));
        let mut m = iv();
        m["edges"]
            .as_array_mut()
            .unwrap()
            .push(json!({"from":"Y", "to":"Z"}));
        let (result, _) = check(&json!({"model":m})).unwrap();
        assert!(result["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["severity"] == "error"));
    }

    #[test]
    fn check_exposes_condition_theorem_and_fixes() {
        let mut m = iv();
        m["sides"] = json!({"left":["X","Z"],"right":["Y"]});
        let (result, _) = check(&json!({"model":m})).unwrap();
        let d = result["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["code"] == "M102")
            .unwrap();
        assert!(d["theorem"].is_string());
        assert!(d["fixes"].is_array());
    }

    #[test]
    fn parse_resolves_and_returns_utf16_spans() {
        let (v, _) =
            parse(&json!({"text":"p{Y = 1} ≥ p{Unknown = 0}","start":"constraint","model":iv()}))
                .unwrap();
        let diagnostic = v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["code"] == "Q101")
            .unwrap();
        assert_eq!(diagnostic["path"], "/text");
        assert_eq!(diagnostic["span"], json!({"start":13,"end":20}));
        assert_eq!(v["ast"]["rel"]["span"], json!({"start":9,"end":10}));
        assert!(v["canonical"].is_string());
        let (bad, _) = parse(&json!({"text":"💩","start":"query"})).unwrap();
        assert_eq!(bad["diagnostics"][0]["span"], json!({"start":0,"end":2}));
        assert!(bad["ast"].is_null());
    }

    #[test]
    fn compile_error_span_is_utf16() {
        let mut m = iv();
        m["query"] = json!("p{Y = 1} + p{W = 0} ≥ 1");
        let d = compile(&json!({"model":m})).unwrap_err();
        assert!(d.iter().any(|d| d.is_error()));
        let mut m = iv();
        m["constraints"] = json!(["p{Y = 1} ≥ p{W = 0}"]);
        let ds = compile(&json!({"model":m})).unwrap_err();
        let d = ds.iter().find(|d| d.code == "Q101").unwrap();
        assert_eq!(d.span.unwrap(), co_query::Span::new(13, 14));
    }

    #[test]
    fn alternatives_are_bounded_and_truncation_is_reported() {
        let variables: Vec<Value> = (0..9)
            .map(|i| json!({"name": format!("V{i}"), "levels": 2}))
            .collect();
        let m = json!({"schema_version":"1.0.0", "variables":variables, "edges":[], "query":"p{V0 = 1}"});
        let (result, diagnostics) = compile(&json!({"model":m})).unwrap();
        assert_eq!(result["alternatives"].as_array().unwrap().len(), 128);
        assert!(diagnostics.iter().any(|d| d.code == "W200"));
    }
}
