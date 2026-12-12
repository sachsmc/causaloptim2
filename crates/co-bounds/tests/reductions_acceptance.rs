//! Corpus acceptance for pruning and hyperarc reductions.
//! Run: CO_REDUCTIONS_REPORT=1 cargo test -p co-bounds --release --test reductions_acceptance -- --nocapture
use co_bounds::{
    eval,
    num::{self, Q},
    solve, CddBackend, SolveOptions, Solved,
};
use co_model::Model;
use co_poly::{solve_lp, HRep, Lp, LpStatus, Rational, Sense};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fmt::Write,
    path::{Path, PathBuf},
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn r(x: &Q) -> Rational {
    Rational::from(x.clone())
}
fn rng(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}

// Draw feasible vertices by exact LP, including all compiled counterfactual rows.
// Mixtures of these witnesses remain feasible even for equality constraints.
fn witnesses(s: &Solved, seed: &mut u64) -> Result<Vec<Vec<Q>>, String> {
    let p = s.compiled.problem();
    let n = p.n_cols();
    let mut rows = Vec::new();
    let mut lin = Vec::new();
    for j in 0..n {
        let mut row = vec![Rational::zero(); n + 1];
        row[j + 1] = Rational::one();
        rows.push(row);
    }
    let mut simplex = vec![Rational::one(); n + 1];
    simplex[0] = Rational::from(-1i64);
    lin.push(rows.len());
    rows.push(simplex);
    for c in &p.constraint_rows {
        let mut row = vec![Rational::zero(); n + 1];
        match c.rel {
            co_lp::RowRel::Le => {
                row[0] = r(&c.d.constant.0);
                for j in 0..n {
                    row[j + 1] = -r(&c.b[j].0);
                }
            }
            co_lp::RowRel::Eq => {
                row[0] = -r(&c.d.constant.0);
                for j in 0..n {
                    row[j + 1] = r(&c.b[j].0);
                }
                lin.push(rows.len());
            }
        }
        rows.push(row);
    }
    let h = HRep::new(n, rows, lin).map_err(|e| format!("HRep: {e}"))?;
    let mut out = Vec::new();
    for _ in 0..8 {
        let c = std::iter::once(Rational::zero())
            .chain((0..n).map(|_| Rational::from((rng(seed) % 101) as i64 - 50)))
            .collect();
        let lp = Lp::new(h.clone(), c, Sense::Maximize).map_err(|e| format!("LP: {e}"))?;
        let sol = solve_lp(&lp).map_err(|e| format!("LP solve: {e}"))?;
        if sol.status != LpStatus::Optimal {
            return Err(format!("feasibility LP: {:?}", sol.status));
        }
        out.push(
            sol.primal
                .ok_or("missing primal")?
                .iter()
                .map(|x| x.as_big_rational().clone())
                .collect(),
        );
    }
    Ok(out)
}
fn mix(v: &[Vec<Q>], seed: &mut u64) -> Vec<Q> {
    let weights: Vec<Q> = (0..v.len())
        .map(|_| num::int((rng(seed) % 101) as i64))
        .collect();
    let sum: Q = weights.iter().cloned().sum();
    if sum == num::zero() {
        return v[0].clone();
    }
    (0..v[0].len())
        .map(|j| v.iter().zip(&weights).map(|(q, w)| &q[j] * w).sum::<Q>() / &sum)
        .collect()
}
fn pmap(s: &Solved, q: &[Q]) -> BTreeMap<String, Q> {
    let p = &s.compiled.problem().p;
    p.rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            (
                row.symbol.clone(),
                p.columns
                    .iter()
                    .zip(q)
                    .filter(|(col, _)| col.contains(&(i as u32)))
                    .map(|(_, x)| x.clone())
                    .sum(),
            )
        })
        .collect()
}
fn compare(a: &Solved, b: &Solved, p: &BTreeMap<String, Q>) -> Result<(), String> {
    let x = eval::evaluate(&a.result, p)?;
    let y = eval::evaluate(&b.result, p)?;
    if (x.lower, x.upper, x.valid) != (y.lower, y.upper, y.valid) {
        return Err("bound or validity differs".into());
    }
    Ok(())
}
#[allow(clippy::type_complexity)]
fn run_case(
    id: &str,
    m: &Model,
    exp: &Value,
    seed: &mut u64,
) -> Result<
    (
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
    ),
    String,
> {
    let solve_with = |prune, hyperarc_max_work| {
        solve(
            m,
            &SolveOptions {
                prune,
                hyperarc_max_work,
                ..Default::default()
            },
            &CddBackend,
        )
        .map_err(|e| format!("{id} solve prune={prune} hyperarc={hyperarc_max_work:?}: {e}"))
    };
    let plain = solve_with(false, None)?;
    let pruned = solve_with(true, None)?;
    let hyper = solve_with(false, Some(10_000_000))?;
    let hyper_pruned = solve_with(true, Some(10_000_000))?;
    let w = witnesses(&plain, seed)?;
    let lp = plain.compiled.problem();
    let mut random_count = 0;
    for _ in 0..32 {
        let q = mix(&w, seed);
        if q.iter().any(|x| x < &num::zero()) || q.iter().cloned().sum::<Q>() != num::one() {
            return Err("invalid simplex mixture".into());
        }
        for c in &lp.constraint_rows {
            let lhs: Q = c.b.iter().zip(&q).map(|(b, x)| &b.0 * x).sum();
            if match c.rel {
                co_lp::RowRel::Le => lhs > c.d.constant.0,
                co_lp::RowRel::Eq => lhs != c.d.constant.0,
            } {
                return Err("mixture violates compiled constraint".into());
            }
        }
        let p = pmap(&plain, &q);
        for x in [&pruned, &hyper, &hyper_pruned] {
            compare(&plain, x, &p).map_err(|e| format!("random point {random_count}: {e}"))?;
        }
        if !eval::evaluate(&plain.result, &p)?.valid {
            return Err(format!("random point {random_count} marked invalid"));
        }
        random_count += 1;
    }
    let mut sample_count = 0;
    if let (Some(params), Some(samples)) = (
        exp["parameters"].as_array(),
        exp["sample_points"].as_array(),
    ) {
        let extra = exp["extra_points"].as_array().cloned().unwrap_or_default();
        for pt in samples.iter().chain(extra.iter()) {
            let ps = pt["p"].as_array().ok_or("missing sample p")?;
            if params.len() != ps.len() {
                return Err("sample parameter count mismatch".into());
            }
            let p: BTreeMap<String, Q> = params
                .iter()
                .zip(ps)
                .map(|(k, v)| {
                    Ok((
                        k["symbol"].as_str().ok_or("missing symbol")?.to_owned(),
                        num::parse_lenient(v.as_str().ok_or("non-string probability")?)?,
                    ))
                })
                .collect::<Result<_, String>>()?;
            for x in [&pruned, &hyper, &hyper_pruned] {
                compare(&plain, x, &p).map_err(|e| format!("sample {sample_count}: {e}"))?;
            }
            sample_count += 1;
        }
    }
    let h = hyper_pruned
        .hyperarc
        .as_ref()
        .ok_or("hyperarc encoding missing")?;
    Ok((
        plain.result.lower.terms.len(),
        pruned.result.lower.terms.len(),
        plain.result.upper.terms.len(),
        pruned.result.upper.terms.len(),
        sample_count,
        random_count,
        lp.n_cols(),
        h.n_hyperarcs,
        h.lower.n_cols(),
        h.upper.n_cols(),
    ))
}
#[test]
fn corpus_reductions() {
    let dir = root().join("corpus/cases");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|x| x.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".expected.json"))
        .collect();
    paths.sort();
    let mut report = String::from("# Pruning and hyperarc acceptance\n\nCommand: `CO_REDUCTIONS_REPORT=1 cargo test -p co-bounds --release --test reductions_acceptance -- --nocapture`\n\nAll comparisons use exact rationals. Each random point is an integer-weighted mixture of eight exact LP vertices of the response simplex intersected with all compiled constraints; 32 points per solved case. Hyperarc uses a 10,000,000 work limit. Columns show unpruned → pruned term counts and LP variables |R| (response types) → |H| (distinct hyperarcs), with side-specific fiber counts (lower/upper). Sample checks compare reductions against the current unpruned solve, not golden reference values.\n\n| Case | Lower | Upper | \\|R\\| | \\|H\\| (fibers L/U) | Samples | Random | Status |\n|---|---:|---:|---:|---:|---:|---:|---|\n");
    let mut failures = Vec::new();
    let mut seed = 0x9e3779b97f4a7c15u64;
    let mut total_samples = 0;
    let mut total_random = 0;
    let mut succeeded = 0;
    for path in paths {
        let exp: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let id = exp["case"].as_str().unwrap();
        // Only the two slow E6 differential cases (`stock_error_primal`: diff-253/254,
        // ~46k-term bounds) are skipped: this three-way solve is impractical for them.
        // They are covered by the slow E5 suite (`CO_SLOW_CORPUS=1`). The other ~252
        // diff-* cases run here by default. Set CO_REDUCTIONS_SLOW=1 to include them.
        let slow = exp["differential"]["reference"].as_str() == Some("stock_error_primal");
        if slow && std::env::var_os("CO_REDUCTIONS_SLOW").is_none() {
            continue;
        }
        let fixture = fixtures.join(format!("{id}.cobound"));
        let modelpath = exp["model"]["cobound"]
            .as_str()
            .map(|p| dir.join(p))
            .or_else(|| fixture.exists().then_some(fixture));
        let Some(modelpath) = modelpath else {
            writeln!(report, "| {id} | — | — | — | — | 0 | 0 | no model | ").unwrap();
            continue;
        };
        let model = Model::from_path(modelpath).unwrap();
        // These two cases are intentionally unsupported nonlinear queries.
        if id == "iv_contaminated" || id == "iv_treated_nonlinear" {
            writeln!(
                report,
                "| {id} | — | — | — | — | 0 | 0 | expected unsupported query | "
            )
            .unwrap();
            continue;
        }
        println!("checking {id}");
        let t0 = std::time::Instant::now();
        let outcome = run_case(id, &model, &exp, &mut seed);
        println!("  {id}: {:.1}s", t0.elapsed().as_secs_f64());
        match outcome {
            Ok((l, lp2, u, up, s, r, nr, nh, fl, fu)) => {
                succeeded += 1;
                total_samples += s;
                total_random += r;
                writeln!(
                    report,
                    "| {id} | {l} → {lp2} | {u} → {up} | {nr} | {nh} ({fl}/{fu}) | {s} | {r} | pass | "
                )
                .unwrap();
            }
            Err(e) => {
                writeln!(
                    report,
                    "| {id} | — | — | — | — | — | — | FAIL: {} |",
                    e.replace('\n', " ")
                )
                .unwrap();
                failures.push(format!("{id}: {e}"));
            }
        }
    }
    // A nontrivial equality and inequality ensure the random generator really tests Bq ≤ d and Bq = d.
    let constrained = Model::from_json_str(r#"{
      "schema_version":"1.0.0", "variables":[{"name":"Z","levels":2},{"name":"X","levels":2},{"name":"Y","levels":2}],
      "edges":[{"from":"Z","to":"X"},{"from":"X","to":"Y"}], "latent_sets":[{"members":["X","Y"]}],
      "query":"ATE(X -> Y)", "constraints":["p{X(Z = 1) = 1} >= p{X(Z = 0) = 1} + 1/5", "p{Y(X = 1) = 1; Y(X = 0) = 0} == 2*p{Y(X = 1) = 0; Y(X = 0) = 1}"]
    }"#).unwrap();
    match run_case("constrained_iv", &constrained, &Value::Null, &mut seed) {
        Ok((l, lp2, u, up, s, r, nr, nh, fl, fu)) => {
            total_random += r;
            writeln!(
                report,
                "| constrained_iv (additional) | {l} → {lp2} | {u} → {up} | {nr} | {nh} ({fl}/{fu}) | {s} | {r} | pass | "
            )
            .unwrap();
        }
        Err(e) => {
            writeln!(
                report,
                "| constrained_iv (additional) | — | — | — | — | — | — | FAIL: {} |",
                e.replace('\n', " ")
            )
            .unwrap();
            failures.push(format!("constrained_iv: {e}"));
        }
    }
    writeln!(report,"\nCompleted: {succeeded} corpus cases, {total_samples} corpus sample/extra points, {total_random} random feasible points (including additional constrained IV); {} failed cases.\n", failures.len()).unwrap();
    if std::env::var("CO_REDUCTIONS_REPORT").as_deref() == Ok("1") {
        std::fs::write(
            root().join("bench/results/reductions-acceptance.md"),
            &report,
        )
        .unwrap();
    }
    println!("{report}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(total_random >= 1000, "only {total_random} random points");
}
