//! CLI integration tests (`assert_cmd`): `solve`, `check`, `eval`, `matrices`, and the error
//! paths (rejected models, unreadable files, bad data).

use std::path::PathBuf;

use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::Value;

fn corpus(case: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../corpus/cases/{case}.cobound"))
}

fn cli() -> Command {
    Command::cargo_bin("causaloptim2").unwrap()
}

#[test]
fn gen_rejects_impossible_options_instead_of_silently_relaxing_them() {
    for args in [
        vec!["gen", "--max-p", "3"],
        vec!["gen", "--min-vars", "6", "--max-p", "16"],
        vec!["gen", "--max-q", "4097"],
        vec!["gen", "--max-levels", "5"],
        vec!["gen", "--count", "0"],
        vec!["gen", "--seed", "18446744073709551615", "--count", "2"],
        vec!["gen", "--max-vars", "2", "--template", "nested"],
    ] {
        cli()
            .args(args)
            .assert()
            .code(3)
            .stderr(predicate::str::is_empty().not());
    }
}

fn solve_json(case: &str) -> Value {
    let out = cli().args(["solve"]).arg(corpus(case)).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn solve_json_is_a_valid_bound_result() {
    let v = solve_json("iv_ate");
    assert_eq!(v["schema_version"], "1.0.0");
    assert_eq!(v["lower"]["kind"], "max");
    assert_eq!(v["lower"]["terms"].as_array().unwrap().len(), 8);
    assert_eq!(v["upper"]["terms"].as_array().unwrap().len(), 8);
    assert_eq!(v["observable_constraints"].as_array().unwrap().len(), 4);
    assert_eq!(v["sharpness"]["label"], "sharp");
    assert!(v["provenance"]["model_hash"]
        .as_str()
        .unwrap()
        .starts_with("sha256:"));
    // the library reads it back
    co_bounds::BoundResult::from_json_str(&v.to_string()).unwrap();
}

#[test]
fn sensitivity_solve_and_evaluate_json() {
    let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../co-bounds/tests/data");
    let dir = tempfile::tempdir().unwrap();
    let bounds = dir.path().join("bounds.json");
    cli()
        .arg("solve")
        .arg(data_dir.join("iv_sensitivity.cobound"))
        .arg("--out")
        .arg(&bounds)
        .assert()
        .success();
    let out = cli()
        .arg("eval")
        .arg(&bounds)
        .arg("--data")
        .arg(data_dir.join("iv_sensitivity.data.json"))
        .args(["--exact", "--format", "json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["rows"][0]["lower"], "-1/2");
    assert_eq!(v["rows"][0]["upper"], "1/2");

    let result =
        co_bounds::BoundResult::from_json_str(&std::fs::read_to_string(&bounds).unwrap()).unwrap();
    let reasons = &result.sharpness.reasons;
    assert!(reasons.iter().any(|r| r.code == "parameters_pointwise"
        && r.theorem.as_deref() == Some("CausalOptim.Bound.dual_certificate_le_lowerBound")
        && r.message.contains("upperBound_le_dual_certificate")
        && r.message.contains("not verified")));
    assert!(reasons
        .iter()
        .filter(|r| r.theorem.is_some() && r.code != "parameters_pointwise")
        .all(|r| r.message.contains("pointwise certificate theorems")));

    let data = std::fs::read_to_string(data_dir.join("iv_sensitivity.data.json")).unwrap();
    let input = dir.path().join("input.json");
    for (delta, success) in [
        ("1", true),
        ("1e0", true),
        ("0.5", true),
        ("1.00000000000000001", false),
        ("\"1.00000000000000001\"", false),
    ] {
        std::fs::write(
            &input,
            data.replace("\"delta\": \"1\"", &format!("\"delta\": {delta}")),
        )
        .unwrap();
        let out = cli()
            .arg("eval")
            .arg(&bounds)
            .arg("--data")
            .arg(&input)
            .output()
            .unwrap();
        assert_eq!(
            out.status.success(),
            success,
            "delta {delta}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        if !success {
            assert!(String::from_utf8_lossy(&out.stderr).contains("infeasible joint point"));
        }
    }
    let precise = data.replace("\"1/4\"", "0.25000000000000001");
    let parsed: Value = serde_json::from_str(&precise).unwrap();
    let distributions = co_bounds::eval::distributions_from_json(&result, &parsed).unwrap();
    assert_eq!(
        co_bounds::num::to_string(&distributions[0]["p_X_0_Y_0__Z_0"]),
        "25000000000000001/100000000000000000"
    );
    std::fs::write(&input, precise).unwrap();
    cli()
        .arg("eval")
        .arg(&bounds)
        .arg("--data")
        .arg(&input)
        .assert()
        .success()
        .stderr(predicate::str::contains("W402"));
    cli()
        .arg("eval")
        .arg(&bounds)
        .arg("--data")
        .arg(&input)
        .args(["--prob-tol", "0"])
        .assert()
        .code(3)
        .stderr(predicate::str::contains("infeasible joint point"));
}

#[cfg(feature = "lrs")]
#[test]
fn sensitivity_cli_backend_overrides_and_redundancy() {
    let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../co-bounds/tests/data");
    let dir = tempfile::tempdir().unwrap();
    for (backend, library) in [("cdd", "cddlib"), ("lrs", "lrslib")] {
        for redundancy in ["none", "duplicates", "full"] {
            let bounds = dir.path().join(format!("{backend}-{redundancy}.json"));
            cli()
                .arg("solve")
                .arg(data_dir.join("iv_sensitivity.cobound"))
                .args(["--backend", backend, "--redundancy", redundancy])
                .arg("--out")
                .arg(&bounds)
                .assert()
                .success();
            let result: Value = serde_json::from_slice(&std::fs::read(&bounds).unwrap()).unwrap();
            assert_eq!(result["provenance"]["backend"], library);
            assert_eq!(result["provenance"]["options"]["redundancy"], redundancy);
            let out = cli()
                .arg("eval")
                .arg(&bounds)
                .arg("--data")
                .arg(data_dir.join("iv_sensitivity.data.json"))
                .args(["--exact", "--format", "json"])
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let value: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(value["rows"][0]["lower"], "-1/2");
            assert_eq!(value["rows"][0]["upper"], "1/2");
        }
    }
}

#[test]
fn solve_text_and_out_file() {
    cli()
        .args(["solve", "--format", "text"])
        .arg(corpus("iv_ate"))
        .assert()
        .success()
        .stdout(predicate::str::contains("Lower bound = MAX {"))
        .stdout(predicate::str::contains("Upper bound = MIN {"))
        .stdout(predicate::str::contains("p[X=0,Y=1|Z=0]"))
        .stdout(predicate::str::contains("Sharpness: sharp"));
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("iv.bound.json");
    cli()
        .args(["solve"])
        .arg(corpus("confounded_xy"))
        .arg("--out")
        .arg(&out)
        .assert()
        .success()
        .stdout(predicate::str::is_empty());
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(v["lower"]["terms"].as_array().unwrap().len(), 1);
}

#[test]
fn solve_path_completion_case_equals_explicit() {
    let a = solve_json("med_xleft_implicit");
    let b = solve_json("med_xleft_explicit");
    assert_eq!(a["lower"], b["lower"]);
    assert_eq!(a["upper"], b["upper"]);
    assert_eq!(a["query_expanded"], b["query_expanded"]);
}

#[test]
fn solve_rejected_model_prints_diagnostics() {
    cli()
        .args(["solve", "--format", "text"])
        .arg(corpus("iv_contaminated"))
        .assert()
        .code(1)
        .stderr(predicate::str::contains("error[Q120] /query"));
    let out = cli()
        .args(["solve"])
        .arg(corpus("iv_treated_nonlinear"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["diagnostics"][0]["code"], "Q120");
    assert_eq!(v["diagnostics"][0]["severity"], "error");
}

#[test]
fn invalid_cobound_and_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad.cobound");
    std::fs::write(
        &bad,
        r#"{"schema_version": "1.0.0", "variables": [{"name": "X", "levels": 2}], "edges": [{"from": "X", "to": "Y"}]}"#,
    )
    .unwrap();
    cli()
        .args(["check"])
        .arg(&bad)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("error[M"));
    cli()
        .args(["solve"])
        .arg(dir.path().join("nope.cobound"))
        .assert()
        .code(3)
        .stderr(predicate::str::contains("cannot read"));
    cli().args(["solve"]).assert().code(2);
}

#[test]
fn check_reports_sides_only_r_and_size() {
    cli()
        .args(["check"])
        .arg(corpus("iv_med_implicit"))
        .assert()
        .success()
        .stdout(predicate::str::contains("Sides: left {Z}, right {M, X, Y}"))
        .stdout(predicate::str::contains(
            "OnlyR /query term 0: holds (p{Y(M(X = 1), X = 1) = 1})",
        ))
        .stdout(predicate::str::contains(
            "256 response types (44 after merging)",
        ));
    let out = cli()
        .args(["check", "--format", "json"])
        .arg(corpus("iv_ate"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["sides"]["left"], serde_json::json!(["Z"]));
    assert_eq!(v["size"]["n_observables"], 8);
    assert_eq!(v["only_r"][0]["holds"], true);
    cli()
        .args(["check"])
        .arg(corpus("iv_contaminated"))
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Q120"));
}

fn relaxation_case(case: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../corpus/relaxation/{case}.cobound"))
}

#[test]
fn check_and_solve_report_the_relaxation() {
    // Bellot's mediated chain: enlarged outcome side, right-side confounding added.
    cli()
        .args(["check"])
        .arg(relaxation_case("bellot_mediated_chain"))
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Guarantee: valid; sharpness not guaranteed (Corollary 2)",
        ))
        .stdout(predicate::str::contains(
            "outcome side enlarged by W, X (smallest admissible outcome side {Y})",
        ))
        .stdout(predicate::str::contains(
            "added confounding (outcome side): {W, Y}",
        ))
        .stdout(predicate::str::contains(
            "assumption not used: X and Y have no unmeasured common cause",
        ))
        .stdout(predicate::str::contains("reason [r_confounding_added]"));
    // Two independent instruments: sharp, with the left-side note.
    cli()
        .args(["check"])
        .arg(relaxation_case("bellot_two_ivs"))
        .assert()
        .success()
        .stdout(predicate::str::contains("Guarantee: sharp (Prop. 4)"))
        .stdout(predicate::str::contains(
            "added confounding (conditioning side): {Z1, Z2}",
        ))
        .stdout(predicate::str::contains("note [l_confounding_added]"));
    // A model inside the class: nothing relaxed.
    cli()
        .args(["check"])
        .arg(corpus("iv_ate"))
        .assert()
        .success()
        .stdout(predicate::str::contains("Guarantee: sharp (Prop. 4)"))
        .stdout(predicate::str::contains("Relaxation: none"));
    // JSON: check and solve carry the report; solve uses schema 1.3 only when relaxed.
    let out = cli()
        .args(["check", "--format", "json"])
        .arg(relaxation_case("bellot_pair_chain_pns"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["relaxation"]["label"], "valid_not_guaranteed_sharp");
    assert_eq!(
        v["relaxation"]["dropped_assumptions"][1]["kind"],
        "independent_latents"
    );
    let out = cli()
        .args(["solve"])
        .arg(relaxation_case("bellot_pair_chain_pns"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let b: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(b["schema_version"], "1.3.0");
    assert_eq!(b["sharpness"]["label"], "valid_not_guaranteed_sharp");
    assert_eq!(
        b["relaxation"]["summary"],
        "valid; sharpness not guaranteed (Corollary 2)"
    );
    assert!(solve_json("iv_ate").get("relaxation").is_none());
    cli()
        .args(["solve", "--format", "text"])
        .arg(relaxation_case("bellot_pair_chain_pns"))
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Relaxation: valid; sharpness not guaranteed (Corollary 2)",
        ));
}

fn bounds_file(dir: &tempfile::TempDir) -> PathBuf {
    let p = dir.path().join("iv.bound.json");
    cli()
        .args(["solve"])
        .arg(corpus("iv_ate"))
        .arg("--out")
        .arg(&p)
        .assert()
        .success();
    p
}

#[test]
fn eval_probabilities_csv_and_counts_json() {
    let dir = tempfile::tempdir().unwrap();
    let b = bounds_file(&dir);
    // one scenario per row; display-form and identifier headers mixed
    let csv = dir.path().join("p.csv");
    std::fs::write(
        &csv,
        "p_X_0_Y_0__Z_0,p_X_1_Y_0__Z_0,p_X_0_Y_1__Z_0,p_X_1_Y_1__Z_0,p_X_0_Y_0__Z_1,p_X_1_Y_0__Z_1,p_X_0_Y_1__Z_1,\"p[X=1,Y=1|Z=1]\"\n\
         0.3,0.05,0.1,0.55,0.2,0.1,0.2,0.5\n\
         1,0,0,0,0,0,1,0\n",
    )
    .unwrap();
    let out = cli()
        .args(["eval"])
        .arg(&b)
        .arg("--data")
        .arg(&csv)
        .arg("--exact")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let rows = v["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["valid"], true);
    // the second scenario violates the IV inequalities (test-certification.R:169-176)
    assert_eq!(rows[1]["valid"], false);
    assert!(!rows[1]["violations"].as_array().unwrap().is_empty());
    assert_eq!(rows[1]["lower"], "1");
    assert_eq!(rows[1]["upper"], "-1");
    let lower0 = rows[0]["lower"].as_str().unwrap().to_string();

    // the same distribution as counts (JSON) and as a contingency table (CSV)
    let counts = dir.path().join("counts.json");
    std::fs::write(
        &counts,
        r#"{"counts": {"variables": ["Z", "X", "Y"], "rows": [[0,0,0,30],[0,1,0,5],[0,0,1,10],[0,1,1,55],[1,0,0,20],[1,1,0,10],[1,0,1,20],[1,1,1,50]]}}"#,
    )
    .unwrap();
    let out = cli()
        .args(["eval"])
        .arg(&b)
        .arg("--data")
        .arg(&counts)
        .arg("--exact")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["rows"][0]["lower"].as_str().unwrap(), lower0);
    let table = dir.path().join("table.csv");
    std::fs::write(
        &table,
        "Z,X,Y,n\n0,0,0,30\n0,1,0,5\n0,0,1,10\n0,1,1,55\n1,0,0,20\n1,1,0,10\n1,0,1,20\n1,1,1,50\n",
    )
    .unwrap();
    cli()
        .args(["eval", "--format", "text"])
        .arg(&b)
        .arg("--data")
        .arg(&table)
        .assert()
        .success()
        .stdout(predicate::str::contains("row 0: ["))
        .stdout(predicate::str::contains("lower term"));
    // numbers by default
    let out = cli()
        .args(["eval"])
        .arg(&b)
        .arg("--data")
        .arg(&counts)
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["rows"][0]["lower"].is_number());
}

#[test]
fn eval_rejects_bad_input() {
    let dir = tempfile::tempdir().unwrap();
    let b = bounds_file(&dir);
    let bad = dir.path().join("bad.csv");
    std::fs::write(&bad, "Z,X,W\n0,0,0\n").unwrap();
    cli()
        .args(["eval"])
        .arg(&b)
        .arg("--data")
        .arg(&bad)
        .assert()
        .code(3)
        .stderr(predicate::str::contains("no column Y"));
    // a bound file that is not a valid bound result
    let notb = dir.path().join("x.json");
    std::fs::write(&notb, r#"{"schema_version": "1.0.0"}"#).unwrap();
    cli()
        .args(["eval"])
        .arg(&notb)
        .arg("--data")
        .arg(&bad)
        .assert()
        .code(3)
        .stderr(predicate::str::contains("invalid bound result"));
}

#[test]
fn matrices_json_and_csv() {
    let out = cli()
        .args(["matrices"])
        .arg(corpus("iv_monotone"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["P"]["rows"].as_array().unwrap().len(), 8);
    assert_eq!(v["P_full"]["columns_1x"].as_array().unwrap().len(), 12);
    assert!(v["dual"]["lower"]["hrep"].as_array().unwrap().len() >= 12);
    assert_eq!(
        v["dual"]["lower"]["vertices"].as_array().unwrap().len(),
        v["dual"]["lower"]["term_of_vertex"]
            .as_array()
            .unwrap()
            .len()
    );
    assert!(v["observable_constraints"]["hrep"].is_array());
    assert!(v["response_types"]["types"].is_array());

    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path().join("m");
    cli()
        .args(["matrices", "--format", "csv", "--out"])
        .arg(&out_dir)
        .arg(corpus("iv_monotone"))
        .assert()
        .success();
    let p = std::fs::read_to_string(out_dir.join("P.csv")).unwrap();
    assert!(p.starts_with("observable,"));
    assert_eq!(p.lines().count(), 9);
    for f in [
        "P_full.csv",
        "alpha.csv",
        "response_types.csv",
        "dual_lower_hrep.csv",
        "dual_upper_vertices.csv",
        "observable_hrep.csv",
    ] {
        assert!(out_dir.join(f).exists(), "{f}");
    }
    cli()
        .args(["matrices", "--format", "csv"])
        .arg(corpus("iv_monotone"))
        .assert()
        .code(3)
        .stderr(predicate::str::contains("--out"));
}

#[test]
fn help_lists_the_subcommands() {
    cli()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("solve"))
        .stdout(predicate::str::contains("check"))
        .stdout(predicate::str::contains("eval"))
        .stdout(predicate::str::contains("matrices"))
        .stdout(predicate::str::contains("export"))
        .stdout(predicate::str::contains("verify"));
}

#[test]
fn solve_with_certificates_and_verify() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("iv.bound.json");
    // --omit-model: the certificate round-trip below reads the result with the core reader.
    cli()
        .args(["solve", "--certificates", "--omit-model"])
        .arg(corpus("iv_ate"))
        .arg("--out")
        .arg(&out)
        .assert()
        .success();
    let text = std::fs::read_to_string(&out).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    let c = &v["certificates"];
    assert_eq!(c["validity"].as_array().unwrap().len(), 16);
    assert_eq!(c["sharpness"].as_array().unwrap().len(), 16);
    assert_eq!(c["validity"][0]["bound"], "lower");
    assert!(c["validity"][0]["dual"].is_object());
    assert_eq!(c["sharpness"][0]["method"], "restricted_lp");
    co_bounds::BoundResult::from_json_str(&text).unwrap();
    cli()
        .arg("verify")
        .arg(&out)
        .arg("--model")
        .arg(corpus("iv_ate"))
        .assert()
        .success()
        .stdout(predicate::str::contains("Certificates verified: 16 terms"));
    let o = cli()
        .args(["verify", "--format", "json"])
        .arg(&out)
        .arg("--model")
        .arg(corpus("iv_ate"))
        .output()
        .unwrap();
    let r: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(r["ok"], true);
    assert_eq!(r["sharpness"], 16);
    // a tampered certificate is rejected
    let mut bad: Value = serde_json::from_str(&text).unwrap();
    bad["certificates"]["validity"][3]["dual"]["1"] = Value::String("7".into());
    let badf = dir.path().join("bad.bound.json");
    std::fs::write(&badf, bad.to_string()).unwrap();
    cli()
        .arg("verify")
        .arg(&badf)
        .arg("--model")
        .arg(corpus("iv_ate"))
        .assert()
        .code(1)
        .stderr(predicate::str::contains("error[C401]"));
    // the wrong model
    cli()
        .arg("verify")
        .arg(&out)
        .arg("--model")
        .arg(corpus("iv_monotone"))
        .assert()
        .code(1)
        .stderr(predicate::str::contains("model hash"));
    // no certificates
    let plain = dir.path().join("plain.bound.json");
    cli()
        .arg("solve")
        .arg(corpus("iv_ate"))
        .arg("--out")
        .arg(&plain)
        .assert()
        .success();
    cli()
        .arg("verify")
        .arg(&plain)
        .arg("--model")
        .arg(corpus("iv_ate"))
        .assert()
        .code(1)
        .stderr(predicate::str::contains("no certificates"));
}

#[test]
fn solve_certificates_embeds_model_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("iv.bound.json");
    cli()
        .args(["solve", "--certificates"])
        .arg(corpus("iv_ate"))
        .arg("--out")
        .arg(&out)
        .assert()
        .success();
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let model: Value =
        serde_json::from_str(&std::fs::read_to_string(corpus("iv_ate")).unwrap()).unwrap();
    assert_eq!(v["schema_version"], "1.4.0");
    assert_eq!(v["model"], model);
    // metadata from the raw input is preserved verbatim
    assert_eq!(
        v["model"]["metadata"]["title"],
        "Instrumental variable Z -> X -> Y (ATE): Balke-Pearl bounds"
    );
    let sharpness = v["certificates"]["sharpness"].as_array().unwrap();
    assert_eq!(sharpness.len(), 16);
    assert!(sharpness.iter().all(|w| w["origin"] == "attained"));
    cli().arg("verify").arg(&out).assert().success();
    let mut tampered = v.clone();
    tampered["model"]["variables"][0]["levels"] = serde_json::json!(3);
    let tampered_path = dir.path().join("tampered.json");
    std::fs::write(&tampered_path, tampered.to_string()).unwrap();
    cli()
        .arg("verify")
        .arg(&tampered_path)
        .assert()
        .failure()
        .stderr(predicate::str::contains("hash"));
    cli()
        .args(["export", "--format", "json"])
        .arg(&tampered_path)
        .assert()
        .failure()
        .stderr(predicate::str::contains("hash"));

    // --omit-model suppresses the embedding; --include-model forces it without certificates.
    let omitted = dir.path().join("omitted.json");
    cli()
        .args(["solve", "--certificates", "--omit-model"])
        .arg(corpus("iv_ate"))
        .arg("--out")
        .arg(&omitted)
        .assert()
        .success();
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&omitted).unwrap()).unwrap();
    assert!(v.get("model").is_none());
    assert_eq!(v["schema_version"], "1.0.0");
    co_bounds::BoundResult::from_json_str(&v.to_string()).unwrap();

    let included = dir.path().join("included.json");
    cli()
        .args(["solve", "--include-model"])
        .arg(corpus("iv_ate"))
        .arg("--out")
        .arg(&included)
        .assert()
        .success();
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&included).unwrap()).unwrap();
    assert_eq!(v["schema_version"], "1.4.0");
    assert_eq!(v["model"], model);
    assert!(v.get("certificates").is_none());

    // Plain solve embeds nothing (default only with --certificates).
    let plain = solve_json("iv_ate");
    assert!(plain.get("model").is_none());
    assert_eq!(plain["schema_version"], "1.0.0");

    // Conflicting flags are a usage error.
    cli()
        .args(["solve", "--omit-model", "--include-model"])
        .arg(corpus("iv_ate"))
        .assert()
        .code(2);
}

#[test]
fn solve_include_model_preserves_layout_verbatim() {
    let dir = tempfile::tempdir().unwrap();
    let model_file = dir.path().join("model.cobound");
    let model = serde_json::json!({
        "schema_version": "1.0.0",
        "metadata": {"title": "custom", "x-extra": [1, 2]},
        "layout": {"nodes": {"X": {"x": 3, "y": 4}}},
        "variables": [{"name": "X", "levels": 2}, {"name": "Y", "levels": 2}],
        "edges": [{"from": "X", "to": "Y"}],
        "latent_sets": [{"members": ["X", "Y"]}],
        "query": "ATE(X -> Y)"
    });
    std::fs::write(&model_file, model.to_string()).unwrap();
    let out = dir.path().join("bounds.json");
    cli()
        .args(["solve", "--include-model"])
        .arg(&model_file)
        .arg("--out")
        .arg(&out)
        .assert()
        .success();
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(v["model"], model);
    assert_eq!(v["model"]["layout"]["nodes"]["X"]["y"], 4);
    assert_eq!(v["model"]["metadata"]["x-extra"], serde_json::json!([1, 2]));
}

#[test]
fn export_strips_only_data_specific_witnesses() {
    let dir = tempfile::tempdir().unwrap();
    let bounds = dir.path().join("bounds.json");
    cli()
        .args(["solve", "--certificates"])
        .arg(corpus("iv_ate"))
        .arg("--out")
        .arg(&bounds)
        .assert()
        .success();
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&bounds).unwrap()).unwrap();
    let generic_len = v["certificates"]["sharpness"].as_array().unwrap().len();
    // Inject an explicitly data-specific witness.
    let mut data_witness = v["certificates"]["sharpness"][0].clone();
    data_witness["origin"] = Value::String("data".into());
    v["certificates"]["sharpness"]
        .as_array_mut()
        .unwrap()
        .push(data_witness);
    let with_data = dir.path().join("with_data.json");
    std::fs::write(&with_data, v.to_string()).unwrap();

    // Without the flag the data witness survives; with it only that witness is removed.
    let kept: Value = {
        let o = cli()
            .args(["export", "--format", "json"])
            .arg(&with_data)
            .output()
            .unwrap();
        assert!(o.status.success());
        serde_json::from_slice(&o.stdout).unwrap()
    };
    assert_eq!(
        kept["certificates"]["sharpness"].as_array().unwrap().len(),
        generic_len + 1
    );
    let stripped: Value = {
        let o = cli()
            .args(["export", "--format", "json", "--strip-data-certificates"])
            .arg(&with_data)
            .output()
            .unwrap();
        assert!(o.status.success());
        serde_json::from_slice(&o.stdout).unwrap()
    };
    assert_eq!(
        stripped["certificates"]["sharpness"]
            .as_array()
            .unwrap()
            .len(),
        generic_len
    );
    assert!(stripped["certificates"]["sharpness"]
        .as_array()
        .unwrap()
        .iter()
        .all(|w| w["origin"] == "attained"));
    assert_eq!(
        stripped["certificates"]["validity"],
        kept["certificates"]["validity"]
    );
    // The embedded model survives the JSON export.
    assert_eq!(stripped["model"], kept["model"]);
    // Stripping generic-only certificates removes nothing.
    let stripped_generic: Value = {
        let o = cli()
            .args(["export", "--format", "json", "--strip-data-certificates"])
            .arg(&bounds)
            .output()
            .unwrap();
        assert!(o.status.success());
        serde_json::from_slice(&o.stdout).unwrap()
    };
    assert_eq!(
        stripped_generic["certificates"]["sharpness"]
            .as_array()
            .unwrap()
            .len(),
        generic_len
    );
}

fn cov_data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../co-cov/tests/data/{name}"))
}

#[test]
fn covariates_text_json_and_average_export() {
    let dir = tempfile::tempdir().unwrap();
    // data: a joint distribution of (S, Z, X, Y) as a CSV with a prob column
    let csv = dir.path().join("joint.csv");
    let mut text = String::from("S,Z,X,Y,prob\n");
    for (i, (s, z, x, y)) in (0..16u32)
        .map(|c| ((c >> 3) & 1, (c >> 2) & 1, (c >> 1) & 1, c & 1))
        .enumerate()
    {
        text.push_str(&format!("{s},{z},{x},{y},{}/136\n", i + 1));
    }
    std::fs::write(&csv, text).unwrap();
    cli()
        .args(["covariates", "--covariate", "S", "--samples", "30"])
        .arg(cov_data("jonzon_e.cobound"))
        .arg("--base")
        .arg(cov_data("jonzon_base.cobound"))
        .arg("--data")
        .arg(&csv)
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "== ca: covariate-averaged over S ==",
        ))
        .stdout(predicate::str::contains("AVERAGE over S {"))
        .stdout(predicate::str::contains("hint, not a guarantee"))
        .stdout(predicate::str::contains("== at the data =="))
        .stdout(predicate::str::contains("ca = co at all"));
    let ca = dir.path().join("ca.bound.json");
    let out = cli()
        .args([
            "covariates",
            "--covariate",
            "S",
            "--samples",
            "30",
            "--format",
            "json",
            "--exact",
        ])
        .arg(cov_data("jonzon_c.cobound"))
        .arg("--base")
        .arg(cov_data("jonzon_base.cobound"))
        .arg("--data")
        .arg(&csv)
        .arg("--average-out")
        .arg(&ca)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["co"]["status"], "available");
    assert_eq!(v["ca"]["lower"]["kind"], "average");
    assert!(v["audit"]["sharpness"]["gap_draws"].as_u64().unwrap() > 0);
    assert!(v["audit"]["sharpness"]["counterexample"]["observed"]["rows"].is_array());
    let at = &v["at_data"];
    // the exported ca evaluates to the same values with `eval`
    let doc = std::fs::read_to_string(&ca).unwrap();
    co_bounds::AnyBoundResult::from_json_any(&doc).unwrap();
    // The export command accepts the schema 1.1 average result as well as affine results.
    let exported = cli()
        .args(["export", "--format", "json"])
        .arg(&ca)
        .output()
        .unwrap();
    assert!(
        exported.status.success(),
        "{}",
        String::from_utf8_lossy(&exported.stderr)
    );
    let roundtrip: Value = serde_json::from_slice(&exported.stdout).unwrap();
    assert_eq!(roundtrip, serde_json::from_str::<Value>(&doc).unwrap());
    cli()
        .args(["export", "--format", "text", "--style", "1x"])
        .arg(&ca)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--style report"));
    cli()
        .args([
            "export",
            "--format",
            "text",
            "--style",
            "report",
            "--uppercase",
        ])
        .arg(&ca)
        .assert()
        .success()
        .stdout(predicate::str::contains("MAX"));
    let ev = cli()
        .args(["eval", "--exact"])
        .arg(&ca)
        .arg("--data")
        .arg(&csv)
        .output()
        .unwrap();
    assert!(
        ev.status.success(),
        "{}",
        String::from_utf8_lossy(&ev.stderr)
    );
    let e: Value = serde_json::from_slice(&ev.stdout).unwrap();
    assert_eq!(e["rows"][0]["lower"], at["ca"][0]);
    assert_eq!(e["rows"][0]["upper"], at["ca"][1]);
    assert_eq!(
        e["rows"][0]["lower_detail"]["strata"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    cli()
        .args(["eval", "--format", "text"])
        .arg(&ca)
        .arg("--data")
        .arg(&csv)
        .assert()
        .success()
        .stdout(predicate::str::contains("stratum 1: weight"));
}

#[test]
fn covariates_unavailable_ancillary_and_errors() {
    // Figure 4: co unavailable in 2.0
    cli()
        .args(["covariates", "--covariate", "S", "--samples", "0"])
        .arg(cov_data("jonzon_fig4.cobound"))
        .arg("--base")
        .arg(cov_data("jonzon_base.cobound"))
        .assert()
        .success()
        .stdout(predicate::str::contains("co unavailable in 2.0"))
        .stdout(predicate::str::contains("not auditable"));
    // role ancillary needs --levels
    cli()
        .args(["covariates", "--covariate", "W", "--format", "json"])
        .arg(cov_data("jonzon_base.cobound"))
        .assert()
        .code(1)
        .stdout(predicate::str::contains("V501"));
    cli()
        .args(["covariates", "--covariate", "W", "--levels", "3"])
        .arg(cov_data("jonzon_base.cobound"))
        .assert()
        .success()
        .stdout(predicate::str::contains("role ancillary"))
        .stdout(predicate::str::contains("p[W=2] * MAX {"));
    // the covariate must not be named like a base variable, and --base needs a placed covariate
    cli()
        .args(["covariates", "--covariate", "W", "--levels", "2"])
        .arg(cov_data("jonzon_base.cobound"))
        .arg("--base")
        .arg(cov_data("jonzon_base.cobound"))
        .assert()
        .code(3);
}

fn solve_with(case: &str, extra: &[&str]) -> std::process::Output {
    cli()
        .arg("solve")
        .arg(corpus(case))
        .args(extra)
        .output()
        .unwrap()
}

#[test]
fn pruning_budget_flag_warns_and_retains_unpruned_bounds() {
    let skipped = solve_with("iv_ate", &["--prune-budget", "0"]);
    let plain = solve_with("iv_ate", &["--no-prune"]);
    assert!(skipped.status.success());
    assert!(plain.status.success());
    assert!(String::from_utf8_lossy(&skipped.stderr).contains("W302"));
    let a: Value = serde_json::from_slice(&skipped.stdout).unwrap();
    let b: Value = serde_json::from_slice(&plain.stdout).unwrap();
    assert_eq!(a["lower"], b["lower"]);
    assert_eq!(a["upper"], b["upper"]);
    assert_eq!(a["provenance"]["options"]["prune"], false);
    assert_eq!(
        a["provenance"]["options"]["prune_skipped_reason"],
        "budget_exceeded"
    );
}

#[test]
fn solve_hyperarc_and_pruning_flags_match_library_options() {
    let model = co_model::Model::from_json_str(&std::fs::read_to_string(corpus("iv_ate")).unwrap())
        .unwrap();
    for (args, hyperarc, prune) in [
        (vec![], false, co_bounds::SolveOptions::default().prune),
        (vec!["--prune"], false, true),
        (vec!["--no-prune"], false, false),
        (vec!["--hyperarc", "--prune"], true, true),
        (vec!["--hyperarc", "--no-prune"], true, false),
    ] {
        let out = solve_with("iv_ate", &args);
        assert!(
            out.status.success(),
            "{args:?}: {} {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let actual: Value = serde_json::from_slice(&out.stdout).unwrap();
        let opts = co_bounds::SolveOptions {
            hyperarc_max_work: hyperarc.then_some(10_000_000),
            prune,
            ..Default::default()
        };
        let expected = co_bounds::solve(&model, &opts, &co_bounds::AutoBackend::default()).unwrap();
        let expected: Value = serde_json::from_str(&expected.result.to_json_pretty()).unwrap();
        assert_eq!(actual, expected, "{args:?}");
    }
    let out = solve_with("iv_ate", &["--prune", "--no-prune"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn solve_backend_and_redundancy_flags_give_the_same_bounds() {
    // card P2: --backend (auto | cdd | lrs) and --redundancy (none | duplicates | full) never
    // change the bounds; the provenance records the choice
    let reference = solve_json("iv_ate");
    let mut variants: Vec<Vec<&str>> = vec![
        vec!["--backend", "cdd"],
        vec!["--backend", "cddlib", "--redundancy", "none"],
        vec!["--backend", "auto", "--redundancy", "full"],
        vec!["--redundancy", "duplicates"],
    ];
    if cfg!(feature = "lrs") {
        variants.push(vec!["--backend", "lrs"]);
        variants.push(vec!["--backend", "lrslib", "--redundancy", "full"]);
    }
    for args in variants {
        let out = solve_with("iv_ate", &args);
        assert!(
            out.status.success(),
            "{args:?}: stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        for k in ["lower", "upper", "observable_constraints"] {
            assert_eq!(v[k], reference[k], "{args:?}: {k}");
        }
        let opts = &v["provenance"]["options"];
        let backend = args
            .iter()
            .position(|a| *a == "--backend")
            .map_or("auto", |i| args[i + 1]);
        let expect = match backend {
            "cdd" | "cddlib" => "cddlib",
            "lrs" | "lrslib" => "lrslib",
            b => b,
        };
        assert_eq!(opts["backend"], expect, "{args:?}");
        let red = args
            .iter()
            .position(|a| *a == "--redundancy")
            .map_or("duplicates", |i| args[i + 1]);
        assert_eq!(opts["redundancy"], red, "{args:?}");
    }
    // an unknown backend is a usage error
    let out = solve_with("iv_ate", &["--backend", "native"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
#[cfg(not(feature = "lrs"))]
fn solve_backend_lrs_without_the_feature_is_an_error() {
    let out = solve_with("iv_ate", &["--backend", "lrs"]);
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], false);
    assert!(v["diagnostics"][0]["message"]
        .as_str()
        .unwrap()
        .contains("lrs"));
}

fn exported_bounds(dir: &std::path::Path, case: &str) -> PathBuf {
    let p = dir.join(format!("{case}.bound.json"));
    cli()
        .args(["solve"])
        .arg(corpus(case))
        .arg("--out")
        .arg(&p)
        .assert()
        .success();
    p
}

#[test]
fn export_every_format() {
    let dir = tempfile::tempdir().unwrap();
    let b = exported_bounds(dir.path(), "iv_ate");
    let hash = solve_json("iv_ate")["provenance"]["model_hash"]
        .as_str()
        .unwrap()
        .to_string();
    for (fmt, needle) in [
        ("latex", "\\max \\left.\\begin{cases}"),
        (
            "mathml",
            "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"",
        ),
        ("markdown", "## Lower bound"),
        ("text", "Lower bound = max {"),
        ("json", "\"schema_version\": \"1.0.0\""),
        ("r", "bounds_lower <- function("),
        ("python", "def bounds_lower("),
        ("js", "function bounds_lower(p) {"),
        ("stan", "real bounds_lower(vector p) {"),
        ("julia", "function bounds_lower("),
    ] {
        let a = cli()
            .args(["export", "--format", fmt])
            .arg(&b)
            .assert()
            .success()
            .stdout(predicate::str::contains(needle));
        if fmt != "json" {
            a.stdout(predicate::str::contains(hash.as_str()));
        }
    }
    // json round trip is the input
    let out = cli()
        .args(["export", "--format", "json"])
        .arg(&b)
        .output()
        .unwrap();
    assert_eq!(
        co_bounds::BoundResult::from_json_str(&String::from_utf8(out.stdout).unwrap()).unwrap(),
        co_bounds::BoundResult::from_json_str(&std::fs::read_to_string(&b).unwrap()).unwrap()
    );
}

#[test]
fn export_options_and_out_file() {
    let dir = tempfile::tempdir().unwrap();
    let b = exported_bounds(dir.path(), "iv_ate");
    let out = dir.path().join("iv.tex");
    cli()
        .args([
            "export",
            "--format",
            "latex",
            "--prob",
            "Pr",
            "--notation",
            "subscript",
            "--env",
            "align",
            "--standalone",
            "--out",
        ])
        .arg(&out)
        .arg(&b)
        .assert()
        .success()
        .stdout(predicate::str::is_empty());
    let t = std::fs::read_to_string(&out).unwrap();
    assert!(t.contains("\\documentclass{article}"));
    assert!(t.contains("\\begin{align*}"));
    assert!(t.contains("p_{xy \\mid z} = \\Pr(X = x, Y = y \\mid Z = z)"));
    cli()
        .args([
            "export", "--format", "text", "--style", "1x", "--order", "X,Y,Z",
        ])
        .arg(&b)
        .assert()
        .success()
        .stdout(predicate::str::starts_with("\nMAX {\n  "))
        .stdout(predicate::str::contains("p01_0"));
    cli()
        .args(["export", "--format", "python", "--name", "iv"])
        .arg(&b)
        .assert()
        .success()
        .stdout(predicate::str::contains("def iv_upper("))
        .stdout(predicate::str::contains("def iv(data=None"));
}

#[test]
fn export_errors() {
    let dir = tempfile::tempdir().unwrap();
    let b = exported_bounds(dir.path(), "confounded_xy");
    // invalid function name: exit 2
    cli()
        .args(["export", "--format", "r", "--name", "1abc"])
        .arg(&b)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("invalid function name"));
    // names that would mask a builtin of the generated code: exit 2
    for (fmt, name) in [
        ("r", "c"),
        ("r", "list"),
        ("js", "Math"),
        ("python", "float"),
        ("julia", "float"),
        ("stan", "mean"),
    ] {
        cli()
            .args(["export", "--format", fmt, "--name", name])
            .arg(&b)
            .assert()
            .code(2)
            .stderr(predicate::str::contains("invalid function name"));
    }
    // unknown format: clap, exit 2
    cli()
        .args(["export", "--format", "pdf"])
        .arg(&b)
        .assert()
        .code(2);
    // missing file / not a bound result: exit 3
    cli()
        .args(["export", "--format", "latex", "no-such-file.json"])
        .assert()
        .code(3);
    cli()
        .args(["export", "--format", "latex"])
        .arg(corpus("confounded_xy"))
        .assert()
        .code(3)
        .stderr(predicate::str::contains("invalid bound result"));
}
