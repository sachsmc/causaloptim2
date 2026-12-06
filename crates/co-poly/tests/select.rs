//! Card P2: backend selection features, duplicate-row removal and the production H→V path
//! `h_to_v_with` (with and without the `lrs` feature).

mod common;

use co_poly::{
    choose, h_to_v_with, BackendChoice, BackendKind, Cdd, HFeatures, HRep, PolyBackend, Rational,
    Redundancy,
};
use common::*;

fn q(v: &[i64]) -> Vec<Rational> {
    v.iter().map(|&x| Rational::from(x)).collect()
}

fn cube(d: usize) -> HRep {
    let mut rows = Vec::new();
    for j in 1..=d {
        let mut lo = vec![Rational::zero(); d + 1];
        lo[j] = Rational::one();
        rows.push(lo);
        let mut hi = vec![Rational::zero(); d + 1];
        hi[0] = Rational::one();
        hi[j] = Rational::from(-1);
        rows.push(hi);
    }
    HRep::new(d, rows, []).unwrap()
}

#[test]
fn features_sizes_ranks_and_coefficients() {
    let f = HFeatures::of(&cube(3));
    assert_eq!(
        (
            f.dim,
            f.inequalities,
            f.equations,
            f.lineality,
            f.effective_dim
        ),
        (3, 6, 0, 0, 3)
    );
    assert!(f.unit_coefficients);

    // {y >= 0, x + y >= 1} in R^3: z is a line
    let h = HRep::new(3, vec![q(&[0, 0, 1, 0]), q(&[-1, 1, 1, 0])], []).unwrap();
    let f = HFeatures::of(&h);
    assert_eq!((f.lineality, f.effective_dim), (1, 2));

    // the segment x + y = 1, x, y >= 0: one equation
    let h = HRep::new(2, vec![q(&[-1, 1, 1]), q(&[0, 1, 0]), q(&[0, 0, 1])], [0]).unwrap();
    let f = HFeatures::of(&h);
    assert_eq!((f.equations, f.lineality, f.effective_dim), (1, 0, 1));

    // rational, dependent rows: (1/2, 1/3) = (3, 2) / 6; not unit
    let h = HRep::new(
        2,
        vec![
            vec![Rational::zero(), Rational::new(1, 2), Rational::new(1, 3)],
            q(&[0, 3, 2]),
        ],
        [],
    )
    .unwrap();
    let f = HFeatures::of(&h);
    assert_eq!((f.lineality, f.effective_dim), (1, 1));
    assert!(!f.unit_coefficients);

    // no rows, and R^0
    let f = HFeatures::of(&HRep::new(4, vec![], []).unwrap());
    assert_eq!((f.lineality, f.effective_dim), (4, 0));
    let f = HFeatures::of(&HRep::new(0, vec![q(&[1])], []).unwrap());
    assert_eq!((f.dim, f.effective_dim), (0, 0));
}

#[test]
fn features_rank_is_exact_on_vandermonde_rows() {
    // the polar of the cyclic polytope C(20, 16): rows (1, -t, -t^2, ..., -t^16), t = 1..20.
    // Full rank 16, which a floating-point rank (entries up to 20^16 ~ 6.6e20) misses.
    let d = 16u32;
    let rows: Vec<Vec<Rational>> = (1..=20i64)
        .map(|t| {
            std::iter::once(Rational::one())
                .chain((1..=d).map(|k| Rational::from(-num_bigint::BigInt::from(t).pow(k))))
                .collect()
        })
        .collect();
    let f = HFeatures::of(&HRep::new(d as usize, rows, []).unwrap());
    assert_eq!((f.lineality, f.effective_dim), (0, 16));
    assert!(!f.unit_coefficients);
}

#[test]
fn features_of_the_corpus_duals() {
    // every corpus dual is a 0/1 system; its lineality is the number of lines cddlib reports
    for (cid, d) in ok_cases() {
        for side in ["min", "max"] {
            let h = HRep::from_rcdd_rows(&str_rows(&d["dual"][side]["hrep"]["rows"])).unwrap();
            let f = HFeatures::of(&h);
            assert!(f.unit_coefficients, "{cid}/{side}");
            let v = Cdd.h_to_v(&h).unwrap();
            assert_eq!(f.lineality, v.lines().count(), "{cid}/{side}: lineality");
            assert_eq!(f.effective_dim + f.lineality, f.dim, "{cid}/{side}");
        }
    }
}

#[test]
fn duplicate_rows_are_dropped_and_the_polyhedron_kept() {
    let h = HRep::new(
        2,
        vec![
            q(&[0, 1, 0]),   // x >= 0
            q(&[0, 2, 0]),   // 2x >= 0: duplicate
            q(&[-1, 1, 1]),  // x + y = 1
            q(&[1, -1, -1]), // x + y <= 1: implied by the equation
            q(&[2, -2, -2]), // the equation again, scaled by -2
            q(&[0, -1, 0]),  // x <= 0: opposite direction, kept
            q(&[1, 0, 0]),   // 1 >= 0: zero coefficients, kept
        ],
        [2, 4],
    )
    .unwrap();
    let d = h.without_duplicate_rows();
    assert_eq!(
        d.rows(),
        &[q(&[0, 1, 0]), q(&[-1, 1, 1]), q(&[0, -1, 0]), q(&[1, 0, 0])]
    );
    assert_eq!(d.linearity().iter().copied().collect::<Vec<_>>(), vec![1]);
    assert!(Cdd.h_to_v(&d).unwrap().equivalent(&Cdd.h_to_v(&h).unwrap()));
    // no duplicates: unchanged
    assert_eq!(cube(3).without_duplicate_rows(), cube(3));
}

#[test]
fn h_to_v_with_every_choice_and_redundancy_option() {
    // the cube [0,1]^4 with every row twice and a redundant row x1 + x2 <= 3
    let c = cube(4);
    let mut rows: Vec<Vec<Rational>> = c
        .rows()
        .iter()
        .flat_map(|r| [r.clone(), r.clone()])
        .collect();
    rows.push(q(&[3, -1, -1, 0, 0]));
    let h = HRep::new(4, rows, []).unwrap();
    let reference = Cdd.h_to_v(&h).unwrap();
    assert_eq!(reference.points().count(), 16);

    let mut choices = vec![BackendChoice::Auto, BackendChoice::Cdd];
    if BackendKind::Lrs.available() {
        choices.push(BackendChoice::Lrs);
    }
    for choice in choices {
        for (red, rows_enumerated) in [
            (Redundancy::None, 17),
            (Redundancy::Duplicates, 9),
            (Redundancy::Full, 8),
        ] {
            let (v, e) = h_to_v_with(&h, choice, red).unwrap();
            assert!(v.equivalent(&reference), "{choice} {red}");
            assert_eq!(e.rows, 17);
            assert_eq!(e.rows_enumerated, rows_enumerated, "{choice} {red}");
            match choice {
                BackendChoice::Cdd => assert_eq!(e.backend, BackendKind::Cdd),
                BackendChoice::Lrs => assert_eq!(e.backend, BackendKind::Lrs),
                BackendChoice::Auto => assert_eq!(
                    e.backend,
                    choose(&HFeatures::of(&match red {
                        Redundancy::None => h.clone(),
                        Redundancy::Duplicates => h.without_duplicate_rows(),
                        Redundancy::Full => Cdd.canonicalize_h(&h).unwrap().rep,
                    }))
                ),
            }
        }
    }
}

#[test]
#[cfg(feature = "lrs")]
fn the_heuristic_on_the_corpus_and_on_synthetic_features() {
    // cddlib for the three larger degenerate systems (dimension 13 or 15 and lineality),
    // lrslib elsewhere on the stored corpus duals.
    let mut cdd = std::collections::BTreeSet::new();
    for (cid, d) in ok_cases() {
        for side in ["min", "max"] {
            let h = HRep::from_rcdd_rows(&str_rows(&d["dual"][side]["hrep"]["rows"])).unwrap();
            let (_, e) = h_to_v_with(&h, BackendChoice::Auto, Redundancy::Duplicates).unwrap();
            if e.backend == BackendKind::Cdd {
                cdd.insert(cid.clone());
            }
        }
    }
    assert_eq!(
        cdd.into_iter().collect::<Vec<_>>(),
        vec![
            "iv_med_explicit".to_string(),
            "iv_z4".to_string(),
            "two_ivs".to_string()
        ]
    );
    let f = |eff: usize, rows: usize, unit: bool| HFeatures {
        dim: eff,
        inequalities: rows,
        equations: 0,
        lineality: 0,
        effective_dim: eff,
        unit_coefficients: unit,
    };
    use co_poly::{CDD_MIN_ROWS_PER_DIM as R, LRS_MAX_EFFECTIVE_DIM as T};
    // low dimension: always lrslib, however degenerate
    assert_eq!(choose(&f(T, 100 * T, true)), BackendKind::Lrs);
    // higher dimension: cddlib only for 0/1 systems with more than R rows per dimension
    assert_eq!(choose(&f(T + 1, R * (T + 1), true)), BackendKind::Lrs);
    assert_eq!(choose(&f(T + 1, R * (T + 1) + 1, true)), BackendKind::Cdd);
    assert_eq!(choose(&f(T + 1, 100 * (T + 1), false)), BackendKind::Lrs);
    let mut with_lines = f(T + 1, 1, true);
    with_lines.lineality = 1;
    assert_eq!(choose(&with_lines), BackendKind::Cdd);
    // the user override always wins
    let h = cube(3);
    assert_eq!(
        h_to_v_with(&h, BackendChoice::Cdd, Redundancy::None)
            .unwrap()
            .1
            .backend,
        BackendKind::Cdd
    );
    assert_eq!(BackendChoice::Lrs.resolve(&h), BackendKind::Lrs);
}

#[test]
#[cfg(not(feature = "lrs"))]
fn without_the_lrs_feature_auto_is_cddlib_and_lrs_an_error() {
    assert!(!BackendKind::Lrs.available());
    assert_eq!(choose(&HFeatures::of(&cube(3))), BackendKind::Cdd);
    assert!(h_to_v_with(&cube(3), BackendChoice::Lrs, Redundancy::None).is_err());
}

#[test]
fn choice_and_redundancy_parse_and_print() {
    for (s, c) in [
        ("auto", BackendChoice::Auto),
        ("cdd", BackendChoice::Cdd),
        ("lrs", BackendChoice::Lrs),
    ] {
        assert_eq!(s.parse::<BackendChoice>().unwrap(), c);
        assert_eq!(c.to_string(), s);
    }
    assert_eq!(
        "cddlib".parse::<BackendChoice>().unwrap(),
        BackendChoice::Cdd
    );
    assert_eq!(
        "LRSLIB".parse::<BackendChoice>().unwrap(),
        BackendChoice::Lrs
    );
    assert!("native".parse::<BackendChoice>().is_err());
    assert_eq!(BackendChoice::default(), BackendChoice::Auto);
    for (s, r) in [
        ("none", Redundancy::None),
        ("duplicates", Redundancy::Duplicates),
        ("full", Redundancy::Full),
    ] {
        assert_eq!(s.parse::<Redundancy>().unwrap(), r);
        assert_eq!(r.to_string(), s);
    }
    assert_eq!(Redundancy::default(), Redundancy::Duplicates);
}
