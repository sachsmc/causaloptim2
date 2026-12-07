//! Versioned JSON request and response boundary.
use crate::{error, ApiResult};
use serde_json::{json, Value};

fn invoke(request: &str, f: fn(&Value) -> ApiResult) -> String {
    let result = match serde_json::from_str::<Value>(request) {
        Ok(v) if v.get("api_version").and_then(Value::as_str) == Some("1") => f(&v),
        Ok(_) => Err(error("E001", "api_version must be '1'")),
        Err(e) => Err(error("E001", format!("invalid request JSON: {e}"))),
    };
    let response = match result {
        Ok((result, diagnostics)) => {
            json!({"api_version":"1", "ok":true, "result":result, "diagnostics":diagnostics})
        }
        Err(diagnostics) => json!({"api_version":"1", "ok":false, "diagnostics":diagnostics}),
    };
    response.to_string()
}

pub fn compile(request: &str) -> String {
    invoke(request, crate::model_api::compile)
}
pub fn check(request: &str) -> String {
    invoke(request, crate::model_api::check)
}
pub fn parse(request: &str) -> String {
    invoke(request, crate::model_api::parse)
}
pub fn solve(request: &str) -> String {
    invoke(request, crate::solve_api::solve)
}
pub fn evaluate(request: &str) -> String {
    // serde_json::Value otherwise silently keeps the last duplicate member. Validate
    // recursively before parsing, without converting exact decimal tokens to floats.
    if let Err(e) = no_duplicate_members(request) {
        let diagnostics = error("E001", format!("invalid request JSON: {e}"));
        return json!({"api_version":"1", "ok":false, "diagnostics":diagnostics}).to_string();
    }
    invoke(request, crate::solve_api::evaluate)
}

fn no_duplicate_members(request: &str) -> Result<(), serde_json::Error> {
    use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};
    struct Check;
    impl<'de> DeserializeSeed<'de> for Check {
        type Value = ();
        fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
            d.deserialize_any(self)
        }
    }
    impl<'de> Visitor<'de> for Check {
        type Value = ();
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("JSON")
        }
        fn visit_bool<E: Error>(self, _: bool) -> Result<(), E> {
            Ok(())
        }
        fn visit_i64<E: Error>(self, _: i64) -> Result<(), E> {
            Ok(())
        }
        fn visit_u64<E: Error>(self, _: u64) -> Result<(), E> {
            Ok(())
        }
        fn visit_f64<E: Error>(self, _: f64) -> Result<(), E> {
            Ok(())
        }
        fn visit_str<E: Error>(self, _: &str) -> Result<(), E> {
            Ok(())
        }
        fn visit_string<E: Error>(self, _: String) -> Result<(), E> {
            Ok(())
        }
        fn visit_unit<E: Error>(self) -> Result<(), E> {
            Ok(())
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
            while seq.next_element_seed(Check)?.is_some() {}
            Ok(())
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
            let mut seen = std::collections::BTreeSet::new();
            while let Some(key) = map.next_key::<String>()? {
                if !seen.insert(key.clone()) {
                    return Err(A::Error::custom(format!("duplicate member {key:?}")));
                }
                map.next_value_seed(Check)?;
            }
            Ok(())
        }
    }
    let mut d = serde_json::Deserializer::from_str(request);
    Check.deserialize(&mut d)?;
    d.end()
}
pub fn evaluate_with_parameters(request: &str) -> String {
    invoke(request, crate::parameter_api::single)
}
pub fn evaluate_parameter_grid(request: &str) -> String {
    invoke(request, crate::parameter_api::grid)
}
pub fn export(request: &str) -> String {
    invoke(request, crate::solve_api::export)
}
pub fn explain_data(request: &str) -> String {
    invoke(request, crate::explain_api::explain_data)
}
pub fn certificates(request: &str) -> String {
    invoke(request, crate::explain_api::certificates)
}
pub fn covariates(request: &str) -> String {
    match serde_json::from_str::<Value>(request) {
        Ok(v) if v.get("api_version").and_then(Value::as_str) == Some("1") => {
            co_cov::api::covariates(request, &co_bounds::CddBackend)
        }
        _ => invoke(request, |_| unreachable!()),
    }
}
pub fn version(request: &str) -> String {
    invoke(request, |_v| {
        Ok((
            json!({"engine_version":env!("CARGO_PKG_VERSION"),"schema_versions":{"cobound":"1.2.0","bound_result":"1.4.0"},"backends":["cddlib"],"api_version":"1"}),
            vec![],
        ))
    })
}
