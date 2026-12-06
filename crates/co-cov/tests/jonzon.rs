//! Jonzon, Gabriel, Sjölander & Sachs (2025), arXiv:2502.03156v2: the simulation settings
//! (a)–(f) of Figure 5 and the IV setting of Figure 4, all variables binary, through the
//! covariate analysis (card V1).
//!
//! Checks: co is admissible in 2.0 for (a)–(f) and unavailable for Figure 4; co ⊆ ca and
//! co ⊆ cm at every sampled point; the symbolic ca equals numeric averaging at every sampled
//! point; no validity counterexample; the paper's qualitative statements (§6.1, Table 1);
//! the covariate-optimal bound of §5.3.1 (setting c, 16 terms containing the 8 averaged
//! terms) and Proposition 4 (setting e, `L̄ = Lco`); an exact `ca ⊄ cm` counterexample in
//! setting (c); the validity audit catches a post-outcome covariate.
//!
//! Writes `spec/reports/covariates.md`; the test fails if that file is out of date
//! (`CO_COV_UPDATE_REPORT=1 cargo test -p co-cov --test jonzon` regenerates it).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use co_bounds::ast::Bound;
use co_bounds::num::{self, Q};
use co_bounds::{solve, CddBackend, SolveOptions};
use co_cov::analysis::{ordering_summary, Audit};
use co_cov::{
    average_bounds, compare_at, covariate_bounds, CoStatus, CovariateAnalysis, CovariateOptions,
    CovariateRequest, Interval, Joint, Rng,
};
use co_model::Model;
use num_traits::Signed;

/// Draws per setting in the report (seed 1).
const SAMPLES: usize = 300;
const SEED: u64 = 1;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .to_path_buf()
}

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn load(name: &str) -> Model {
    Model::from_json_str(&std::fs::read_to_string(data(name)).unwrap()).unwrap()
}

fn with_query(m: &Model, q: &str) -> Model {
    let mut doc = m.document().clone();
    doc.query = Some(q.to_string());
    Model::from_cobound(doc).unwrap()
}

fn analyse(
    aug: &Model,
    base: Option<&Model>,
    samples: usize,
    data: Option<&Joint>,
) -> CovariateAnalysis {
    let req = CovariateRequest {
        base,
        augmented: Some(aug),
        covariate: "S",
        levels: None,
        data,
    };
    let opts = CovariateOptions {
        samples,
        seed: SEED,
        ..CovariateOptions::default()
    };
    covariate_bounds(&req, &opts, &CddBackend).unwrap()
}

#[test]
fn sharpness_verdict_requires_compatible_data() {
    let aug = load("jonzon_e.cobound");
    let base = load("jonzon_base.cobound");
    let joint = |dependent: bool| {
        let mut cells = BTreeMap::new();
        for s in 0..2 {
            for z in 0..2 {
                for x in 0..2 {
                    let count = if dependent && s == z { 3 } else { 1 };
                    cells.insert(vec![s, z, x, x], Q::from_integer(count.into()));
                }
            }
        }
        Joint {
            variables: ["S", "Z", "X", "Y"].iter().map(|s| s.to_string()).collect(),
            cells,
        }
    };
    let mut bad = analyse(&aug, Some(&base), 12, Some(&joint(true)));
    let comparison = bad.at_data.as_ref().unwrap();
    assert!(!comparison.co_violations.is_empty());
    assert_ne!(comparison.ca, *comparison.co.as_ref().unwrap());
    let verdict = bad.sharpness_verdict();
    assert!(
        verdict.contains("no at-data sharpness verdict"),
        "{verdict}"
    );
    assert!(
        verdict.contains("violate co's observable constraints"),
        "{verdict}"
    );
    assert!(!verdict.contains("ca is sharp at these data"), "{verdict}");
    assert!(verdict.contains("sampled distributions"), "{verdict}");

    // Even nonzero positive or negative raw gaps cannot justify at-data claims.
    for delta in [num::one(), -num::one(), num::zero()] {
        let c = bad.at_data.as_mut().unwrap();
        c.co = Some(c.ca.clone());
        c.co.as_mut().unwrap().lower = &c.ca.lower + delta;
        let verdict = bad.sharpness_verdict();
        assert!(
            verdict.contains("no at-data sharpness verdict"),
            "{verdict}"
        );
        assert!(
            !verdict.contains("ca is not sharp at these data"),
            "{verdict}"
        );
        assert!(
            !verdict.contains("ca is narrower than co at these data"),
            "{verdict}"
        );
        assert!(verdict.contains("sampled distributions"), "{verdict}");
    }

    let good = analyse(&aug, Some(&base), 0, Some(&joint(false)));
    assert!(good.at_data.as_ref().unwrap().co_violations.is_empty());
    let verdict = good.sharpness_verdict();
    assert!(verdict.contains("ca is sharp at these data"), "{verdict}");

    // Public Rust callers may disable construction of co's observable constraints.
    // An empty violation list in that case is not evidence of compatibility.
    for dependent in [false, true] {
        let data = joint(dependent);
        let req = CovariateRequest {
            base: Some(&base),
            augmented: Some(&aug),
            covariate: "S",
            levels: None,
            data: Some(&data),
        };
        for samples in [0, 12] {
            let mut opts = CovariateOptions {
                samples,
                ..Default::default()
            };
            opts.solve.observable_constraints = false;
            let a = covariate_bounds(&req, &opts, &CddBackend).unwrap();
            assert!(!a.co.constraints_checked());
            assert!(a.at_data.as_ref().unwrap().co_violations.is_empty());
            assert_eq!(a.to_json(true)["co_constraints_checked"], false);
            let verdict = a.sharpness_verdict();
            assert!(
                verdict.contains("no at-data sharpness verdict"),
                "{verdict}"
            );
            assert!(verdict.contains("compatibility is unchecked"), "{verdict}");
            assert!(!verdict.contains("ca is sharp at these data"), "{verdict}");
            assert!(
                !verdict.contains("ca is not sharp at these data"),
                "{verdict}"
            );
            if samples > 0 {
                assert!(verdict.contains("sampled distributions"), "{verdict}");
            }
        }
    }
}

#[test]
fn signed_gap_verdicts_and_witnesses() {
    let base = Model::from_json_str(
        &serde_json::json!({
            "schema_version": "1.0.0",
            "variables": [{"name":"X","levels":2}, {"name":"Y","levels":2}],
            "edges": [{"from":"X","to":"Y"}],
            "latent_sets": [],
            "query": "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}"
        })
        .to_string(),
    )
    .unwrap();
    let mut doc = base.document().clone();
    // Take the S variable and X/Y latent set from an existing fixture to keep the
    // example's base unconfounded while augmenting it with confounding.
    let fixture = load("jonzon_e.cobound");
    doc.variables.push(
        fixture
            .document()
            .variables
            .iter()
            .find(|v| v.name == "S")
            .unwrap()
            .clone(),
    );
    doc.latent_sets.push(
        load("jonzon_base.cobound")
            .document()
            .latent_sets
            .iter()
            .find(|s| s.members.contains(&"X".to_string()) && s.members.contains(&"Y".to_string()))
            .unwrap()
            .clone(),
    );
    let aug = Model::from_cobound(doc).unwrap();
    let a = analyse(&aug, Some(&base), 1, None);
    assert!(a.co.is_sharp());
    let au = a.audit.as_ref().unwrap();
    let sh = au.sharpness.as_ref().unwrap();
    assert_eq!(
        (
            au.used,
            sh.gap_draws,
            sh.ca_narrower,
            au.containment.co_eq_ca
        ),
        (1, 0, 1, 0)
    );
    let cx = sh.narrower_counterexample.as_ref().unwrap();
    assert_eq!(
        cx.ca,
        Interval {
            lower: q("11/91"),
            upper: q("11/91")
        }
    );
    assert_eq!(
        cx.co,
        Interval {
            lower: q("-8/17"),
            upper: q("9/17")
        }
    );
    assert!(cx.gap_lower.is_negative() && cx.gap_upper.is_negative());
    let att = cx.co_attained.as_ref().expect("exact co endpoint witness");
    assert_eq!(
        att.value,
        if att.side == "lower" {
            cx.co.lower.clone()
        } else {
            cx.co.upper.clone()
        }
    );
    assert!(!att.q.is_empty() && !cx.q.is_empty() && !cx.joint.cells.is_empty());
    let verdict = a.sharpness_verdict();
    assert!(
        verdict.contains("ca is not valid there because co is sharp"),
        "{verdict}"
    );
    assert!(verdict.contains("signed gaps"), "{verdict}");
    assert!(!verdict.contains("ca = co at all"), "{verdict}");
    assert!(!verdict.contains("no gap"), "{verdict}");
    assert!(
        a.to_json(true)["audit"]["sharpness"]["narrower_counterexample"]["observed"]["rows"]
            .is_array()
    );
    assert!(a.to_text().contains("negative-gap witness"));

    // Positive and negative gaps can coexist; both must be reported, never equality.
    let mut mixed = a.clone();
    let audit = mixed.audit.as_mut().unwrap();
    let sh = audit.sharpness.as_mut().unwrap();
    let mut pos = sh.narrower_counterexample.clone().unwrap();
    pos.co.lower = &pos.ca.lower - num::one();
    pos.co.upper = &pos.ca.upper - num::one();
    pos.gap_lower = -num::one();
    pos.gap_upper = num::one();
    sh.gap_draws = 1;
    sh.max_gap_upper = num::one();
    sh.counterexample = Some(pos);
    let verdict = mixed.sharpness_verdict();
    assert!(verdict.contains("ca is not sharp"), "{verdict}");
    assert!(verdict.contains("ca is narrower"), "{verdict}");
    assert!(!verdict.contains("ca = co at all"), "{verdict}");

    let mut at_data = a.clone();
    at_data.audit = None;
    let mut comparison = compare_at(&a.cm.result, &a.ca, a.co.result(), &cx.joint).unwrap();
    assert!(comparison.co_violations.is_empty());
    assert_eq!(comparison.ca, cx.ca);
    assert_eq!(comparison.co.as_ref(), Some(&cx.co));
    let co = comparison.co.as_mut().unwrap();
    co.lower = &comparison.ca.lower - num::one();
    co.upper = &comparison.ca.upper - num::one();
    at_data.at_data = Some(comparison);
    let verdict = at_data.sharpness_verdict();
    assert!(
        verdict.contains("ca is not sharp at these data"),
        "{verdict}"
    );
    assert!(
        verdict.contains("ca is narrower than co at these data"),
        "{verdict}"
    );
    assert!(verdict.contains("-1 (lower), 1 (upper)"), "{verdict}");

    // Non-sharp co cannot justify a negative-gap invalidity conclusion.
    let post = load("iv_post_outcome.cobound");
    let opts = CovariateOptions {
        samples: 1,
        seed: 4,
        ..Default::default()
    };
    let req = CovariateRequest {
        augmented: Some(&post),
        covariate: "S",
        ..Default::default()
    };
    let post_a = covariate_bounds(&req, &opts, &CddBackend).unwrap();
    assert!(!post_a.co.is_sharp());
    let post_sh = post_a.audit.as_ref().unwrap().sharpness.as_ref().unwrap();
    assert_eq!(post_sh.ca_narrower, 1);
    let verdict = post_a.sharpness_verdict();
    assert!(
        verdict.contains("does not establish invalidity"),
        "{verdict}"
    );
    assert!(!verdict.contains("no gap"), "{verdict}");

    // Equality control and a positive-gap control on real model draws.
    let equal = analyse(
        &load("jonzon_a.cobound"),
        Some(&load("jonzon_base.cobound")),
        12,
        None,
    );
    assert!(equal.sharpness_verdict().contains("ca = co at all"));
    let positive = analyse(
        &load("jonzon_c.cobound"),
        Some(&load("jonzon_base.cobound")),
        12,
        None,
    );
    assert!(positive.sharpness_verdict().contains("ca is not sharp"));
}

/// Paper Table 1: co⊆cm, co⊆ca, ca⊆cm, width(co)/width(cm), width(co)/width(ca),
/// width(ca)/width(cm).
const PAPER: [(&str, [f64; 6]); 6] = [
    ("a", [1.00, 1.00, 1.00, 1.00, 1.00, 1.00]),
    ("b", [1.00, 1.00, 1.00, 1.00, 1.00, 1.00]),
    ("c", [1.00, 1.00, 1.00, 0.88, 0.91, 0.97]),
    ("d", [1.00, 1.00, 0.56, 0.89, 0.91, 0.98]),
    ("e", [1.00, 1.00, 1.00, 0.99, 1.00, 0.99]),
    ("f", [1.00, 1.00, 0.00, 0.85, 0.81, 1.05]),
];

fn placement(k: &str) -> &'static str {
    match k {
        "a" => "S confounded parent of Z",
        "b" => "S confounded child of Z",
        "c" => "S confounded parent of Z, parent of X",
        "d" => "S confounded child of Z, parent of X",
        "e" => "S ⫫ Z, confounded parent of X and Y",
        "f" => "Z → S → X (no Z → X), S, Z confounded",
        _ => "S → Y, S and X confounded (Figure 4)",
    }
}

fn q(s: &str) -> Q {
    num::parse_lenient(s).unwrap()
}

/// A random joint over (S, Z, X, Y) with every cell positive.
fn positive_joint(rng: &mut Rng) -> Joint {
    let mut cells = BTreeMap::new();
    let mut total = 0i64;
    for s in 0..2u32 {
        for z in 0..2u32 {
            for x in 0..2u32 {
                for y in 0..2u32 {
                    let w = 1 + rng.below(50) as i64;
                    total += w;
                    cells.insert(vec![s, z, x, y], num::int(w));
                }
            }
        }
    }
    let t = num::int(total);
    Joint {
        variables: ["S", "Z", "X", "Y"].map(String::from).to_vec(),
        cells: cells.into_iter().map(|(k, v)| (k, v / &t)).collect(),
    }
}

/// `P(event | given)` from a joint.
fn prob(j: &Joint, event: &[(&str, u32)], given: &[(&str, u32)]) -> Q {
    let idx = |v: &str| j.variables.iter().position(|n| n == v).unwrap();
    let mass = |cond: &[(&str, u32)]| -> Q {
        j.cells
            .iter()
            .filter(|(k, _)| cond.iter().all(|(v, l)| k[idx(v)] == *l))
            .map(|(_, p)| p.clone())
            .sum()
    };
    let both: Vec<(&str, u32)> = given.iter().chain(event).copied().collect();
    mass(&both) / mass(given)
}

/// An event or conditioning set: `(variable, level)` pairs.
type Event = Vec<(&'static str, u32)>;

/// A term of the paper: constant plus `coef · P(event | given)`.
type PaperTerm = (i64, Vec<(i64, Event, Event)>);

fn paper_value(t: &PaperTerm, j: &Joint) -> Q {
    let mut v = num::int(t.0);
    for (c, e, g) in &t.1 {
        v += num::int(*c) * prob(j, e, g);
    }
    v
}

/// For each paper term, the index of an equal term of `bound` (equal as functions on the
/// observable domain: at 24 random positive joints, more than its dimension).
fn match_terms(
    paper: &[PaperTerm],
    bound: &Bound,
    dict: &co_bounds::ObservableDict,
) -> Vec<Option<usize>> {
    let mut rng = Rng::new(99);
    let points: Vec<Joint> = (0..24).map(|_| positive_joint(&mut rng)).collect();
    let values: Vec<Vec<Q>> = points
        .iter()
        .map(|j| {
            let p = j.observables(dict, false).unwrap();
            bound
                .terms
                .iter()
                .map(|t| t.eval(&|s| p.get(s).cloned()).unwrap())
                .collect()
        })
        .collect();
    paper
        .iter()
        .map(|t| {
            let pv: Vec<Q> = points.iter().map(|j| paper_value(t, j)).collect();
            (0..bound.terms.len()).find(|&i| (0..points.len()).all(|k| values[k][i] == pv[k]))
        })
        .collect()
}

/// `p_{yx·zs} = P(Y = y, X = x | Z = z, S = s)` (paper §5.3.1).
fn pc(y: u32, x: u32, z: u32, s: u32) -> (Event, Event) {
    (vec![("Y", y), ("X", x)], vec![("Z", z), ("S", s)])
}

/// "1 − p.. − p.. − ..." with the `p_{yx·zs}` given as 4-digit strings "yxzs".
fn one_minus(cells: &[&str]) -> PaperTerm {
    let d = |s: &str, i: usize| u32::from(s.as_bytes()[i] - b'0');
    (
        1,
        cells
            .iter()
            .map(|c| {
                let (e, g) = pc(d(c, 0), d(c, 1), d(c, 2), d(c, 3));
                (-1, e, g)
            })
            .collect(),
    )
}

/// §5.3.1: the sharp covariate-optimal lower bound on P(Y(X=1)=1) in setting (c).
fn paper_lco_c() -> Vec<PaperTerm> {
    [
        ["0000", "0100", "1000"].as_slice(),
        &["0010", "0110", "1010"],
        &["0001", "0101", "1001"],
        &["0011", "0111", "1011"],
        &["0100", "1000", "0001", "0101"],
        &["0000", "0100", "0101", "1001"],
        &["0100", "1000", "0010", "0110"],
        &["0101", "1001", "0010", "0110"],
        &["0000", "0100", "0110", "1010"],
        &["0001", "0101", "0110", "1010"],
        &["0110", "1010", "0011", "0111"],
        &["0100", "1000", "0011", "0111"],
        &["0101", "1001", "0011", "0111"],
        &["0001", "0101", "0111", "1011"],
        &["0000", "0100", "0111", "1011"],
        &["0010", "0110", "0111", "1011"],
    ]
    .iter()
    .map(|c| one_minus(c))
    .collect()
}

/// §5.2: `A`, the covariate-optimal lower bound on P(Y(X=0)=1) in setting (e), with
/// `p_{yxs.z} = P(Y = y, X = x, S = s | Z = z)` given as (sign, "yxsz").
fn paper_a_e() -> Vec<PaperTerm> {
    let rows: [&[&str]; 16] = [
        &["+1001", "+1011"],
        &["-0000", "-0100", "+1001", "+0101", "+1011"],
        &["+1000", "+0100", "-0001", "-0101", "+1011"],
        &["+1000", "+1011"],
        &["+1001", "-0010", "-0110", "+1011", "+0111"],
        &[
            "-0000", "-0100", "+1001", "+0101", "-0010", "-0110", "+1011", "+0111",
        ],
        &[
            "+1000", "+0100", "-0001", "-0101", "-0010", "-0110", "+1011", "+0111",
        ],
        &["+1000", "-0010", "-0110", "+1011", "+0111"],
        &["+1001", "+1010", "+0110", "-0011", "-0111"],
        &[
            "-0000", "-0100", "+1001", "+0101", "+1010", "+0110", "-0011", "-0111",
        ],
        &[
            "+1000", "+0100", "-0001", "-0101", "+1010", "+0110", "-0011", "-0111",
        ],
        &["+1000", "+1010", "+0110", "-0011", "-0111"],
        &["+1001", "+1010"],
        &["-0000", "-0100", "+1001", "+0101", "+1010"],
        &["+1000", "+0100", "-0001", "-0101", "+1010"],
        &["+1000", "+1010"],
    ];
    rows.iter()
        .map(|r| {
            (
                0,
                r.iter()
                    .map(|c| {
                        let b = c.as_bytes();
                        let d = |i: usize| u32::from(b[i] - b'0');
                        (
                            if b[0] == b'-' { -1 } else { 1 },
                            vec![("Y", d(1)), ("X", d(2)), ("S", d(3))],
                            vec![("Z", d(4))],
                        )
                    })
                    .collect(),
            )
        })
        .collect()
}

/// The hand-built structural model of setting (c) (also in the report): its observed
/// distribution, exact. Ul, Ur ~ Bern(1/2); S = Ul xor eS; Z = S xor eZ; X = S if eX = 0
/// else Z·Ur; Y = X xor (Ur·eY); eS, eZ ~ Bern(1/10), eX ~ Bern(1/5), eY ~ Bern(1/4).
fn hand_built_c() -> Joint {
    let mut cells: BTreeMap<Vec<u32>, Q> = BTreeMap::new();
    let b = |on: u32, p: &Q| if on == 1 { p.clone() } else { num::one() - p };
    let (h, t, f, qq) = (q("1/2"), q("1/10"), q("1/5"), q("1/4"));
    for code in 0..64u32 {
        let bit = |i: u32| (code >> i) & 1;
        let (ul, es, ez, ex, ur, ey) = (bit(0), bit(1), bit(2), bit(3), bit(4), bit(5));
        let p = b(ul, &h) * b(es, &t) * b(ez, &t) * b(ex, &f) * b(ur, &h) * b(ey, &qq);
        let s = ul ^ es;
        let z = s ^ ez;
        let x = if ex == 0 { s } else { z & ur };
        let y = x ^ (ur & ey);
        *cells.entry(vec![s, z, x, y]).or_insert_with(num::zero) += p;
    }
    Joint {
        variables: ["S", "Z", "X", "Y"].map(String::from).to_vec(),
        cells,
    }
}

fn r2(x: Option<f64>) -> String {
    x.map_or("–".into(), |x| format!("{x:.2}"))
}

fn frac(m: usize, n: usize) -> String {
    if n == 0 {
        "–".into()
    } else {
        format!("{:.2}", m as f64 / n as f64)
    }
}

fn iv(i: &Interval) -> String {
    format!(
        "[{}, {}] ≈ [{:.4}, {:.4}]",
        num::to_string(&i.lower),
        num::to_string(&i.upper),
        num::to_f64(&i.lower),
        num::to_f64(&i.upper)
    )
}

struct Row {
    key: String,
    a: CovariateAnalysis,
}

fn audit(a: &CovariateAnalysis) -> &Audit {
    a.audit.as_ref().expect("audit ran")
}

#[test]
fn settings_a_to_f_report() {
    let base = load("jonzon_base.cobound");
    // one thread per setting (the exact audits dominate the run time)
    let keys = ["a", "b", "c", "d", "e", "f", "fig4"];
    let rows: Vec<Row> = std::thread::scope(|scope| {
        let handles: Vec<_> = keys
            .iter()
            .map(|k| {
                let base = &base;
                scope.spawn(move || {
                    let aug = load(&format!("jonzon_{k}.cobound"));
                    Row {
                        key: k.to_string(),
                        a: analyse(&aug, Some(base), SAMPLES, None),
                    }
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    // ---- properties (acceptance criteria) ----
    for r in &rows {
        let a = &r.a;
        let au = audit(a);
        let k = &au.containment;
        assert!(
            au.used >= SAMPLES / 2,
            "{}: only {} draws used",
            r.key,
            au.used
        );
        assert_eq!(
            au.average_matches, au.used,
            "{}: symbolic ca != numeric average",
            r.key
        );
        assert!(
            au.validity.counterexample.is_none(),
            "{}: {:?}",
            r.key,
            au.validity.counterexample
        );
        assert!(a.hint.as_ref().unwrap().holds, "{}", r.key);
        if r.key == "fig4" {
            assert!(
                matches!(a.co, CoStatus::Unavailable { .. }),
                "fig4: co should be unavailable"
            );
            let CoStatus::Unavailable {
                reason,
                diagnostics,
            } = &a.co
            else {
                unreachable!()
            };
            assert!(reason.contains("OnlyR"), "{reason}");
            assert!(diagnostics.iter().any(|d| d.code == "Q120"));
            continue;
        }
        let CoStatus::Available(co) = &a.co else {
            panic!("{}: co unavailable: {:?}", r.key, a.co)
        };
        assert_eq!(
            co.result.sharpness.label,
            co_bounds::SharpnessLabel::Sharp,
            "{}",
            r.key
        );
        assert_eq!(k.co_in_ca, k.n, "{}: co ⊄ ca at some draw", r.key);
        assert_eq!(k.co_in_cm, k.n, "{}: co ⊄ cm at some draw", r.key);
        let sh = au.sharpness.as_ref().unwrap();
        assert_eq!(sh.ca_narrower, 0, "{}", r.key);
        match r.key.as_str() {
            // §6.1: all three coincide in a and b
            "a" | "b" => {
                assert_eq!(
                    (k.co_eq_ca, k.co_eq_cm, k.ca_eq_cm),
                    (k.n, k.n, k.n),
                    "{}",
                    r.key
                );
                assert_eq!(sh.gap_draws, 0);
            }
            // c, d: co strictly narrower than ca and cm
            "c" | "d" => {
                assert!(sh.gap_draws > k.n / 2, "{}", r.key);
                assert!(k.co_eq_cm < k.n / 10, "{}", r.key);
                assert!(k.ca_in_cm < k.n, "{}: ca ⊆ cm everywhere", r.key);
            }
            // e: ca = co (Proposition 4), cm strictly wider at some draws
            "e" => {
                assert_eq!(k.co_eq_ca, k.n);
                assert_eq!(k.ca_in_cm, k.n);
                assert!(k.ca_eq_cm < k.n);
            }
            // f: co strictly inside ca, and ca consistently worse than cm
            "f" => {
                assert!(sh.gap_draws > k.n * 9 / 10);
                assert!(k.ca_in_cm <= k.n / 20);
                assert!(k.width_ca_cm.unwrap() > 1.0);
            }
            _ => unreachable!(),
        }
        if sh.gap_draws > 0 {
            let cx = sh.counterexample.as_ref().unwrap();
            assert!(cx.gap_lower.is_positive() || cx.gap_upper.is_positive());
            let att = cx.co_attained.as_ref().expect("co end attained");
            let want = if att.side == "lower" {
                &cx.co.lower
            } else {
                &cx.co.upper
            };
            assert_eq!(&att.value, want);
        }
    }
    // the cm bounds are the same in every setting (same base model)
    for r in &rows[1..] {
        assert!(r.a.cm.result.same_bounds(&rows[0].a.cm.result));
    }

    // ---- paper formula checks ----
    let lco_c = check_lco_c();
    let prop4_e = check_prop4_e();
    let hand = hand_built_c();
    let hand_cmp = {
        let aug = load("jonzon_c.cobound");
        let a = analyse(&aug, Some(&base), 0, Some(&hand));
        a.at_data.unwrap()
    };
    assert_eq!(
        hand_cmp.cm,
        Interval {
            lower: q("51/100"),
            upper: q("77/100")
        }
    );
    assert_eq!(
        hand_cmp.ca,
        Interval {
            lower: q("-1/20"),
            upper: q("17/20")
        }
    );
    assert_eq!(
        hand_cmp.co.clone().unwrap(),
        Interval {
            lower: q("13/20"),
            upper: q("3/4")
        }
    );
    assert!(!hand_cmp.ca.within(&hand_cmp.cm));

    let report = render(&rows, &lco_c, &prop4_e, &hand, &hand_cmp);
    let path = repo_root().join("spec/reports/covariates.md");
    if std::env::var_os("CO_COV_UPDATE_REPORT").is_some() {
        std::fs::write(&path, &report).unwrap();
    }
    let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        on_disk == report,
        "spec/reports/covariates.md is out of date; run CO_COV_UPDATE_REPORT=1 cargo test -p co-cov --test jonzon"
    );
}

/// §5.3.1 in numbers: (co terms, all 16 paper terms matched, the 8 averaged terms are co
/// terms).
struct LcoCheck {
    co_terms: usize,
    matched: usize,
    avg_terms: usize,
    avg_in_co: usize,
}

fn check_lco_c() -> LcoCheck {
    let qy1 = "p{Y(X = 1) = 1}";
    let aug = with_query(&load("jonzon_c.cobound"), qy1);
    let co = solve(&aug, &SolveOptions::default(), &CddBackend)
        .unwrap()
        .result;
    let m = match_terms(&paper_lco_c(), &co.lower, &co.observables);
    let matched = m.iter().filter(|x| x.is_some()).count();
    let mut uniq: Vec<usize> = m.iter().flatten().copied().collect();
    uniq.sort_unstable();
    uniq.dedup();
    assert_eq!(co.lower.terms.len(), 16, "Lco in setting c has 16 terms");
    assert_eq!(
        matched, 16,
        "every term of the paper's Lco is a co term: {m:?}"
    );
    assert_eq!(uniq.len(), 16);
    // the averaged Balke-Pearl lower bound on P(Y(1)=1): its 2 x 4 terms are co terms
    let base = with_query(&load("jonzon_base.cobound"), qy1);
    let cm = solve(&base, &SolveOptions::default(), &CddBackend)
        .unwrap()
        .result;
    let ca = average_bounds(&cm, "S", 2).unwrap();
    let co_bounds::BoundExpr::Average(avg) = &ca.lower else {
        panic!()
    };
    let mut avg_terms = 0;
    let mut avg_in_co = 0;
    let mut rng = Rng::new(5);
    let points: Vec<Joint> = (0..24).map(|_| positive_joint(&mut rng)).collect();
    for st in &avg.strata {
        let b = st.bound.as_affine().unwrap();
        for t in &b.terms {
            avg_terms += 1;
            let found = co.lower.terms.iter().any(|ct| {
                points.iter().all(|j| {
                    let pc = j.observables(&co.observables, false).unwrap();
                    let pa = j.observables(&ca.observables, true).unwrap();
                    ct.eval(&|s| pc.get(s).cloned()).unwrap()
                        == t.eval(&|s| pa.get(s).cloned()).unwrap()
                })
            });
            avg_in_co += usize::from(found);
        }
    }
    assert_eq!((avg_terms, avg_in_co), (8, 8));
    LcoCheck {
        co_terms: co.lower.terms.len(),
        matched,
        avg_terms,
        avg_in_co,
    }
}

/// Proposition 4 (setting e): the co lower bound on P(Y(X=0)=1) equals the paper's `A`
/// (16 terms), and `L̄ = Lco` at every joint of the model sampled by the audit.
struct Prop4Check {
    co_terms: usize,
    matched: usize,
    draws: usize,
    equal: usize,
}

fn check_prop4_e() -> Prop4Check {
    let qy0 = "p{Y(X = 0) = 1}";
    let aug = with_query(&load("jonzon_e.cobound"), qy0);
    let co = solve(&aug, &SolveOptions::default(), &CddBackend)
        .unwrap()
        .result;
    let m = match_terms(&paper_a_e(), &co.lower, &co.observables);
    let matched = m.iter().filter(|x| x.is_some()).count();
    assert_eq!(co.lower.terms.len(), 16);
    assert_eq!(
        matched, 16,
        "every term of the paper's A is a co term: {m:?}"
    );
    let base = with_query(&load("jonzon_base.cobound"), qy0);
    let a = analyse(&aug, Some(&base), 90, None);
    let au = audit(&a);
    assert_eq!(au.containment.co_eq_ca, au.containment.n);
    // and at a joint of the model given as data
    let draws = au.containment.n;
    let cm = a.cm.result.clone();
    let mut rng = Rng::new(11);
    let sampler = co_cov::ScmSampler::new(&aug).unwrap();
    let d = sampler
        .draw(co_cov::sampler::Mode::Dense, &mut rng)
        .unwrap();
    let c = compare_at(&cm, &a.ca, a.co.result(), &d.joint).unwrap();
    assert_eq!(Some(c.ca.clone()), c.co);
    Prop4Check {
        co_terms: co.lower.terms.len(),
        matched,
        draws,
        equal: au.containment.co_eq_ca,
    }
}

#[test]
fn post_outcome_covariate_fails_the_validity_audit() {
    let aug = load("iv_post_outcome.cobound");
    let a = analyse(&aug, None, 150, None);
    assert!(a.base_derived);
    let h = a.hint.as_ref().unwrap();
    assert!(!h.holds);
    assert!(h
        .checks
        .iter()
        .any(|c| c.code == "h1_not_post_treatment" && !c.holds));
    let au = audit(&a);
    assert!(au.validity.conditional_violations > 0);
    let cx = au.validity.counterexample.as_ref().unwrap();
    assert!(cx.bound.starts_with("conditional_"));
    if cx.bound == "conditional_lower" {
        assert!(cx.value > cx.truth);
    } else {
        assert!(cx.value < cx.truth);
    }
    assert!(a.validity_verdict().contains("counterexample found"));
}

#[test]
fn ancillary_role_gives_cm_and_ca_only() {
    let base = load("jonzon_base.cobound");
    let req = CovariateRequest {
        base: Some(&base),
        augmented: None,
        covariate: "S",
        levels: Some(3),
        data: None,
    };
    let a = covariate_bounds(&req, &CovariateOptions::default(), &CddBackend).unwrap();
    assert!(matches!(a.co, CoStatus::NotApplicable));
    assert!(a.audit.is_none() && a.hint.is_none());
    assert_eq!(a.ca.lower.n_terms(), 3 * a.cm.result.lower.terms.len());
    // levels are required
    let req = CovariateRequest {
        levels: None,
        ..req
    };
    assert!(covariate_bounds(&req, &CovariateOptions::default(), &CddBackend).is_err());
}

#[test]
fn base_by_deletion() {
    // setting a: deleting S gives the Balke-Pearl model, so cm is the same
    let a = analyse(&load("jonzon_a.cobound"), None, 0, None);
    assert!(a.base_derived);
    let explicit = analyse(
        &load("jonzon_a.cobound"),
        Some(&load("jonzon_base.cobound")),
        0,
        None,
    );
    assert!(a.cm.result.same_bounds(&explicit.cm.result));
    // setting f: deletion drops Z -> S -> X, so the derived base has no instrument (pass it)
    let f = analyse(&load("jonzon_f.cobound"), None, 0, None);
    assert!(!f.cm.result.same_bounds(&explicit.cm.result));
    assert!(f
        .notes
        .iter()
        .any(|n| n.contains("not a latent projection")));
}

fn render(
    rows: &[Row],
    lco: &LcoCheck,
    p4: &Prop4Check,
    hand: &Joint,
    hc: &co_cov::Comparison,
) -> String {
    let mut r = String::new();
    let w = &mut r;
    let _ = writeln!(w, "# Covariate-averaged and covariate-optimal bounds: Jonzon et al. (2025) settings (card V1)\n");
    let _ = writeln!(
        w,
        "Generated by `crates/co-cov/tests/jonzon.rs` (`CO_COV_UPDATE_REPORT=1 cargo test -p co-cov --test jonzon`); \
         the test fails if this file is out of date. Do not edit by hand.\n"
    );
    let _ = writeln!(w, "Paper: Jonzon, Gabriel, Sjölander & Sachs, *Adding covariates to bounds: What is the question?*, arXiv:2502.03156v2 \
         (§5, §6, Figures 4–5, Table 1). Lean: `CausalOptim/Covariates.lean` (finite S): Prop. 1 is \
         `CausalOptim.Covariates.proposition1`, Prop. 2 is `CausalOptim.Covariates.proposition2`.\n");
    let _ = writeln!(w, "## Setup\n");
    let _ = writeln!(
        w,
        "* Models: `crates/co-cov/tests/data/jonzon_{{a..f}}.cobound` (Figure 5), `jonzon_fig4.cobound` (Figure 4), all \
         variables binary, query `p{{Y(X = 1) = 1}} - p{{Y(X = 0) = 1}}` (the causal risk difference). Sides are automatic.\n\
         * **cm**: the Balke-Pearl bound of the base model `jonzon_base.cobound` (Z → X → Y, X ↔ Y), the same in every setting.\n\
         * **ca**: `Σ_s p(S = s) · L_s(p(· | S = s))`, the symbolic `average` node over the S-conditional Balke-Pearl bounds \
         (bound-result schema 1.1).\n\
         * **co**: the bound of the S-augmented model, computed only when it is admissible in 2.0 (Conditions 1–2 with \
         OnlyR, no side relaxation). Otherwise \"unavailable in 2.0\" (needs a data-weighted objective, proposal §10.5).\n\
         * Audit: {SAMPLES} exact rational draws of `P_V` from each S-augmented model (seed {SEED}; dense, near-boundary \
         and sparse draws; draws with an empty conditioning stratum are skipped). Every variable gets a response \
         function; each latent set's members share a random joint distribution of response types, components are \
         independent. At each draw: cm, ca, co at `o(P_V)`; validity `L_s ≤ θ_s ≤ U_s` for every stratum with \
         `p(s) > 0` and `cm, ca, co ∋ θ`; symbolic ca against numeric averaging; containment and widths.\n"
    );
    let _ = writeln!(w, "## Results (binary S)\n");
    let _ = writeln!(
        w,
        "| Setting | S placement | co in 2.0 | co sides (L / R) | Hint | Draws | co⊆cm | co⊆ca | ca⊆cm | co=ca | ca=cm | w(co)/w(cm) | w(co)/w(ca) | w(ca)/w(cm) | Validity audit | ca sharp? |"
    );
    let _ = writeln!(
        w,
        "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
    );
    for row in rows {
        let a = &row.a;
        let au = audit(a);
        let k = &au.containment;
        let n = k.n;
        let (avail, sides) = match &a.co {
            CoStatus::Available(s) => (
                "admissible".to_string(),
                format!(
                    "{{{}}} / {{{}}}",
                    s.result.model_used.as_ref().map_or(String::new(), |m| m
                        .sides
                        .as_ref()
                        .map_or(String::new(), |s| s.left.join(", "))),
                    s.result.model_used.as_ref().map_or(String::new(), |m| m
                        .sides
                        .as_ref()
                        .map_or(String::new(), |s| s.right.join(", ")))
                ),
            ),
            _ => (
                "**unavailable** (OnlyR fails, Q120)".to_string(),
                "–".to_string(),
            ),
        };
        let with_co = a.co.result().is_some();
        let sharp = match &au.sharpness {
            Some(sh) if sh.gap_draws > 0 => {
                format!("no: gap at {}/{} draws", sh.gap_draws, au.used)
            }
            Some(_) => format!("consistent: ca = co at {}/{}", k.co_eq_ca, n),
            None => "not auditable".into(),
        };
        let _ = writeln!(
            w,
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            row.key,
            placement(&row.key),
            avail,
            sides,
            if a.hint.as_ref().unwrap().holds {
                "holds"
            } else {
                "fails"
            },
            n,
            if with_co {
                frac(k.co_in_cm, n)
            } else {
                "–".into()
            },
            if with_co {
                frac(k.co_in_ca, n)
            } else {
                "–".into()
            },
            frac(k.ca_in_cm, n),
            if with_co {
                frac(k.co_eq_ca, n)
            } else {
                "–".into()
            },
            frac(k.ca_eq_cm, n),
            r2(k.width_co_cm),
            r2(k.width_co_ca),
            r2(k.width_ca_cm),
            if au.validity.counterexample.is_none() {
                format!("no counterexample ({} strata)", au.validity.strata_checked)
            } else {
                "**counterexample**".into()
            },
            sharp
        );
    }
    let _ = writeln!(w, "\nOrdering lines as printed by the engine:\n");
    for row in rows {
        let au = audit(&row.a);
        let _ = writeln!(
            w,
            "* {}: {}",
            row.key,
            ordering_summary(&au.containment, row.a.co.result().is_some())
        );
    }
    let _ = writeln!(w, "\n### Paper Table 1 (10⁵ simulations each)\n");
    let _ = writeln!(
        w,
        "| Setting | co⊆cm | co⊆ca | ca⊆cm | w(co)/w(cm) | w(co)/w(ca) | w(ca)/w(cm) |"
    );
    let _ = writeln!(w, "|---|---|---|---|---|---|---|");
    for (k, v) in PAPER {
        let _ = writeln!(
            w,
            "| {k} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} |",
            v[0], v[1], v[2], v[3], v[4], v[5]
        );
    }
    let _ = writeln!(w, "\nWidth ratios and inclusion frequencies depend on the distribution of the draws, which is not the paper's \
         (its simulation design is in the supplement, not reproduced here). Only the qualitative pattern is compared.\n");

    let _ = writeln!(w, "## Agreement with the paper\n");
    let _ = writeln!(w, "| Statement (paper) | Here | Agrees |");
    let _ = writeln!(w, "|---|---|---|");
    let st = |k: &str| rows.iter().find(|r| r.key == k).map(|r| &r.a).unwrap();
    let cnt = |k: &str| audit(st(k)).containment.clone();
    let (ka, kb, kc, kd, ke, kf) = (cnt("a"), cnt("b"), cnt("c"), cnt("d"), cnt("e"), cnt("f"));
    let _ = writeln!(w, "| §6.1: co is admissible (computable by causaloptim) in all settings a–f | co admissible in 2.0 in a–f | yes |");
    let _ = writeln!(w, "| §6.1: every bound valid in every simulation, including f | no validity counterexample in any setting ({} draws in total) | yes |",
        rows.iter().filter(|r| r.key != "fig4").map(|r| audit(&r.a).used).sum::<usize>());
    let _ = writeln!(
        w,
        "| Table 1: co ⊆ cm and co ⊆ ca always | co ⊆ cm and co ⊆ ca at every draw in a–f | yes |"
    );
    let _ = writeln!(w, "| §6.1: all three coincide in a and b | co = ca = cm at {}/{} (a) and {}/{} (b) draws | yes |", ka.co_eq_cm.min(ka.ca_eq_cm), ka.n, kb.co_eq_cm.min(kb.ca_eq_cm), kb.n);
    let _ = writeln!(w, "| §6.1: in c, co strictly narrower than ca and cm | co ≠ ca at {}/{}, co ≠ cm at {}/{} | yes |", kc.n - kc.co_eq_ca, kc.n, kc.n - kc.co_eq_cm, kc.n);
    let _ = writeln!(w, "| §6.1: d similar to c; ca ⊄ cm in d (Table 1: ca ⊆ cm 0.56) | co ≠ ca at {}/{}; ca ⊆ cm at {} | yes |", kd.n - kd.co_eq_ca, kd.n, frac(kd.ca_in_cm, kd.n));
    let _ = writeln!(w, "| §6.1: cm is the same in c and d | identical symbolic cm (same base model) in every setting | yes |");
    let _ = writeln!(w, "| §5.2 Prop. 4 / §6.1: in e, ca = co (ca sharp); cm strictly wider (Cai et al. 2007: ca ⊆ cm) | ca = co at {}/{}, ca ⊆ cm at {}/{}, ca = cm at {}/{} | yes |", ke.co_eq_ca, ke.n, ke.ca_in_cm, ke.n, ke.ca_eq_cm, ke.n);
    let _ = writeln!(w, "| §5.2: in e, the co lower bound on P(Y(X=0)=1) is `max(A)`, 16 terms | co has {} lower terms; all 16 terms of `A` are co terms ({} matched); `L̄ = Lco` at {}/{} sampled joints | yes |", p4.co_terms, p4.matched, p4.equal, p4.draws);
    let _ = writeln!(w, "| §5.3.1: in c, Lco (lower, P(Y(X=1)=1)) has 16 terms and contains the 8 terms of L̄; L̄ not sharp | co has {} lower terms, all 16 printed terms matched ({}); {}/{} terms of L̄ are co terms | yes |", lco.co_terms, lco.matched, lco.avg_in_co, lco.avg_terms);
    let _ = writeln!(w, "| §6.1: in f, co strictly inside ca, ca consistently worse than cm (Table 1: ca ⊆ cm 0.00) | co ≠ ca at {}/{}; ca ⊆ cm at {}/{} (all of them ties ca = cm: {}); mean w(ca)/w(cm) {} | yes |", kf.n - kf.co_eq_ca, kf.n, kf.ca_in_cm, kf.n, kf.ca_eq_cm, r2(kf.width_ca_cm));
    let _ = writeln!(w, "| Table 1: ca ⊆ cm in **every** simulation of c (1.00) | ca ⊆ cm at {}/{} draws; exact counterexample below | **no** (see below) |", kc.ca_in_cm, kc.n);
    let _ = writeln!(w, "| §5.3.2, Figure 4: θ is identified by back-door adjustment for S; averaged Balke-Pearl bounds are not sharp | co **unavailable in 2.0**: the query depends on the left-side S (OnlyR fails, Q120), so the sharpness audit cannot run; ca ⊆ cm at {} | not computable in 2.0 |", frac(cnt("fig4").ca_in_cm, cnt("fig4").n));

    let _ = writeln!(w, "\n### Setting c: ca ⊄ cm (exact counterexample)\n");
    let _ = writeln!(
        w,
        "Table 1 reports ca ⊆ cm in 100% of the paper's simulations of setting c. That is a property of the simulation \
         design, not of the model: Cai et al. (2007) prove ca ⊆ cm when S ⫫ Z, and in setting c S is a confounded parent \
         of Z. When S drives both Z and X, the marginal Z–X association (through S) makes cm narrow (cm stays valid here: the audit finds no counterexample, and the paper reports \
         the same), while within a stratum of S the instrument is weak and the conditional \
         bounds are wide.\n\n\
         Hand-built structural model of setting c (also `hand_built_c` in the test): Ul, Ur ~ Bern(1/2); S = Ul xor eS; \
         Z = S xor eZ; X = S if eX = 0, else Z·Ur; Y = X xor (Ur·eY); eS, eZ ~ Bern(1/10), eX ~ Bern(1/5), \
         eY ~ Bern(1/4); true θ = 3/4. Its observed distribution P(S, Z, X, Y):\n"
    );
    let _ = writeln!(w, "| S | Z | X | Y | P |");
    let _ = writeln!(w, "|---|---|---|---|---|");
    for (c, p) in &hand.cells {
        if num_traits::Zero::is_zero(p) {
            continue;
        }
        let _ = writeln!(
            w,
            "| {} | {} | {} | {} | {} |",
            c[0],
            c[1],
            c[2],
            c[3],
            num::to_string(p)
        );
    }
    let _ = writeln!(w, "\n* cm = {}\n* ca = {} (both strata: p(S = s) = 1/2, conditional bound equal to ca)\n* co = {}\n",
        iv(&hc.cm), iv(&hc.ca), iv(hc.co.as_ref().unwrap()));
    let _ = writeln!(w, "So ca ⊄ cm while co ⊊ cm ∩ ca. An independent check (Python `fractions`, evaluating \
        `spec/examples/balke-pearl.bound.json`, which is checked against causaloptim 1.1.0, at P(X, Y | Z) and at \
        P(X, Y | Z, S = s)) gives the same cm and ca.\n");
    if let Some(e) = &audit(st("c")).containment.ca_not_in_cm {
        let _ = writeln!(w, "The audit's first sampled draw with ca ⊄ cm in setting c (draw {}): cm = {}, ca = {}.\n", e.draw, iv(&e.cm), iv(&e.ca));
    }

    let _ = writeln!(
        w,
        "### Sharpness counterexamples (Prop. 2 made computational)\n"
    );
    let _ = writeln!(w, "Where ca is strictly wider than co at some `P_O` of the S-augmented model, ca is not sharp: co is valid, so \
        no `P_V` with that `P_O` attains ca's end, and the S-conditional bounds are not uniformly sharp (Prop. 2, \
        `CausalOptim.Covariates.proposition2`; S finite and observed, conditional bounds pointwise valid). The audit \
        reports the draw with the largest gap, the `P_V` it came from, and an exact optimal response-type \
        distribution of the co LP attaining co's end (co-cert `mint_at`).\n");
    let _ = writeln!(
        w,
        "| Setting | Draw | ca | co | gap lower | gap upper | co end attained |"
    );
    let _ = writeln!(w, "|---|---|---|---|---|---|---|");
    for row in rows {
        let Some(sh) = audit(&row.a).sharpness.as_ref() else {
            continue;
        };
        let Some(cx) = &sh.counterexample else {
            continue;
        };
        let att = cx.co_attained.as_ref().map_or("–".to_string(), |a| {
            format!("{} = {}", a.side, num::to_string(&a.value))
        });
        let _ = writeln!(
            w,
            "| {} | {} | {} | {} | {:.4} | {:.4} | {} |",
            row.key,
            cx.draw,
            iv(&cx.ca),
            iv(&cx.co),
            num::to_f64(&cx.gap_lower),
            num::to_f64(&cx.gap_upper),
            att
        );
    }
    let _ = writeln!(w, "\nThe full exact distributions are in the JSON output: `causaloptim2 covariates crates/co-cov/tests/data/jonzon_c.cobound \
        --covariate S --base crates/co-cov/tests/data/jonzon_base.cobound --samples {SAMPLES} --format json --exact` \
        (`audit.sharpness.counterexample`).\n");

    let _ = writeln!(w, "## Validity hint\n");
    let _ = writeln!(w, "The hint (proposal §6.5; planner's derivation, **a hint, not a guarantee**) checks: H0 the augmented DAG adds no \
        edge among base variables except out of S and no latent set across base sides; H1 S is not a descendant of the \
        base right side; H2 the exogenous variables of the base left side are d-separated from those of the right side \
        given S (`U_L ⫫ U_R | S`). It holds in a–f and Figure 4, and the audit finds no counterexample there.\n\n\
        Proposal §6.5 expected setting f to violate the planner's criterion. With the criterion formalized as H0–H2 it \
        holds in f: given S, Z is independent of X (relevance is lost) but the IV conditions still hold within strata, \
        and the audit confirms validity, as the paper's simulations did. The extra clause \"S does not open paths into \
        the instrument\" is not used: conditioning on the collider S opens Z → S ← Ul, which joins left-side variables only \
        (Ul is a parent of Z anyway).\n\n\
        Negative control (`iv_post_outcome.cobound`, S a child of Y): H1 and H2 fail and the audit finds an exact \
        counterexample `L_s > θ_s` (test `post_outcome_covariate_fails_the_validity_audit`).\n");
    let _ = writeln!(w, "## Reproduce\n");
    let _ = writeln!(w, "```\ncausaloptim2 covariates crates/co-cov/tests/data/jonzon_e.cobound --covariate S \\\n    --base crates/co-cov/tests/data/jonzon_base.cobound --samples {SAMPLES} --seed {SEED}\n```\n");
    let _ = writeln!(w, "Add `--data FILE` (CSV with columns S, Z, X, Y and a `prob` or `count` column) to compare cm, ca and co at data, \
        `--format json --exact` for the exact audit, and `--average-out ca.json` to export ca as a bound-result document \
        (schema 1.1), which `causaloptim2 eval` evaluates.");
    r
}
