//! The lrslib backend (card P2, feature `lrs`): agreement with cddlib.
//!
//! 1. On every `ok` corpus case and both sides, lrslib's H→V of the stored dual
//!    H-representation describes the same polyhedron as cddlib's (and rcdd's): the same
//!    lineality space, the same vertices modulo it, the same rays up to scaling
//!    ([`VRep::equivalent`]). Every lrslib vertex satisfies the H-representation exactly.
//! 2. Hand-checked small cases: a cube, rational input, a polyhedron with rays and lines, a
//!    cone, an empty polyhedron, the whole space, V→H with an affine hull, and input too large
//!    for 64-bit arithmetic (GMP from the start) or overflowing it (restart).
#![cfg(feature = "lrs")]

mod common;

use co_poly::{Cdd, Generator, HRep, Lrs, LrsArithmetic, PolyBackend, Rational, VRep};
use common::*;

fn q(v: &[i64]) -> Vec<Rational> {
    v.iter().map(|&x| Rational::from(x)).collect()
}

#[test]
fn lrs_h_to_v_matches_cdd_on_every_corpus_case() {
    let mut checked = 0;
    for (cid, d) in ok_cases() {
        for side in ["min", "max"] {
            let dual = &d["dual"][side];
            let h = HRep::from_rcdd_rows(&str_rows(&dual["hrep"]["rows"])).unwrap();
            let c = Cdd.h_to_v(&h).unwrap();
            let (l, arith) = Lrs
                .h_to_v_arith(&h)
                .unwrap_or_else(|e| panic!("{cid}/{side}: {e}"));
            assert!(
                l.equivalent(&c),
                "{cid}/{side}: lrslib and cddlib describe different polyhedra"
            );
            assert_eq!(
                l.points().count(),
                dual["n_vertices"].as_u64().unwrap() as usize,
                "{cid}/{side}: vertex count"
            );
            assert_eq!(l.rays().count(), c.rays().count(), "{cid}/{side}: rays");
            assert_eq!(l.lines().count(), c.lines().count(), "{cid}/{side}: lines");
            for x in l.points() {
                assert!(h.contains(x), "{cid}/{side}: vertex outside the polyhedron");
            }
            // 0/1 dual systems never leave 64-bit arithmetic
            assert_eq!(arith, LrsArithmetic::Long64, "{cid}/{side}");
            checked += 1;
        }
    }
    assert_eq!(checked, 76);
}

#[test]
fn cube_and_rational_input() {
    // [0,1]^3 scaled by 1/2 in x: 0 <= x <= 1/2, 0 <= y, z <= 1
    let mut rows = Vec::new();
    for j in 1..=3 {
        let mut lo = vec![Rational::zero(); 4];
        lo[j] = Rational::one();
        rows.push(lo);
        let mut hi = vec![Rational::zero(); 4];
        hi[0] = if j == 1 {
            Rational::new(1, 2)
        } else {
            Rational::one()
        };
        hi[j] = Rational::from(-1);
        rows.push(hi);
    }
    let h = HRep::new(3, rows, []).unwrap();
    let l = Lrs.h_to_v(&h).unwrap();
    assert_eq!(l.points().count(), 8);
    assert!(l.points().any(|p| p[0] == Rational::new(1, 2)));
    assert!(l.equivalent(&Cdd.h_to_v(&h).unwrap()));
    // and back
    let hl = Lrs.v_to_h(&l).unwrap();
    assert_eq!(hl.len(), 6);
    assert!(hl.equivalent(&Cdd.v_to_h(&l).unwrap()));
}

#[test]
fn rays_lines_cone_empty_whole_space() {
    // {(x, y, z) : y >= 0, x + y >= 1}: lineality z, rays
    let h = HRep::new(3, vec![q(&[0, 0, 1, 0]), q(&[-1, 1, 1, 0])], []).unwrap();
    let l = Lrs.h_to_v(&h).unwrap();
    let c = Cdd.h_to_v(&h).unwrap();
    assert!(l.equivalent(&c), "{l:?} vs {c:?}");
    assert_eq!(l.lines().count(), 1);

    // a pointed cone y >= 0, x - y >= 0: apex made explicit
    let h = HRep::new(2, vec![q(&[0, 0, 1]), q(&[0, 1, -1])], []).unwrap();
    let l = Lrs.h_to_v(&h).unwrap();
    assert!(l.equivalent(&Cdd.h_to_v(&h).unwrap()));
    assert_eq!(l.points().collect::<Vec<_>>(), vec![q(&[0, 0]).as_slice()]);

    // empty: x >= 1, x <= 0
    let h = HRep::new(1, vec![q(&[-1, 1]), q(&[0, -1])], []).unwrap();
    assert!(Lrs.h_to_v(&h).unwrap().is_empty());

    // empty with a free coordinate: feasibility failure after constructing lineality
    let h = HRep::new(2, vec![q(&[-1, 1, 0]), q(&[0, -1, 0])], []).unwrap();
    for _ in 0..20 {
        assert!(Lrs.h_to_v(&h).unwrap().is_empty());
    }

    // empty with an equation: x = 2, x <= 1
    let h = HRep::new(1, vec![q(&[-2, 1]), q(&[1, -1])], [0]).unwrap();
    assert!(Lrs.h_to_v(&h).unwrap().is_empty());

    // whole space (no rows)
    let h = HRep::new(2, vec![], []).unwrap();
    assert!(Lrs.h_to_v(&h).unwrap().equivalent(&Cdd.h_to_v(&h).unwrap()));

    // an affine line not through the origin: the point must not be replaced with the origin
    let h = HRep::new(2, vec![q(&[-2, 1, 0])], [0]).unwrap();
    let l = Lrs.h_to_v(&h).unwrap();
    assert!(l.equivalent(&Cdd.h_to_v(&h).unwrap()));
    for point in l.points() {
        assert!(h.contains(point));
    }

    // with an equation: x + y = 1, x >= 0, y >= 0 (a segment)
    let h = HRep::new(2, vec![q(&[-1, 1, 1]), q(&[0, 1, 0]), q(&[0, 0, 1])], [0]).unwrap();
    let l = Lrs.h_to_v(&h).unwrap();
    assert!(l.equivalent(&Cdd.h_to_v(&h).unwrap()));
    assert_eq!(l.points().count(), 2);
}

#[test]
fn v_to_h_with_affine_hull_and_rays() {
    // a triangle in the plane z = 1 of R^3
    let v = VRep::new(
        3,
        vec![
            Generator::Point(q(&[0, 0, 1])),
            Generator::Point(q(&[1, 0, 1])),
            Generator::Point(q(&[0, 1, 1])),
        ],
    )
    .unwrap();
    let hl = Lrs.v_to_h(&v).unwrap();
    let hc = Cdd.v_to_h(&v).unwrap();
    assert!(hl.equivalent(&hc), "{hl:?} vs {hc:?}");
    assert_eq!(hl.linearity().len(), 1);

    // a point plus a ray and a line
    let v = VRep::new(
        2,
        vec![
            Generator::Point(q(&[1, 1])),
            Generator::Ray(q(&[1, 0])),
            Generator::Line(q(&[1, 1])),
        ],
    )
    .unwrap();
    assert!(Lrs.v_to_h(&v).unwrap().equivalent(&Cdd.v_to_h(&v).unwrap()));
}

#[test]
fn bounded_integer_systems_match_cdd() {
    // Deterministic varied dimensions and degenerate faces; the origin is always feasible.
    let mut seed = 0x4956_424f_554e_4453u64;
    let mut next = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        seed
    };
    for case in 0..100 {
        let d = 1 + (next() % 5) as usize;
        let mut rows = Vec::new();
        for i in 0..d {
            for s in [-1, 1] {
                let mut r = vec![0; d + 1];
                r[0] = 1;
                r[i + 1] = s;
                rows.push(q(&r));
            }
        }
        for _ in 0..(next() % 8) {
            let mut r = vec![(next() % 4) as i64];
            r.extend((0..d).map(|_| (next() % 5) as i64 - 2));
            rows.push(q(&r));
        }
        let mut linearity = Vec::new();
        if case % 3 == 0 {
            let mut r = vec![0; d + 1];
            r[1 + (next() % d as u64) as usize] = 1;
            linearity.push(rows.len());
            rows.push(q(&r));
        }
        let h = HRep::new(d, rows, linearity).unwrap();
        let l = Lrs.h_to_v(&h).unwrap();
        let c = Cdd.h_to_v(&h).unwrap();
        assert!(l.equivalent(&c), "case {case}: {h:?}\nlrs={l:?}\ncdd={c:?}");
        assert!(l.points().all(|x| h.contains(x)), "case {case}");
    }
}

#[test]
fn simultaneous_calls_are_serialized_and_repeatable() {
    let mut threads = Vec::new();
    for _ in 0..8 {
        threads.push(std::thread::spawn(|| {
            let h = HRep::new(2, vec![q(&[0, 1, 0]), q(&[0, 0, 1]), q(&[1, -1, -1])], []).unwrap();
            let expected = Cdd.h_to_v(&h).unwrap();
            for _ in 0..12 {
                assert!(Lrs.h_to_v(&h).unwrap().equivalent(&expected));
            }
        }));
    }
    for thread in threads {
        thread.join().unwrap();
    }
}

#[test]
fn wide_arithmetic() {
    // entries beyond 62 bits: straight to GMP
    let big = Rational::new(
        "123456789012345678901234567890"
            .parse::<num_bigint::BigInt>()
            .unwrap(),
        7,
    );
    let h = HRep::new(
        2,
        vec![
            vec![big.clone(), Rational::from(-1), Rational::zero()],
            vec![Rational::zero(), Rational::one(), Rational::zero()],
            vec![big.clone(), Rational::zero(), Rational::from(-1)],
            vec![Rational::zero(), Rational::zero(), Rational::one()],
        ],
        [],
    )
    .unwrap();
    let (l, a) = Lrs.h_to_v_arith(&h).unwrap();
    assert_eq!(a, LrsArithmetic::Gmp);
    assert!(l.equivalent(&Cdd.h_to_v(&h).unwrap()));

    // entries that fit in 62 bits but whose products overflow 64-bit arithmetic: lrslib
    // restarts in a wider arithmetic and the result is still exact
    let x: i64 = 3_000_000_019;
    let y: i64 = 2_999_999_929;
    let h = HRep::new(
        2,
        vec![
            q(&[x, -y, 0]),
            q(&[0, 1, 0]),
            q(&[y, 0, -x]),
            q(&[0, 0, 1]),
            q(&[x * 2, -y, -x]),
        ],
        [],
    )
    .unwrap();
    let (l, a) = Lrs.h_to_v_arith(&h).unwrap();
    assert!(a > LrsArithmetic::Long64, "expected a restart, got {a:?}");
    assert!(l.equivalent(&Cdd.h_to_v(&h).unwrap()));
}
