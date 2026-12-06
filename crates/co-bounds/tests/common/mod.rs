//! Comparison of a co-bounds solve with causaloptim 1.1.0 reference data (`expected.json`, the
//! corpus format of `corpus/README.md`). Shared by the corpus harness (`tests/corpus.rs`) and the
//! differential-run comparer (`examples/diff_compare.rs`, card E6).
//!
//! * [`compare`]: term sets modulo the observable identities, exact values and active terms at
//!   the sample and extra points, observable constraints (card E5).
//! * [`model_check`]: the response types, `P` and α against the 1.x `q` variables, `R` and `c0`
//!   (locates a difference in the model, the query or the solver).
//! * [`lp_bounds`], [`lp_bounds_1x`]: the exact primal LP optimum of each side's linear program at
//!   a point (tightness check independent of the vertex enumeration).

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

use co_bounds::num::{self, Q};
use co_bounds::observable::{
    canonical_facet, modulo, observable_constraints_from_dual, standard_identities,
};
use co_bounds::{Bound, CddBackend, Domain, Solved};
use co_poly::{solve_lp, HRep, Lp, LpStatus, Rational, Sense};
use serde_json::Value;

pub fn q(v: &Value) -> Q {
    num::parse_canonical(v.as_str().expect("rational string")).expect("canonical rational")
}

/// The 1.x parameter symbols, in `parameters` order (the order of a point's `p`).
pub fn params(exp: &Value) -> Vec<String> {
    exp["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["symbol"].as_str().unwrap().to_string())
        .collect()
}

/// A stored point as a map symbol → value.
pub fn point_map(exp: &Value, pt: &Value) -> BTreeMap<String, Q> {
    params(exp)
        .into_iter()
        .zip(pt["p"].as_array().unwrap().iter().map(q))
        .collect()
}

/// Exact agreement of one side of our bound with 1.x data at its sample points:
/// (points equal, points).
pub fn side_points(s: &Solved, exp: &Value, side: &str) -> (usize, usize) {
    let b = if side == "lower" {
        &s.result.lower
    } else {
        &s.result.upper
    };
    let pts = exp["sample_points"].as_array().unwrap();
    let ok = pts
        .iter()
        .filter(|pt| {
            let p = point_map(exp, pt);
            b.eval(&|s: &str| p.get(s).cloned())
                .is_ok_and(|v| v.value == q(&pt[side]))
        })
        .count();
    (ok, pts.len())
}

/// Canonical dense terms of 1.x bound terms (`{constant, coefficients}`), sorted.
pub fn expected_terms(domain: &Domain, terms: &Value) -> Result<Vec<Vec<Q>>, String> {
    let mut out = Vec::new();
    for t in terms.as_array().unwrap() {
        let mut v = vec![num::zero(); domain.symbols().len() + 1];
        v[0] = q(&t["constant"]);
        for (s, c) in t["coefficients"].as_object().unwrap() {
            let i = domain.index_of(s).ok_or_else(|| {
                format!("1.x term uses {s}, which is not an observable of the 2.0 model")
            })?;
            v[i + 1] = &v[i + 1] + q(c);
        }
        domain.reduce(&mut v);
        out.push(v);
    }
    Ok(out)
}

pub fn ours(domain: &Domain, b: &Bound) -> Vec<Vec<Q>> {
    co_bounds::solve::dense_terms(domain, b).unwrap()
}

pub fn as_set(v: &[Vec<Q>]) -> BTreeSet<Vec<Q>> {
    v.iter().cloned().collect()
}

#[derive(Default)]
pub struct Outcome {
    /// Problems found (empty = parity).
    pub problems: Vec<String>,
    /// Short per-column notes for the report.
    pub terms: String,
    pub points: String,
    pub constraints: String,
    /// Whether the term sets are equal.
    pub terms_equal: bool,
    /// Points (sample + extra) where both bounds equal 1.x exactly, and the number of points.
    pub points_equal: usize,
    pub n_points: usize,
    /// Points where the lower / upper bound equals 1.x.
    pub lower_equal: usize,
    pub upper_equal: usize,
    /// Whether the observable constraints agree.
    pub constraints_equal: bool,
    /// Number of facets 2.0 lists that 1.x hides (D-OC1).
    pub constraints_d_oc1: usize,
    /// Number of standard probability constraints 1.x lists in another representative (D-OC2).
    pub constraints_d_oc2: usize,
}

/// Compare a solve with 1.x reference data `exp` (an ok case).
pub fn compare(s: &Solved, exp: &Value, out: &mut Outcome) {
    let d = &s.domain;
    let r = &s.result;
    // ---- term sets ----
    let mut term_ok = true;
    let mut exp_terms: BTreeMap<&str, Vec<Vec<Q>>> = BTreeMap::new();
    for (side, b) in [("lower", &r.lower), ("upper", &r.upper)] {
        match expected_terms(d, &exp["bounds"][side]["terms"]) {
            Err(e) => {
                out.problems.push(format!("{side}: {e}"));
                term_ok = false;
            }
            Ok(e) => {
                let mine = ours(d, b);
                if as_set(&mine) != as_set(&e) {
                    term_ok = false;
                    out.problems.push(format!(
                        "{side} term sets differ: {} ours vs {} 1.x ({} only ours, {} only 1.x)",
                        mine.len(),
                        e.len(),
                        as_set(&mine).difference(&as_set(&e)).count(),
                        as_set(&e).difference(&as_set(&mine)).count()
                    ));
                }
                if mine.len() != as_set(&mine).len() {
                    term_ok = false;
                    out.problems
                        .push(format!("{side}: duplicate terms in our bound"));
                }
                exp_terms.insert(side, e);
            }
        }
    }
    out.terms_equal = term_ok;
    out.terms = format!(
        "{} / {} {}",
        r.lower.terms.len(),
        r.upper.terms.len(),
        if term_ok { "equal" } else { "**DIFFER**" }
    );

    // ---- sample points and extra points ----
    let mut n_pts = 0;
    let mut n_ok = 0;
    let mut n_active = 0;
    let points = exp["sample_points"].as_array().unwrap().iter().chain(
        exp["extra_points"]
            .as_array()
            .map_or(&[][..], |v| v.as_slice())
            .iter(),
    );
    for (k, pt) in points.enumerate() {
        n_pts += 1;
        let p = point_map(exp, pt);
        let get = |s: &str| p.get(s).cloned();
        let (lo, up) = match (r.lower.eval(&get), r.upper.eval(&get)) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(e), _) | (_, Err(e)) => {
                out.problems.push(format!("point {k}: {e}"));
                continue;
            }
        };
        let lo_ok = lo.value == q(&pt["lower"]);
        let up_ok = up.value == q(&pt["upper"]);
        out.lower_equal += lo_ok as usize;
        out.upper_equal += up_ok as usize;
        if lo_ok && up_ok {
            n_ok += 1;
        } else {
            out.problems.push(format!(
                "point {k}: ours [{}, {}] vs 1.x [{}, {}]",
                num::to_string(&lo.value),
                num::to_string(&up.value),
                pt["lower"],
                pt["upper"]
            ));
        }
        // active terms, compared as canonical terms
        let mut active_ok = true;
        for (side, val) in [("lower", &lo), ("upper", &up)] {
            let Some(e) = exp_terms.get(side) else {
                continue;
            };
            let mine_terms = ours(d, if side == "lower" { &r.lower } else { &r.upper });
            let mine: BTreeSet<Vec<Q>> =
                val.active.iter().map(|&i| mine_terms[i].clone()).collect();
            let theirs: BTreeSet<Vec<Q>> = pt[format!("{side}_active_terms")]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| e[i.as_u64().unwrap() as usize].clone())
                .collect();
            if mine != theirs {
                active_ok = false;
                out.problems
                    .push(format!("point {k}: {side} active terms differ"));
            }
        }
        if active_ok {
            n_active += 1;
        }
        // observable constraints verdict
        if let Some(sat) = pt["satisfies_observable_constraints"].as_bool() {
            let ok = r
                .observable_constraints
                .iter()
                .all(|c| c.holds(&get).unwrap())
                && p.values().all(|x| !num_traits::Signed::is_negative(x));
            if ok != sat {
                out.problems.push(format!(
                    "point {k}: observable constraints say {ok}, 1.x says {sat}"
                ));
            }
        }
    }
    out.points_equal = n_ok;
    out.n_points = n_pts;
    out.points = format!("{n_ok}/{n_pts} exact, {n_active}/{n_pts} active");

    // ---- observable constraints ----
    let Some(oc) = &s.observable else {
        out.problems
            .push("observable constraints not computed".into());
        return;
    };
    let m = d.symbols().len();
    let row_of = |r: &Value| -> Result<(String, Vec<Q>), String> {
        // 1.x: sum a p (le|eq) b  ->  [b, -a] (le: b - a.p >= 0) / [-b, a] (eq)
        let rel = r["relation"].as_str().unwrap().to_string();
        let b = q(&r["bound"]);
        let mut v = vec![num::zero(); m + 1];
        let sign = if rel == "le" {
            -Q::from_integer(1.into())
        } else {
            Q::from_integer(1.into())
        };
        v[0] = -&sign * &b;
        for (sym, c) in r["coefficients"].as_object().unwrap() {
            let i = d
                .index_of(sym)
                .ok_or_else(|| format!("1.x observable constraint uses unknown {sym}"))?;
            v[i + 1] = &sign * q(c);
        }
        Ok((rel, v))
    };
    let mut facets_1x = BTreeSet::new();
    let mut listed_1x = BTreeSet::new();
    let mut dropped_by_1x_rule = BTreeSet::new();
    let mut eq_1x = Vec::new();
    let mut eq_listed_1x = Vec::new();
    let mut oc_ok = true;
    for row in exp["observable_constraints"]["rows"].as_array().unwrap() {
        match row_of(row) {
            Err(e) => {
                out.problems.push(e);
                oc_ok = false;
            }
            Ok((rel, v)) if rel == "le" => {
                let f = canonical_facet(d, &v);
                if f.iter().all(num_traits::Zero::is_zero) {
                    continue;
                }
                if row["listed_1x"].as_bool().unwrap() {
                    listed_1x.insert(f.clone());
                } else {
                    // 1.x drops a row as "non-negativity" when it has exactly one -1 coefficient
                    // and bound 0, without checking that the other coefficients are zero
                    // (create_causalmodel, causal-model.R:240). Record such genuine
                    // inequalities: 2.0 lists them (deviation D-OC1).
                    let coeffs = row["coefficients"].as_object().unwrap();
                    let n_minus = coeffs.values().filter(|c| c.as_str() == Some("-1")).count();
                    if n_minus == 1 && row["bound"].as_str() == Some("0") && coeffs.len() > 1 {
                        dropped_by_1x_rule.insert(f.clone());
                    }
                }
                facets_1x.insert(f);
            }
            Ok((_, v)) => {
                if !d.is_identity(&v) {
                    oc_ok = false;
                    out.problems
                        .push("a 1.x equation is not an identity of our domain".into());
                }
                if row["listed_1x"].as_bool().unwrap() {
                    eq_listed_1x.push(v.clone());
                }
                eq_1x.push(v);
            }
        }
    }
    let facets: BTreeSet<Vec<Q>> = oc.facets.iter().map(|f| f.row.clone()).collect();
    if facets != facets_1x {
        oc_ok = false;
        out.problems.push(format!(
            "facets differ: {} ours vs {} 1.x",
            facets.len(),
            facets_1x.len()
        ));
    }
    if num::rref_last(eq_1x).len() != d.identities().len() {
        oc_ok = false;
        out.problems.push("affine hulls differ".into());
    }
    let listed: BTreeSet<Vec<Q>> = oc
        .facets
        .iter()
        .filter(|f| !f.standard)
        .map(|f| f.row.clone())
        .collect();
    let extra: BTreeSet<Vec<Q>> = listed.difference(&listed_1x).cloned().collect();
    // 1.x tests its non-negativity rule on the raw row, not modulo the identities of the
    // domain, so it also lists standard probability constraints written with another
    // representative (e.g. `p[a|z0] - p[a|z1] + p[b|z0] - ... ≥ 0`, which is `p[c|z1] ≥ 0` on
    // the domain). co-bounds recognizes and omits them (deviation D-OC2).
    let standard: BTreeSet<Vec<Q>> = oc
        .facets
        .iter()
        .filter(|f| f.standard)
        .map(|f| f.row.clone())
        .collect();
    let listed_standard_1x: BTreeSet<Vec<Q>> = listed_1x.intersection(&standard).cloned().collect();
    let listed_1x: BTreeSet<Vec<Q>> = listed_1x.difference(&standard).cloned().collect();
    let listed_ok = listed_1x.is_subset(&listed) && extra.is_subset(&dropped_by_1x_rule);
    if !listed_ok {
        oc_ok = false;
        if std::env::var("CO_BOUNDS_DEBUG").is_ok() {
            let show = |v: &Vec<Q>| {
                let (c, k) = d.sparse(v);
                format!(
                    "{} + {:?} >= 0",
                    num::to_string(&c),
                    k.iter()
                        .map(|(s, x)| format!("{x}*{s}"))
                        .collect::<Vec<_>>()
                )
            };
            for f in &listed {
                eprintln!(
                    "ours: {}{}",
                    show(f),
                    if listed_1x.contains(f) {
                        ""
                    } else {
                        "  [only ours]"
                    }
                );
            }
            for f in &listed_1x {
                eprintln!(
                    "1.x:  {}{}",
                    show(f),
                    if listed.contains(f) {
                        ""
                    } else {
                        "  [only 1.x]"
                    }
                );
            }
        }
        out.problems.push(format!(
            "listed inequalities differ: {} ours vs {} 1.x",
            listed.len(),
            listed_1x.len()
        ));
    }
    let givens: Vec<_> = s
        .compiled
        .problem()
        .p
        .rows
        .iter()
        .map(|o| o.given.clone())
        .collect();
    let std = standard_identities(d, &givens);
    let eq_ours: Vec<Vec<Q>> = oc.equations.iter().map(|e| e.row.clone()).collect();
    if modulo(&std, &eq_listed_1x) != eq_ours {
        oc_ok = false;
        out.problems.push("listed equations differ".into());
    }
    // Cross-check of the constraint-row path (Farkas: images of the dual's extreme rays and
    // lines, redundancy removed) against V→H of the columns of P. Only meaningful when the
    // solve used that path (constraint rows present); without rows the observable constraints
    // are already the direct V→H result compared above, and re-canonicalising the dual's
    // generators (hundreds of rays in tens of dimensions) dominates the comparison time.
    if !s.compiled.problem().constraint_rows.is_empty() {
        let (farkas, fd) = observable_constraints_from_dual(
            d,
            &givens,
            &s.lower.problem,
            &s.lower.generators,
            &CddBackend,
        )
        .expect("observable constraints from the dual rays");
        if farkas.facets != oc.facets
            || farkas.equations != oc.equations
            || fd.identities() != d.identities()
        {
            oc_ok = false;
            out.problems
                .push("observable constraints from the dual rays differ from V→H".into());
        }
    }
    out.constraints_equal = oc_ok;
    out.constraints_d_oc1 = extra.len();
    out.constraints_d_oc2 = listed_standard_1x.len();
    out.constraints = format!(
        "{} facets, {} listed + {} eq {}{}{}",
        facets.len(),
        listed.len(),
        eq_ours.len(),
        if oc_ok { "equal" } else { "**DIFFER**" },
        if extra.is_empty() {
            String::new()
        } else {
            format!(" (+{} that 1.x hides, D-OC1)", extra.len())
        },
        if listed_standard_1x.is_empty() {
            String::new()
        } else {
            format!(
                " (−{} standard that 1.x lists, D-OC2)",
                listed_standard_1x.len()
            )
        }
    );
}

// ------------------------------------------------------------------------- model check

/// The model of a solve against the 1.x linear problem.
#[derive(Clone, Debug, Default)]
pub struct ModelCheck {
    /// Number of response types (unmerged) of 2.0 and of 1.x (`q` variables).
    pub types_2x: usize,
    pub types_1x: usize,
    /// The response types are the same (by 1.x `q` names).
    pub types_equal: bool,
    /// `P` equals the 1.x `R` (rows matched by observable symbol, columns by `q` name).
    pub p_equal: bool,
    /// α equals the 1.x `c0`, and the number of response types where they differ.
    pub alpha_equal: bool,
    pub alpha_diff: usize,
}

/// Compare the unmerged 2.0 linear problem with the 1.x `R`/`c0` of an ok case.
pub fn model_check(s: &Solved, exp: &Value) -> ModelCheck {
    let c = &s.compiled;
    let full = &c.full;
    let names_2x: BTreeMap<String, usize> =
        (0..c.types.n_types).map(|t| (c.name_1x(t), t)).collect();
    let qv: Vec<String> = exp["q_variables"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|v| v["name"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default();
    let mut mc = ModelCheck {
        types_2x: c.types.n_types,
        types_1x: qv.len(),
        ..ModelCheck::default()
    };
    let set_1x: BTreeSet<&String> = qv.iter().collect();
    let set_2x: BTreeSet<&String> = names_2x.keys().collect();
    mc.types_equal = !qv.is_empty() && set_1x == set_2x;
    if !mc.types_equal {
        return mc;
    }
    // P vs R (row 0 of R is the normalisation row)
    let r_rows = exp["R"].as_array().unwrap();
    let syms = params(exp);
    let row_2x: BTreeMap<&str, usize> = full
        .p
        .rows
        .iter()
        .enumerate()
        .map(|(i, o)| (o.symbol.as_str(), i))
        .collect();
    mc.p_equal = full.p.rows.iter().all(|o| syms.contains(&o.symbol));
    for (j, name) in qv.iter().enumerate() {
        let t = names_2x[name];
        for (i, sym) in syms.iter().enumerate() {
            let r = q(&r_rows[i + 1][j]);
            let ours = match row_2x.get(sym.as_str()) {
                Some(&k) => full.p.columns[t].contains(&(k as u32)),
                None => false,
            };
            if (r == num::one()) != ours || !(r == num::one() || r == num::zero()) {
                mc.p_equal = false;
            }
        }
    }
    // alpha vs c0
    let c0 = exp["c0"].as_array().unwrap();
    let alpha = &full.objective.as_ref().unwrap().alpha;
    for (j, name) in qv.iter().enumerate() {
        if alpha[names_2x[name]].0 != q(&c0[j]) {
            mc.alpha_diff += 1;
        }
    }
    mc.alpha_equal = mc.alpha_diff == 0;
    mc
}

// ----------------------------------------------------------------------------------- LPs

fn pr(q: &Q) -> Rational {
    Rational::from(q.clone())
}

fn lp_min_max(region: HRep, c: Vec<Rational>) -> Option<(Q, Q)> {
    let lo = solve_lp(&Lp::new(region.clone(), c.clone(), Sense::Minimize).ok()?).ok()?;
    let up = solve_lp(&Lp::new(region, c, Sense::Maximize).ok()?).ok()?;
    if lo.status != LpStatus::Optimal || up.status != LpStatus::Optimal {
        return None;
    }
    Some((
        lo.optimum?.as_big_rational().clone(),
        up.optimum?.as_big_rational().clone(),
    ))
}

/// The region `{q ≥ 0, 1ᵀq = 1, B q (≤|=) d}` of a solve's (merged) problem, plus `P q = p`
/// when `p` is given (in row order of the problem's `P`).
pub fn primal_region(s: &Solved, p: Option<&[Q]>) -> HRep {
    let lp = s.compiled.problem();
    let n = lp.n_cols();
    let mut rows: Vec<Vec<Rational>> = Vec::new();
    let mut lin = Vec::new();
    for j in 0..n {
        let mut r = vec![Rational::zero(); n + 1];
        r[j + 1] = Rational::one();
        rows.push(r);
    }
    let mut r = vec![Rational::one(); n + 1];
    r[0] = Rational::from(-1i64);
    lin.push(rows.len());
    rows.push(r);
    if let Some(p) = p {
        for (i, pi) in p.iter().enumerate() {
            let mut r = vec![Rational::zero(); n + 1];
            r[0] = -pr(pi);
            for (j, col) in lp.p.columns.iter().enumerate() {
                if col.contains(&(i as u32)) {
                    r[j + 1] = Rational::one();
                }
            }
            lin.push(rows.len());
            rows.push(r);
        }
    }
    for c in &lp.constraint_rows {
        let d = pr(&c.d.constant.0);
        let mut r = vec![Rational::zero(); n + 1];
        match c.rel {
            co_lp::RowRel::Le => {
                r[0] = d;
                for j in 0..n {
                    r[j + 1] = -pr(&c.b[j].0);
                }
            }
            co_lp::RowRel::Eq => {
                r[0] = -d;
                for j in 0..n {
                    r[j + 1] = pr(&c.b[j].0);
                }
                lin.push(rows.len());
            }
        }
        rows.push(r);
    }
    HRep::new(n, rows, lin).unwrap()
}

/// The objective `(0, α)` of a solve's (merged) problem.
pub fn objective(s: &Solved) -> Vec<Rational> {
    let lp = s.compiled.problem();
    std::iter::once(Rational::zero())
        .chain(
            lp.objective
                .as_ref()
                .unwrap()
                .alpha
                .iter()
                .map(|a| pr(&a.0)),
        )
        .collect()
}

/// The exact LP bounds `(min, max)` of α·q over the solve's region with `P q = p` (`p` in row
/// order of the problem's `P`); `None` if `p` is infeasible.
pub fn lp_bounds(s: &Solved, p: &[Q]) -> Option<(Q, Q)> {
    lp_min_max(primal_region(s, Some(p)), objective(s))
}

/// The point `p` of a symbol map in row order of the solve's `P` (missing symbols, e.g.
/// structural zeros, read as 0 and are not part of `P`).
pub fn p_in_row_order(s: &Solved, m: &BTreeMap<String, Q>) -> Vec<Q> {
    s.compiled
        .problem()
        .p
        .rows
        .iter()
        .map(|o| m.get(&o.symbol).cloned().unwrap_or_else(num::zero))
        .collect()
}

/// The exact LP bounds of the 1.x linear problem (`R q = (1, p)`, `q ≥ 0`, objective `c0`) at a
/// point given in 1.x `parameters` order.
pub fn lp_bounds_1x(exp: &Value, p: &[Q]) -> Option<(Q, Q)> {
    let r_rows = exp["R"].as_array()?;
    let c0: Vec<Q> = exp["c0"].as_array()?.iter().map(q).collect();
    let n = c0.len();
    let mut rows: Vec<Vec<Rational>> = Vec::new();
    let mut lin = Vec::new();
    for j in 0..n {
        let mut r = vec![Rational::zero(); n + 1];
        r[j + 1] = Rational::one();
        rows.push(r);
    }
    for (i, rr) in r_rows.iter().enumerate() {
        let rhs = if i == 0 { num::one() } else { p[i - 1].clone() };
        let mut r = vec![Rational::zero(); n + 1];
        r[0] = -pr(&rhs);
        for (j, x) in rr.as_array().unwrap().iter().enumerate() {
            r[j + 1] = pr(&q(x));
        }
        lin.push(rows.len());
        rows.push(r);
    }
    let region = HRep::new(n, rows, lin).ok()?;
    let c: Vec<Rational> = std::iter::once(Rational::zero())
        .chain(c0.iter().map(pr))
        .collect();
    lp_min_max(region, c)
}
