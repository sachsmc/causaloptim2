//! The canonical model JSON and the model hash (`spec/README.md` §4): presentation (metadata,
//! layout, labels, descriptions, declaration order, whitespace in strings) is ignored; the
//! result is serialised per RFC 8785 (JCS) and hashed with SHA-256.

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use co_model::CoboundFile;

/// Why the canonical model could not be built (a query or constraint does not parse).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HashError(pub String);

impl std::fmt::Display for HashError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for HashError {}

fn sorted_pairs(it: impl Iterator<Item = (String, String)>) -> Value {
    let mut v: Vec<(String, String)> = it.collect();
    v.sort();
    v.dedup();
    Value::Array(v.into_iter().map(|(a, b)| json!([a, b])).collect())
}

/// Sort an array of strings and remove duplicates (other values are left alone).
fn sorted_names(v: &mut Value) {
    if let Value::Array(a) = v {
        if a.iter().all(Value::is_string) {
            a.sort_by(|x, y| x.as_str().cmp(&y.as_str()));
            a.dedup();
        }
    }
}

/// Sort an array by the JCS form of its elements and remove duplicates.
fn sorted_by_jcs(v: &mut Value) {
    if let Value::Array(a) = v {
        let mut keyed: Vec<(String, Value)> = a.drain(..).map(|x| (jcs(&x), x)).collect();
        keyed.sort_by(|x, y| x.0.cmp(&y.0));
        keyed.dedup_by(|x, y| x.0 == y.0);
        a.extend(keyed.into_iter().map(|(_, x)| x));
    }
}

/// The canonical observation object (`spec/README.md` §4, schema 1.1): `description`s dropped
/// (top level, tables, arms), the name lists `variables` and `observe` sorted, and the lists
/// `tables`, `cells`, `missing_cells` and `arms` sorted by the JCS form of their elements and
/// deduplicated. Joint and selection objects (schema 1.0) are unchanged by this.
fn canonical_observation(mut obs: Value) -> Value {
    let Value::Object(m) = &mut obs else {
        return obs;
    };
    m.remove("description");
    for key in ["tables", "arms"] {
        if let Some(Value::Array(items)) = m.get_mut(key) {
            for it in items.iter_mut() {
                if let Value::Object(o) = it {
                    o.remove("description");
                    for names in ["variables", "observe"] {
                        if let Some(v) = o.get_mut(names) {
                            sorted_names(v);
                        }
                    }
                    if let Some(v) = o.get_mut("missing_cells") {
                        sorted_by_jcs(v);
                    }
                }
            }
        }
    }
    for key in ["tables", "cells", "arms"] {
        if let Some(v) = m.get_mut(key) {
            sorted_by_jcs(v);
        }
    }
    obs
}

/// The canonical model object of a `.cobound` document.
pub fn canonical_model(doc: &CoboundFile) -> Result<Value, HashError> {
    let mut vars: Vec<(String, i64)> = doc
        .variables
        .iter()
        .map(|v| (v.name.clone(), v.levels))
        .collect();
    vars.sort();
    let variables: Vec<Value> = vars
        .into_iter()
        .map(|(n, l)| json!({"name": n, "levels": l}))
        .collect();
    let edges = sorted_pairs(doc.edges.iter().map(|e| (e.from.clone(), e.to.clone())));
    let mono = sorted_pairs(
        doc.monotone_edges
            .iter()
            .map(|e| (e.from.clone(), e.to.clone())),
    );
    let mut latent: Vec<Vec<String>> = doc
        .latent_sets
        .iter()
        .map(|s| {
            let mut m = s.members.clone();
            m.sort();
            m
        })
        .collect();
    latent.sort();
    latent.dedup();
    let observation = match &doc.observation {
        None => json!({"regime": "joint"}),
        Some(o) => {
            let mut m: Map<String, Value> = o.fields.clone();
            m.insert("regime".into(), Value::String(o.regime.clone()));
            canonical_observation(Value::Object(m))
        }
    };
    let mut constraints: Vec<String> = Vec::new();
    for (i, c) in doc.constraints.iter().enumerate() {
        let ast = co_query::parse_constraint(c).map_err(|d| {
            HashError(format!(
                "constraint {i} does not parse: {}",
                d.first().map_or(String::new(), |d| d.message.clone())
            ))
        })?;
        constraints.push(ast.to_string());
    }
    constraints.sort();
    constraints.dedup();
    let query = match &doc.query {
        None => Value::Null,
        Some(q) => Value::String(
            co_query::parse_query(q)
                .map_err(|d| {
                    HashError(format!(
                        "query does not parse: {}",
                        d.first().map_or(String::new(), |d| d.message.clone())
                    ))
                })?
                .to_string(),
        ),
    };
    let mut params: Vec<(String, String, String)> = doc
        .parameters
        .iter()
        .map(|p| (p.name.clone(), p.lower.clone(), p.upper.clone()))
        .collect();
    params.sort();
    let parameters: Vec<Value> = params
        .into_iter()
        .map(|(n, l, u)| json!({"name": n, "lower": l, "upper": u}))
        .collect();
    let mut model = Map::new();
    model.insert("model_format".into(), json!(1));
    model.insert("variables".into(), Value::Array(variables));
    model.insert("edges".into(), edges);
    model.insert("latent_sets".into(), json!(latent));
    model.insert("monotone_edges".into(), mono);
    model.insert("observation".into(), observation);
    model.insert("constraints".into(), json!(constraints));
    model.insert("query".into(), query);
    model.insert("parameters".into(), Value::Array(parameters));
    if let Some(s) = &doc.sides {
        let mut l = s.left.clone();
        l.sort();
        let mut r = s.right.clone();
        r.sort();
        model.insert("sides".into(), json!({"left": l, "right": r}));
    }
    Ok(Value::Object(model))
}

/// RFC 8785 serialisation for the value types of the canonical model (objects with sorted
/// keys, arrays, strings, integers, booleans, null; no floats). Independent of serde_json's
/// map ordering features.
pub fn jcs(v: &Value) -> String {
    let mut out = String::new();
    write_jcs(v, &mut out);
    out
}

fn write_jcs(v: &Value, out: &mut String) {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            // JCS sorts by UTF-16 code units; for the ASCII keys used here this equals byte order.
            keys.sort();
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(k).expect("string"));
                out.push(':');
                write_jcs(&m[*k], out);
            }
            out.push('}');
        }
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_jcs(x, out);
            }
            out.push(']');
        }
        other => out.push_str(&serde_json::to_string(other).expect("scalar")),
    }
}

/// `"sha256:" + hex(SHA-256(JCS(canonical model)))`.
pub fn model_hash(doc: &CoboundFile) -> Result<String, HashError> {
    let bytes = jcs(&canonical_model(doc)?);
    let digest = Sha256::digest(bytes.as_bytes());
    let mut s = String::from("sha256:");
    for b in digest {
        s.push_str(&format!("{b:02x}"));
    }
    Ok(s)
}

/// The canonical model object of an embedded `.cobound` document held as a JSON value
/// (bound-result schema 1.4, top-level `model`).
///
/// The value is parsed as a [`CoboundFile`] and canonicalised exactly as
/// [`canonical_model`], so presentation (metadata, layout, labels, descriptions,
/// declaration order, whitespace in strings) does not affect the result and
/// [`model_hash_value`] agrees with [`model_hash`] on the same document.
pub fn canonical_model_value(model: &Value) -> Result<Value, HashError> {
    let doc: CoboundFile = serde_json::from_value(model.clone()).map_err(|e| {
        HashError(format!(
            "the embedded model is not a valid .cobound document: {e}"
        ))
    })?;
    canonical_model(&doc)
}

/// `"sha256:" + hex(SHA-256(JCS(canonical model)))` of an embedded `.cobound` JSON value.
///
/// This is the hash a bound result with an embedded `model` (schema 1.4) must record in
/// `provenance.model_hash`; [`BoundResult::validate`] re-computes it on every read path.
pub fn model_hash_value(model: &Value) -> Result<String, HashError> {
    let bytes = jcs(&canonical_model_value(model)?);
    let digest = Sha256::digest(bytes.as_bytes());
    let mut s = String::from("sha256:");
    for b in digest {
        s.push_str(&format!("{b:02x}"));
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn balke_pearl_example_hash_matches_spec() {
        let text =
            std::fs::read_to_string(repo().join("spec/examples/balke-pearl.cobound")).unwrap();
        let doc: CoboundFile = serde_json::from_str(&text).unwrap();
        assert_eq!(
            model_hash(&doc).unwrap(),
            "sha256:5207d63fe39b2482c6d14d534520b29283c5583a2d5bc455ab7260ea36ef0ca8"
        );
    }

    #[test]
    fn presentation_does_not_change_the_hash() {
        let a = r#"{"schema_version":"1.0.0","variables":[{"name":"X","levels":2},{"name":"Y","levels":2}],
            "edges":[{"from":"X","to":"Y"}],"latent_sets":[{"members":["Y","X"],"name":"U"}],"query":"p{Y(X=1)=1}"}"#;
        let b = r#"{"schema_version":"1.0.0","metadata":{"title":"t"},"variables":[{"name":"Y","levels":2,"labels":["n","y"]},{"name":"X","levels":2}],
            "edges":[{"from":"X","to":"Y"},{"from":"X","to":"Y"}],"latent_sets":[{"members":["X","Y"]}],"query":"p{ Y( X = 1 ) = 1 }"}"#;
        let ha = model_hash(&serde_json::from_str(a).unwrap()).unwrap();
        let hb = model_hash(&serde_json::from_str(b).unwrap()).unwrap();
        assert_eq!(ha, hb);
    }

    #[test]
    fn embedded_value_hash_agrees_with_document_hash_and_ignores_presentation() {
        let a: Value = serde_json::from_str(
            r#"{"schema_version":"1.0.0","variables":[{"name":"X","levels":2},{"name":"Y","levels":2}],
            "edges":[{"from":"X","to":"Y"}],"latent_sets":[{"members":["Y","X"],"name":"U"}],"query":"p{Y(X=1)=1}"}"#,
        )
        .unwrap();
        let b: Value = serde_json::from_str(
            r#"{"schema_version":"1.0.0","metadata":{"title":"t"},"layout":{"nodes":{"X":{"x":1}}},
            "variables":[{"name":"Y","levels":2,"labels":["n","y"],"description":"d"},{"name":"X","levels":2}],
            "edges":[{"from":"X","to":"Y"},{"from":"X","to":"Y"}],"latent_sets":[{"members":["X","Y"]}],
            "query":"p{ Y( X = 1 ) = 1 }"}"#,
        )
        .unwrap();
        let doc: CoboundFile = serde_json::from_value(a.clone()).unwrap();
        assert_eq!(model_hash(&doc).unwrap(), model_hash_value(&a).unwrap());
        assert_eq!(model_hash_value(&a).unwrap(), model_hash_value(&b).unwrap());
        assert_eq!(
            canonical_model_value(&a).unwrap(),
            canonical_model_value(&b).unwrap()
        );
    }

    #[test]
    fn embedded_value_hash_rejects_a_non_cobound_value() {
        assert!(model_hash_value(&json!({"foo": 1})).is_err());
        assert!(model_hash_value(&Value::Null).is_err());
        assert!(model_hash_value(&json!("not a model")).is_err());
    }
}
