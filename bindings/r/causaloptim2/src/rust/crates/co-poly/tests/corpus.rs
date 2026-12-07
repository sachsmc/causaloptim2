//! Acceptance tests against the original golden corpus (card E3).
//! E6 differential cases are covered separately by the co-bounds E5 harness.
//!
//! 1. For every `ok` corpus case and both sides, H→V of the stored dual H-representation gives
//!    exactly the stored rcdd vertex set (as a set of exact rational vectors). It is in fact
//!    row-for-row identical to rcdd's `scdd` output, vertices *and* the other rows (rays,
//!    lines), and that is checked too.
//! 2. At every stored sample point (and extra point), the exact primal LP
//!    `min/max c0·q  s.t.  R q = (1, p), q ≥ 0` attains exactly the stored lower/upper bound,
//!    with a verified dual certificate; the dual-side LP over the stored H-representation
//!    attains the same value. Points that violate the observable constraints give an
//!    infeasible primal LP (with a verified Farkas certificate) and an unbounded dual LP.
//!    The primal LPs of `iv_med_explicit` (|q| = 256, ~2.6 s each, as in rcdd) run at 3 points
//!    by default and at all points in the ignored `lp_primal_optima_at_every_point_full`.
//! 3. Redundancy removal keeps the vertex set.

mod common;

use co_poly::{canonicalize_h, h_to_v, solve_lp, Generator, HRep, Lp, LpStatus, Rational, Sense};
use common::*;

#[test]
fn corpus_has_expected_shape() {
    let all = corpus_cases();
    // Baseline is 38 cases from 1.x plus 4 observation-regime cases of card X1
    // (42 total / 38 ok); E6 adds 254 differential (diff-*) cases on top, so totals
    // are asserted as floors, not exact counts, and X1 cases are checked by name
    // (a floor alone would not notice X1 cases being dropped under the E6 bulk).
    assert!(
        all.len() >= 42,
        "corpus is missing baseline cases: {}",
        all.len()
    );
    assert!(
        ok_cases().len() >= 38,
        "corpus is missing baseline ok cases"
    );
    for x1 in [
        "iv_bivariate",
        "iv_experimental_arm",
        "iv_missing_cell",
        "iv_missing_x1_z1",
    ] {
        assert!(
            all.iter().any(|(id, _)| id.as_str() == x1),
            "card X1 case missing from corpus: {x1}"
        );
    }
}

#[test]
fn h_to_v_reproduces_rcdd_vertices_on_every_corpus_case() {
    let mut checked = 0;
    for (cid, d) in ok_cases() {
        for side in ["min", "max"] {
            let dual = &d["dual"][side];
            let h = HRep::from_rcdd_rows(&str_rows(&dual["hrep"]["rows"])).unwrap();
            let v = h_to_v(&h).unwrap_or_else(|e| panic!("{cid}/{side}: {e}"));

            // Acceptance criterion: identical vertex sets as exact rational vectors.
            let ours = as_set(v.points().map(<[Rational]>::to_vec));
            let theirs = as_set(qmat(&dual["vertices"]));
            assert_eq!(ours, theirs, "{cid}/{side}: vertex sets differ");
            assert_eq!(
                dual["n_vertices"].as_u64().unwrap() as usize,
                ours.len(),
                "{cid}/{side}"
            );

            // Stronger: same order, and the remaining rows (rays, lines) identical too.
            let ours_ordered: Vec<Vec<Rational>> = v.points().map(<[Rational]>::to_vec).collect();
            assert_eq!(
                ours_ordered,
                qmat(&dual["vertices"]),
                "{cid}/{side}: vertex order"
            );
            let ours_other: Vec<Vec<Rational>> = rcdd_rows_q(&v.to_rcdd_rows())
                .into_iter()
                .zip(v.generators())
                .filter(|(_, g)| !matches!(g, Generator::Point(_)))
                .map(|(r, _)| r)
                .collect();
            let theirs_other = rcdd_rows_q(&str_rows(&dual["other_vrep_rows"]));
            assert_eq!(ours_other, theirs_other, "{cid}/{side}: rays/lines differ");

            // Every vertex satisfies the H-representation exactly.
            for x in v.points() {
                assert!(h.contains(x), "{cid}/{side}: vertex outside the polyhedron");
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 2 * ok_cases().len());
}

fn points(d: &serde_json::Value) -> Vec<(Vec<Rational>, Rational, Rational, bool)> {
    let mut out = Vec::new();
    for key in ["sample_points", "extra_points"] {
        if let Some(arr) = d[key].as_array() {
            for pt in arr {
                out.push((
                    qvec(&pt["p"]),
                    q(&pt["lower"]),
                    q(&pt["upper"]),
                    pt["satisfies_observable_constraints"].as_bool().unwrap(),
                ));
            }
        }
    }
    out
}

/// Check a Farkas certificate `y` for an infeasible H-representation: the combination
/// `Σ y_i H_i` has zero coefficients and a negative constant, while `y_i ≥ 0` on inequality
/// rows (so `Σ y_i H_i·(1, x) ≥ 0` would be required for any feasible `x`).
fn check_farkas(h: &HRep, y: &[Rational]) -> Result<(), String> {
    for (i, yi) in y.iter().enumerate() {
        if !h.is_linearity(i) && yi.is_negative() {
            return Err(format!("certificate {i} negative on an inequality row"));
        }
    }
    let combo: Vec<Rational> = (0..=h.dim())
        .map(|j| h.rows().iter().zip(y).map(|(r, yi)| &r[j] * yi).sum())
        .collect();
    if combo[1..].iter().any(|c| !c.is_zero()) || !combo[0].is_negative() {
        return Err(format!("not a Farkas certificate: combination {combo:?}"));
    }
    Ok(())
}

/// Primal LPs with more than this many variables (only `iv_med_explicit`, |q| = 256, about
/// 2.6 s per LP in cddlib, the same as rcdd's `lpcdd`) are solved at `HEAVY_POINTS` points in
/// the default run; `lp_primal_optima_at_every_point_full` (ignored by default) solves all.
const HEAVY_Q: usize = 64;
const HEAVY_POINTS: usize = 3;

#[test]
fn lp_optima_equal_stored_bounds_at_every_point() {
    lp_check(false);
}

#[test]
#[ignore = "slow (about 2 minutes): every primal LP of iv_med_explicit; run with --ignored"]
fn lp_primal_optima_at_every_point_full() {
    lp_check(true);
}

fn lp_check(full: bool) {
    let mut n_opt = 0;
    let mut n_primal = 0;
    let mut n_infeasible = 0;
    for (cid, d) in ok_cases() {
        let r = qmat(&d["R"]);
        let c0 = qvec(&d["c0"]);
        let obj: Vec<Rational> = std::iter::once(Rational::zero())
            .chain(c0.iter().cloned())
            .collect();
        let hmin = HRep::from_rcdd_rows(&str_rows(&d["dual"]["min"]["hrep"]["rows"])).unwrap();
        let hmax = HRep::from_rcdd_rows(&str_rows(&d["dual"]["max"]["hrep"]["rows"])).unwrap();
        for (k, (p, lower, upper, feasible)) in points(&d).into_iter().enumerate() {
            let region = primal_region(&r, &p);
            let dual_obj: Vec<Rational> = [Rational::zero(), Rational::one()]
                .into_iter()
                .chain(p.iter().cloned())
                .collect();
            let do_primal = full || region.dim() <= HEAVY_Q || k < HEAVY_POINTS;
            for (sense, want, hdual, dual_sense) in [
                (Sense::Minimize, &lower, &hmin, Sense::Maximize),
                (Sense::Maximize, &upper, &hmax, Sense::Minimize),
            ] {
                let lp = Lp::new(region.clone(), obj.clone(), sense).unwrap();
                let sol = if do_primal || !feasible {
                    Some(solve_lp(&lp).unwrap())
                } else {
                    None
                };
                let dlp = Lp::new(hdual.clone(), dual_obj.clone(), dual_sense).unwrap();
                let dsol = solve_lp(&dlp).unwrap();
                if feasible {
                    if let Some(sol) = sol {
                        assert_eq!(sol.status, LpStatus::Optimal, "{cid} point {k} {sense:?}");
                        assert_eq!(
                            sol.optimum.as_ref(),
                            Some(want),
                            "{cid} point {k} {sense:?}"
                        );
                        sol.check_optimal(&lp)
                            .unwrap_or_else(|e| panic!("{cid} point {k} {sense:?}: {e}"));
                        n_primal += 1;
                    }
                    assert_eq!(dsol.status, LpStatus::Optimal, "{cid} point {k} dual");
                    assert_eq!(dsol.optimum.as_ref(), Some(want), "{cid} point {k} dual");
                    dsol.check_optimal(&dlp)
                        .unwrap_or_else(|e| panic!("{cid} point {k} dual {dual_sense:?}: {e}"));
                    n_opt += 1;
                } else {
                    let sol = sol.unwrap();
                    assert_eq!(sol.status, LpStatus::Inconsistent, "{cid} point {k}");
                    check_farkas(&region, sol.dual_direction.as_ref().unwrap())
                        .unwrap_or_else(|e| panic!("{cid} point {k}: {e}"));
                    assert_eq!(dsol.status, LpStatus::DualInconsistent, "{cid} point {k}");
                    // The returned direction improves the objective without leaving the region.
                    let dir = dsol.primal_direction.as_ref().unwrap();
                    let gain = co_poly::rational::dot(&dual_obj[1..], dir);
                    match dual_sense {
                        Sense::Maximize => assert!(gain.is_positive(), "{cid} point {k}"),
                        Sense::Minimize => assert!(gain.is_negative(), "{cid} point {k}"),
                    }
                    for (i, row) in hdual.rows().iter().enumerate() {
                        let s = co_poly::rational::dot(&row[1..], dir);
                        assert!(
                            if hdual.is_linearity(i) {
                                s.is_zero()
                            } else {
                                !s.is_negative()
                            },
                            "{cid} point {k}: direction leaves the region"
                        );
                    }
                    n_infeasible += 1;
                }
            }
        }
    }
    // 34 cases x 20 sample points x 2 senses, plus the extra points.
    assert!(n_opt >= 34 * 20 * 2, "only {n_opt} optimal dual-side LPs");
    let skipped = if full { 0 } else { (20 - HEAVY_POINTS) * 2 };
    assert!(
        n_primal + skipped >= 34 * 20 * 2,
        "only {n_primal} optimal primal LPs"
    );
    eprintln!(
        "{n_opt} dual-side and {n_primal} primal LP optima checked; {n_infeasible} infeasible"
    );
    assert!(
        n_infeasible >= 2,
        "the iv_ate infeasible extra point must be exercised"
    );
}

#[test]
fn redundancy_removal_keeps_the_vertex_set() {
    for (cid, d) in ok_cases() {
        for side in ["min", "max"] {
            let dual = &d["dual"][side];
            let h = HRep::from_rcdd_rows(&str_rows(&dual["hrep"]["rows"])).unwrap();
            let c = canonicalize_h(&h).unwrap();
            assert_eq!(c.new_position.len(), h.len(), "{cid}/{side}");
            assert!(c.rep.len() <= h.len());
            let v = h_to_v(&c.rep).unwrap();
            assert_eq!(
                as_set(v.points().map(<[Rational]>::to_vec)),
                as_set(qmat(&dual["vertices"])),
                "{cid}/{side}: canonical form changed the vertex set"
            );
            // Canonical form is a fixed point.
            let c2 = canonicalize_h(&c.rep).unwrap();
            assert!(c2.redundant.is_empty(), "{cid}/{side}");
            assert_eq!(c2.rep.len(), c.rep.len(), "{cid}/{side}");
        }
    }
}
