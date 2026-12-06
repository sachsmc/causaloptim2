use std::collections::BTreeMap;

use co_bounds::num::parse_lenient;
use co_bounds::{evaluate, solve, BoundResult, CddBackend, SolveOptions};
use co_model::Model;
use extendr_api::prelude::*;

/// Solve a .cobound model given as a file path or as JSON text.
///
/// Returns the bound result as pretty-printed JSON (bound-result schema
/// version 1.0.0). The file-path check looks for an existing path;
/// otherwise the input is treated as JSON text.
///
/// @export
#[extendr]
fn solve_cobound_rs(path_or_json: String) -> Result<String, String> {
    let model = if std::path::Path::new(&path_or_json).exists() {
        Model::from_path(&path_or_json).map_err(|e| format!("{e:?}"))?
    } else {
        Model::from_json_str(&path_or_json).map_err(|e| format!("{e:?}"))?
    };
    let solved =
        solve(&model, &SolveOptions::default(), &CddBackend).map_err(|e| e.to_string())?;
    Ok(solved.result.to_json_pretty())
}

/// Evaluate bounds at a probability distribution.
///
/// `bounds_json` is the JSON output of `solve_cobound_rs`; `probs` is a named
/// numeric vector in R (observable symbol -> probability). Returns JSON with
/// exact rationals as "p/q" strings.
///
/// @export
#[extendr]
fn evaluate_bounds_rs(bounds_json: String, probs: Robj) -> Result<String, String> {
    let b =
        BoundResult::from_json_str(&bounds_json).map_err(|e| format!("invalid bounds: {e}"))?;
    let list = probs
        .as_list()
        .ok_or_else(|| "probs must be a named numeric vector or list".to_string())?;
    let mut p = BTreeMap::new();
    for (name, v) in list.iter() {
        if name.is_empty() {
            return Err("probs must be fully named".to_string());
        }
        // Character rationals ("p/q" or decimal) are parsed exactly;
        // numerics are read as exact decimals (0.1 -> 1/10).
        let q = if let Some(s) = v.as_str() {
            parse_lenient(s).map_err(|e| format!("probs entry {name:?}: {e}"))?
        } else if let Some(r) = v.as_real_vector() {
            if r.len() != 1 {
                return Err(format!("probs entry {name:?} must have length 1"));
            }
            parse_lenient(&format!("{}", r[0]))
                .map_err(|e| format!("probs entry {name:?}: {e}"))?
        } else if let Some(i) = v.as_integer_vector() {
            if i.len() != 1 {
                return Err(format!("probs entry {name:?} must have length 1"));
            }
            parse_lenient(&format!("{}", i[0]))
                .map_err(|e| format!("probs entry {name:?}: {e}"))?
        } else {
            return Err(format!(
                "probs entry {name:?} must be numeric or a rational string"
            ));
        };
        p.insert(name.to_string(), q);
    }
    let row = evaluate(&b, &p)?;
    Ok(serde_json::to_string(&row.to_json(true)).map_err(|e| e.to_string())?)
}

// Macro to generate exports.
// This ensures exported functions are registered with R.
// See corresponding C code in `entrypoint.c`.
extendr_module! {
    mod causaloptim2;
    fn solve_cobound_rs;
    fn evaluate_bounds_rs;
}
