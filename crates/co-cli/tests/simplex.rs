use assert_cmd::Command;
use serde_json::{json, Value};
use std::path::PathBuf;

fn corpus(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../corpus/cases/{name}.cobound"))
}
fn cli() -> Command {
    Command::cargo_bin("causaloptim2").unwrap()
}

#[test]
fn eval_checks_exact_simplex_and_keeps_conditional_strata_separate() {
    let dir = tempfile::tempdir().unwrap();
    let bounds = dir.path().join("bounds.json");
    let data = dir.path().join("point.json");
    cli()
        .arg("solve")
        .arg(corpus("confounded_xy"))
        .arg("--out")
        .arg(&bounds)
        .assert()
        .success();
    for (mass, valid) in [("2", false), ("1/2", false), ("1", true)] {
        std::fs::write(
            &data,
            json!({
                "p_X_0_Y_0": mass, "p_X_0_Y_1": "0", "p_X_1_Y_0": "0", "p_X_1_Y_1": "0"
            })
            .to_string(),
        )
        .unwrap();
        let out = cli()
            .arg("eval")
            .arg(&bounds)
            .arg("--data")
            .arg(&data)
            .args(["--exact", "--format", "json"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let row: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(row["rows"][0]["valid"], valid, "mass {mass}");
        assert!(row["rows"][0]["violations"].as_array().unwrap().is_empty());
        assert_eq!(
            row["rows"][0]["probability_violations"]
                .as_array()
                .unwrap()
                .is_empty(),
            valid
        );
    }
    cli()
        .arg("solve")
        .arg(corpus("iv_ate"))
        .arg("--out")
        .arg(&bounds)
        .assert()
        .success();
    let b: Value = serde_json::from_slice(&std::fs::read(&bounds).unwrap()).unwrap();
    let p: serde_json::Map<String, Value> = b["observables"]
        .as_object()
        .unwrap()
        .keys()
        .map(|s| (s.clone(), Value::String("1/4".into())))
        .collect();
    std::fs::write(&data, Value::Object(p).to_string()).unwrap();
    let out = cli()
        .arg("eval")
        .arg(&bounds)
        .arg("--data")
        .arg(&data)
        .args(["--exact", "--format", "json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let row: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(row["rows"][0]["valid"], true);
}
