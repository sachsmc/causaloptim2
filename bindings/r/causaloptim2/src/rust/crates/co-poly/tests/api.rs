//! API behaviour on small hand-checked examples, edge cases and concurrency.

use std::collections::BTreeSet;

use co_poly::{
    canonicalize_h, canonicalize_v, cdd_arithmetic, default_backend, h_to_v, remove_redundancy,
    solve_lp, v_to_h, Generator, HRep, Lp, LpSolver, LpStatus, PolyError, Rational, RowFate, Sense,
    VRep,
};

fn q(s: &str) -> Rational {
    s.parse().unwrap()
}

fn row(v: &[&str]) -> Vec<Rational> {
    v.iter().map(|s| q(s)).collect()
}

/// 0 <= x <= 1, 0 <= y <= 1 (cdd rows: b + a.x >= 0).
fn unit_square() -> HRep {
    HRep::new(
        2,
        vec![
            row(&["0", "1", "0"]),
            row(&["1", "-1", "0"]),
            row(&["0", "0", "1"]),
            row(&["1", "0", "-1"]),
        ],
        [],
    )
    .unwrap()
}

fn points(v: &VRep) -> BTreeSet<Vec<Rational>> {
    v.points().map(<[Rational]>::to_vec).collect()
}

#[test]
fn backend_identity() {
    assert_eq!(default_backend().name(), "cddlib");
    assert_eq!(cdd_arithmetic(), "GMP rational");
}

#[test]
fn square_round_trip() {
    let v = h_to_v(&unit_square()).unwrap();
    assert_eq!(v.rays().count() + v.lines().count(), 0);
    let want: BTreeSet<_> = [["0", "0"], ["1", "0"], ["0", "1"], ["1", "1"]]
        .iter()
        .map(|p| row(p))
        .collect();
    assert_eq!(points(&v), want);
    let h = v_to_h(&v).unwrap();
    assert_eq!(h.len(), 4);
    assert!(h.linearity().is_empty());
    // Same polyhedron: its vertices are again the square's.
    assert_eq!(points(&h_to_v(&h).unwrap()), want);
}

#[test]
fn rays_and_lines() {
    // { (x, y) : x >= 1 } = (1, 0) + cone{(1, 0)} + span{(0, 1)}
    let h = HRep::new(2, vec![row(&["-1", "1", "0"])], []).unwrap();
    let v = h_to_v(&h).unwrap();
    assert_eq!(v.points().count(), 1);
    assert_eq!(
        v.rays().collect::<Vec<_>>(),
        vec![row(&["1", "0"]).as_slice()]
    );
    assert_eq!(v.lines().count(), 1);
    let line = v.lines().next().unwrap();
    assert!(line[0].is_zero() && !line[1].is_zero());
    let p = v.points().next().unwrap();
    assert_eq!(p[0], q("1"));
    // and back
    let h2 = v_to_h(&v).unwrap();
    assert_eq!(points(&h_to_v(&h2).unwrap()).len(), 1);

    // An equality: the line x = y through the origin.
    let h = HRep::new(2, vec![row(&["0", "1", "-1"])], [0]).unwrap();
    let v = h_to_v(&h).unwrap();
    assert_eq!(v.lines().count(), 1);
    assert_eq!(v.rays().count(), 0);
    let l = v.lines().next().unwrap();
    assert_eq!(l[0], l[1]);
}

#[test]
fn cone_apex_is_reported() {
    // { x >= 0, y >= 0 }: cddlib lists only the two rays; h_to_v adds the apex.
    let h = HRep::new(2, vec![row(&["0", "1", "0"]), row(&["0", "0", "1"])], []).unwrap();
    let v = h_to_v(&h).unwrap();
    assert_eq!(
        v.points().collect::<Vec<_>>(),
        vec![row(&["0", "0"]).as_slice()]
    );
    assert_eq!(v.rays().count(), 2);
    // V -> H needs a point; with the apex it round-trips.
    assert_eq!(points(&h_to_v(&v_to_h(&v).unwrap()).unwrap()), points(&v));
    let rays_only = VRep::new(
        2,
        v.generators()
            .iter()
            .filter(|g| !matches!(g, Generator::Point(_)))
            .cloned()
            .collect(),
    )
    .unwrap();
    assert!(matches!(
        v_to_h(&rays_only),
        Err(PolyError::InvalidInput(_))
    ));
}

#[test]
fn empty_and_whole_space() {
    // x >= 1 and x <= 0: empty.
    let h = HRep::new(1, vec![row(&["-1", "1"]), row(&["0", "-1"])], []).unwrap();
    let v = h_to_v(&h).unwrap();
    assert!(v.is_empty(), "{v:?}");
    let back = v_to_h(&v).unwrap();
    assert!(h_to_v(&back).unwrap().is_empty());

    // No rows: all of R^2 = origin + two lines.
    let h = HRep::new(2, vec![], []).unwrap();
    let v = h_to_v(&h).unwrap();
    assert_eq!(v.points().count(), 1);
    assert_eq!(v.lines().count(), 2);
}

#[test]
fn redundancy_and_implicit_linearity() {
    // x >= 0, x <= 0 (implicit equality), y >= 0, y >= -1 (redundant), y >= 0 again (duplicate)
    let h = HRep::new(
        2,
        vec![
            row(&["0", "1", "0"]),
            row(&["0", "-1", "0"]),
            row(&["0", "0", "1"]),
            row(&["1", "0", "1"]),
            row(&["0", "0", "1"]),
        ],
        [],
    )
    .unwrap();
    let c = canonicalize_h(&h).unwrap();
    assert!(!c.implied_linearity.is_empty());
    assert_eq!(c.rep.linearity().len(), 1);
    assert_eq!(c.rep.len(), 2, "{:?}", c.rep);
    assert_eq!(c.new_position.len(), 5);
    assert_eq!(c.new_position[3], RowFate::Removed);
    assert!(
        matches!(
            c.new_position[4],
            RowFate::DuplicateOf(2) | RowFate::Removed
        ) || matches!(
            c.new_position[2],
            RowFate::DuplicateOf(4) | RowFate::Removed
        )
    );
    // same polyhedron
    assert_eq!(
        points(&h_to_v(&c.rep).unwrap()),
        points(&h_to_v(&h).unwrap())
    );
    assert_eq!(remove_redundancy(&h).unwrap(), c.rep);
}

#[test]
fn canonicalize_vrep() {
    // Square vertices + an interior point + a duplicate vertex.
    let gens = [
        ["0", "0"],
        ["1", "0"],
        ["1/2", "1/2"],
        ["0", "1"],
        ["1", "1"],
        ["1", "0"],
    ]
    .iter()
    .map(|p| Generator::Point(row(p)))
    .collect();
    let v = VRep::new(2, gens).unwrap();
    let c = canonicalize_v(&v).unwrap();
    assert_eq!(c.rep.len(), 4);
    assert_eq!(c.new_position[2], RowFate::Removed);
    assert_eq!(points(&c.rep), points(&h_to_v(&unit_square()).unwrap()));
}

#[test]
fn lp_optimal_unbounded_infeasible() {
    // max x + 2y on the unit square = 3 at (1, 1)
    let lp = Lp::new(unit_square(), row(&["0", "1", "2"]), Sense::Maximize).unwrap();
    let s = solve_lp(&lp).unwrap();
    assert_eq!(s.status, LpStatus::Optimal);
    assert_eq!(s.optimum, Some(q("3")));
    assert_eq!(s.primal, Some(row(&["1", "1"])));
    s.check_optimal(&lp).unwrap();
    // c = sum_i y_i A_i with A = -(row coefficients): rows 1 and 3 (x <= 1, y <= 1) are active
    assert_eq!(s.dual, Some(row(&["0", "1", "0", "2"])));

    // min 1/2 + x - y = -1/2 at (0, 1)
    let lp = Lp::new(unit_square(), row(&["1/2", "1", "-1"]), Sense::Minimize).unwrap();
    let s = solve_lp(&lp).unwrap();
    assert_eq!(s.optimum, Some(q("-1/2")));
    s.check_optimal(&lp).unwrap();
    let s2 = solve_lp(&lp.clone().with_solver(LpSolver::CrissCross)).unwrap();
    assert_eq!(s2.optimum, Some(q("-1/2")));
    s2.check_optimal(&lp).unwrap();

    // max x subject to x >= 0: unbounded
    let h = HRep::new(1, vec![row(&["0", "1"])], []).unwrap();
    let s = solve_lp(&Lp::new(h, row(&["0", "1"]), Sense::Maximize).unwrap()).unwrap();
    assert_eq!(s.status, LpStatus::DualInconsistent);
    assert!(s.primal_direction.unwrap()[0].is_positive());
    assert!(s.optimum.is_none());

    // x >= 1, x <= 0: infeasible, with a certificate on the input rows
    let h = HRep::new(1, vec![row(&["-1", "1"]), row(&["0", "-1"])], []).unwrap();
    let s = solve_lp(&Lp::new(h, row(&["0", "1"]), Sense::Minimize).unwrap()).unwrap();
    assert_eq!(s.status, LpStatus::Inconsistent);
    let y = s.dual_direction.unwrap();
    assert_eq!(y.len(), 2);
    // y0 * (-1 + x) + y1 * (0 - x) = const < 0 with y >= 0
    assert!(!y[0].is_negative() && !y[1].is_negative());
    assert_eq!(y[0], y[1]);
    assert!(y[0].is_positive());
}

#[test]
fn lp_with_equalities() {
    // min x1 + x2 + x3  s.t.  x1 - x2 = 1/3, x >= 0: optimum 1/3 at (1/3, 0, 0)
    let h = HRep::new(
        3,
        vec![
            row(&["-1/3", "1", "-1", "0"]),
            row(&["0", "1", "0", "0"]),
            row(&["0", "0", "1", "0"]),
            row(&["0", "0", "0", "1"]),
        ],
        [0],
    )
    .unwrap();
    let lp = Lp::new(h, row(&["0", "1", "1", "1"]), Sense::Minimize).unwrap();
    let s = solve_lp(&lp).unwrap();
    assert_eq!(s.optimum, Some(q("1/3")));
    assert_eq!(s.primal, Some(row(&["1/3", "0", "0"])));
    s.check_optimal(&lp).unwrap();
}

#[test]
fn invalid_inputs_are_errors() {
    assert!(matches!(
        Lp::new(unit_square(), row(&["0", "1"]), Sense::Maximize),
        Err(PolyError::InvalidInput(_))
    ));
    assert!(HRep::new(2, vec![row(&["0", "1"])], []).is_err());
    assert!(VRep::new(2, vec![Generator::Ray(row(&["1"]))]).is_err());
}

#[test]
fn concurrent_calls_are_serialised_and_correct() {
    let want = points(&h_to_v(&unit_square()).unwrap());
    let handles: Vec<_> = (0..8)
        .map(|t| {
            std::thread::spawn(move || {
                let mut out = Vec::new();
                for k in 0..50 {
                    // scale the square by (t + k + 1) so every call differs
                    let s = Rational::from(t * 100 + k + 1);
                    let rows = unit_square()
                        .rows()
                        .iter()
                        .map(|r| {
                            let mut r = r.clone();
                            r[0] = &r[0] * &s;
                            r
                        })
                        .collect();
                    let h = HRep::new(2, rows, []).unwrap();
                    let v = h_to_v(&h).unwrap();
                    let lp = Lp::new(h, row(&["0", "1", "1"]), Sense::Maximize).unwrap();
                    let opt = solve_lp(&lp).unwrap().optimum.unwrap();
                    out.push((s, points(&v), opt));
                }
                out
            })
        })
        .collect();
    for h in handles {
        for (s, pts, opt) in h.join().unwrap() {
            let scaled: BTreeSet<Vec<Rational>> = want
                .iter()
                .map(|p| p.iter().map(|x| x * &s).collect())
                .collect();
            assert_eq!(pts, scaled);
            assert_eq!(opt, &s + &s);
        }
    }
}

#[test]
fn serde_shapes() {
    let h = unit_square();
    let json = serde_json::to_string(&h).unwrap();
    assert!(json.contains(r#""rows":[["0","1","0"]"#), "{json}");
    assert_eq!(serde_json::from_str::<HRep>(&json).unwrap(), h);
    let lp = Lp::new(h, row(&["0", "1", "2"]), Sense::Maximize).unwrap();
    let s = solve_lp(&lp).unwrap();
    let js = serde_json::to_string(&s).unwrap();
    assert!(
        js.contains(r#""status":"Optimal""#) && js.contains(r#""optimum":"3""#),
        "{js}"
    );
    assert_eq!(serde_json::from_str::<co_poly::LpSolution>(&js).unwrap(), s);
    // deserialisation validates
    assert!(serde_json::from_str::<HRep>(r#"{"dim":2,"rows":[["1"]],"linearity":[]}"#).is_err());
}
