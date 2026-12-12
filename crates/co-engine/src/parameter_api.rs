//! Exact parameter-point and grid evaluation at the JSON boundary.
use std::collections::BTreeMap;

use co_bounds::{
    eval,
    num::{self, Q},
    BoundResult,
};
use serde_json::{json, Value};

use crate::{error, ApiResult};

type Point = BTreeMap<String, Q>;

fn common(
    req: &Value,
    point_field: &str,
) -> Result<(BoundResult, Point, bool), Vec<co_lp::Diagnostic>> {
    let invalid = |message: String| error("invalid_request", message);
    let obj = req
        .as_object()
        .ok_or_else(|| invalid("request must be an object".into()))?;
    for key in obj.keys() {
        if ![
            "api_version",
            "job_id",
            "bounds",
            "probabilities",
            point_field,
            "exact",
        ]
        .contains(&key.as_str())
        {
            return Err(invalid(format!("unknown request field {key:?}")));
        }
    }
    let bounds = obj
        .get("bounds")
        .ok_or_else(|| invalid("bounds is required".into()))?;
    let bounds = BoundResult::from_json_str(&bounds.to_string())
        .map_err(|e| invalid(format!("invalid bounds: {e}")))?;
    if bounds.joint_domain.is_none() {
        return Err(invalid(
            "bounds must be a parameterized result with a joint domain".into(),
        ));
    }
    let probabilities = obj
        .get("probabilities")
        .ok_or_else(|| invalid("probabilities is required".into()))?;
    let input = parse_map(probabilities).map_err(invalid)?;
    let mut p = Point::new();
    for (name, value) in input {
        let symbol = bounds
            .observables
            .resolve(&name)
            .ok_or_else(|| invalid(format!("unknown observable {name:?}")))?;
        if p.insert(symbol.to_string(), value).is_some() {
            return Err(invalid(format!("observable {symbol} given twice")));
        }
    }
    if p.len() != bounds.observables.0.len()
        || bounds
            .observables
            .symbols()
            .any(|name| !p.contains_key(name))
    {
        return Err(invalid("missing or unknown observable".into()));
    }
    let exact = match obj.get("exact") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| invalid("exact must be a boolean".into()))?,
    };
    Ok((bounds, p, exact))
}

fn parse_map(value: &Value) -> Result<Point, String> {
    let map = value
        .as_object()
        .ok_or("expected an object mapping names to values")?;
    map.iter()
        .map(|(name, value)| {
            let number = match value {
                // Decimal notation is user input, not a serialized bound-result rational.
                // Keep integer and fraction strings canonical as specified by the wire
                // contract, while extending it to exact finite decimal notation.
                Value::String(s) if !s.contains('/') && s.contains(['.', 'e', 'E']) => {
                    num::parse_lenient(s)
                }
                Value::String(s) => num::parse_canonical(s),
                Value::Number(n) => num::parse_lenient(&n.to_string()),
                other => Err(format!(
                    "expected a number or a rational string, got {other}"
                )),
            }?;
            Ok((name.clone(), number))
        })
        .collect()
}

fn point_error(message: String) -> (&'static str, String) {
    (
        if message == "infeasible joint point" {
            "infeasible"
        } else {
            "invalid"
        },
        message,
    )
}

pub(crate) fn single(req: &Value) -> ApiResult {
    let (bounds, p, exact) = common(req, "parameters")?;
    let point = req
        .get("parameters")
        .ok_or_else(|| error("invalid", "parameters is required"))?;
    let theta = parse_map(point).map_err(|e| error("invalid", e))?;
    let row = eval::evaluate_with_parameters(&bounds, &p, &theta).map_err(|e| {
        let (code, message) = point_error(e);
        error(code, message)
    })?;
    Ok((row.to_json(exact), vec![]))
}

pub(crate) fn grid(req: &Value) -> ApiResult {
    let (bounds, p, exact) = common(req, "points")?;
    let points = req
        .get("points")
        .and_then(Value::as_array)
        .ok_or_else(|| error("invalid_request", "points must be an array"))?;
    // Parse each point separately, preserving its position even when parsing fails.
    let parsed: Vec<_> = points.iter().map(parse_map).collect();
    let valid: Vec<_> = parsed
        .iter()
        .filter_map(|p| p.as_ref().ok().cloned())
        .collect();
    let mut evaluated = eval::evaluate_parameter_grid(&bounds, &p, &valid).into_iter();
    let points: Vec<_> = parsed.into_iter().enumerate().map(|(index, point)| {
        let result = match point {
            Ok(_) => evaluated.next().expect("one result per parsed point"),
            Err(e) => Err(e),
        };
        match result {
            Ok(row) => json!({"index": index, "result": row.to_json(exact), "error": null}),
            Err(message) => {
                let (code, message) = point_error(message);
                json!({"index": index, "result": null, "error": {"code": code, "message": message}})
            }
        }
    }).collect();
    Ok((json!({"points": points}), vec![]))
}
