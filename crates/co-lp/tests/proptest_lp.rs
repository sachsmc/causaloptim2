//! Property tests of the construction stage on random DAGs:
//!
//! * Rule P: the compiled program of a random (nested) term equals Lean `hEval` with the
//!   interventional matrix of §5.2, and equals the program of its parent-normal form;
//! * `OnlyR`: the decision (which enumerates only the consulted left-side variables) equals the
//!   definition checked over every left-side assignment;
//! * `P`: every full response-function assignment's factual values hit a 1 of `P` in the
//!   column of its right-side type (Proposition 2), and each column has one 1 per left block.

use std::collections::BTreeMap;

use co_lp::eval::{compile_factual, compile_term, ProbProgram};
use co_lp::matrices::build_p;
use co_lp::onlyr::check_only_r;
use co_lp::pnf::{interventional_matrix, pnf_term};
use co_lp::{Dag, RightTypes, VarFunctions};
use co_model::Observation;
use co_query::{RArg, REvent, RProb, RTerm, Span, VarId};
use proptest::prelude::*;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, num: u64, den: u64) -> bool {
        self.below(den) < num
    }
}

fn random_dag(rng: &mut Rng, max_n: u64, max_parents: usize, allow_ternary: bool) -> Dag {
    let n = 2 + rng.below(max_n - 1) as usize;
    let names: Vec<String> = (0..n).map(|i| format!("V{i}")).collect();
    let levels: Vec<u32> = (0..n)
        .map(|_| {
            if allow_ternary && rng.chance(1, 6) {
                3
            } else {
                2
            }
        })
        .collect();
    let mut parents = vec![Vec::new(); n];
    for (v, ps) in parents.iter_mut().enumerate().skip(1) {
        for p in 0..v {
            if ps.len() < max_parents && rng.chance(1, 2) {
                ps.push(p);
            }
        }
    }
    // keep the number of response functions small
    let dag = Dag::from_parents(names.clone(), levels.clone(), parents.clone());
    for (v, ps) in parents.iter_mut().enumerate() {
        let k: u32 = dag.parents[v].iter().map(|&p| dag.levels[p]).product();
        if (dag.levels[v] as f64).powi(k as i32) > 5000.0 {
            ps.truncate(1);
        }
    }
    Dag::from_parents(names, levels, parents)
}

fn random_term(rng: &mut Rng, dag: &Dag, outcome: usize, depth: u32) -> RTerm {
    let mut args: Vec<RArg> = Vec::new();
    let n_args = rng.below(4);
    for _ in 0..n_args {
        let v = rng.below(dag.n() as u64) as usize;
        if v == outcome || args.iter().any(|a| a.var().0 == v) {
            continue;
        }
        if depth > 0 && rng.chance(1, 3) {
            args.push(RArg::Nested(random_term(rng, dag, v, depth - 1)));
        } else {
            args.push(RArg::Set {
                var: VarId(v),
                level: rng.below(dag.levels[v] as u64) as u32,
                span: Span::DUMMY,
            });
        }
    }
    args.sort_by(|a, b| dag.names[a.var().0].cmp(&dag.names[b.var().0]));
    RTerm {
        var: VarId(outcome),
        args,
        span: Span::DUMMY,
    }
}

fn heval(
    a: &BTreeMap<(usize, Vec<usize>), u32>,
    d: &Dag,
    funcs: &[VarFunctions],
    assign: &[u32],
    node: usize,
    path: &[usize],
) -> u32 {
    if let Some(&v) = a.get(&(node, path.to_vec())) {
        return v;
    }
    let mut p2 = vec![node];
    p2.extend_from_slice(path);
    let vals: Vec<u32> = d.parents[node]
        .iter()
        .map(|&p| heval(a, d, funcs, assign, p, &p2))
        .collect();
    let vf = &funcs[node];
    let k: usize = vals
        .iter()
        .zip(&vf.strides)
        .map(|(&v, &s)| v as usize * s)
        .sum();
    vf.output(assign[node] as usize, k)
}

fn for_all(radices: &[usize], mut f: impl FnMut(&[u32])) {
    let mut cur = vec![0u32; radices.len()];
    loop {
        f(&cur);
        let mut i = 0;
        while i < cur.len() {
            cur[i] += 1;
            if (cur[i] as usize) < radices[i] {
                break;
            }
            cur[i] = 0;
            i += 1;
        }
        if i == cur.len() {
            return;
        }
    }
}

/// A descendant-closed right side (Condition 1), from a random non-empty seed.
fn random_right(rng: &mut Rng, dag: &Dag) -> Vec<bool> {
    let mut right = vec![false; dag.n()];
    let seed = rng.below(dag.n() as u64) as usize;
    let mut stack = vec![seed];
    for v in 0..dag.n() {
        if rng.chance(1, 4) {
            stack.push(v);
        }
    }
    while let Some(v) = stack.pop() {
        if !right[v] {
            right[v] = true;
            stack.extend(dag.children[v].iter().copied());
        }
    }
    right
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn rule_p_program_equals_heval_and_pnf(seed in any::<u64>()) {
        let mut rng = Rng(seed | 1);
        let dag = random_dag(&mut rng, 5, 3, true);
        let funcs: Vec<VarFunctions> = (0..dag.n()).map(|v| VarFunctions::all(&dag, v).unwrap()).collect();
        let outcome = rng.below(dag.n() as u64) as usize;
        let t = random_term(&mut rng, &dag, outcome, 2);
        let prog = compile_term(&dag, &t);
        let pnf = pnf_term(&t, &dag);
        // PNF arguments are parents of their term's outcome
        fn parents_only(t: &RTerm, dag: &Dag) -> bool {
            t.args.iter().all(|a| dag.parents[t.var.0].contains(&a.var().0)
                && match a { RArg::Nested(i) => parents_only(i, dag), _ => true })
        }
        prop_assert!(parents_only(&pnf, &dag));
        let prog_pnf = compile_term(&dag, &pnf);
        let a = interventional_matrix(&t, &dag);
        let mut scratch = Vec::new();
        let mut assign = vec![0u32; dag.n()];
        for _ in 0..64 {
            for v in 0..dag.n() {
                assign[v] = rng.below(funcs[v].len() as u64) as u32;
            }
            let x = prog.eval(&funcs, &assign, &mut scratch);
            prop_assert_eq!(x, heval(&a, &dag, &funcs, &assign, outcome, &[]));
            prop_assert_eq!(x, prog_pnf.eval(&funcs, &assign, &mut scratch));
        }
    }

    #[test]
    fn only_r_equals_its_definition(seed in any::<u64>()) {
        let mut rng = Rng(seed | 1);
        let dag = random_dag(&mut rng, 4, 2, false);
        let funcs: Vec<VarFunctions> = (0..dag.n()).map(|v| VarFunctions::all(&dag, v).unwrap()).collect();
        let is_right = random_right(&mut rng, &dag);
        let rvars: Vec<usize> = (0..dag.n()).filter(|&v| is_right[v]).collect();
        let lvars: Vec<usize> = (0..dag.n()).filter(|&v| !is_right[v]).collect();
        let types = RightTypes::enumerate(&funcs, rvars.clone(), &[], 1 << 20).unwrap();
        let mut events = Vec::new();
        for _ in 0..1 + rng.below(2) {
            let v = rng.below(dag.n() as u64) as usize;
            let level = rng.below(dag.levels[v] as u64) as u32;
            if rng.chance(1, 4) {
                events.push(REvent::Factual { var: VarId(v), level, span: Span::DUMMY });
            } else {
                events.push(REvent::Counterfactual {
                    term: random_term(&mut rng, &dag, v, 1),
                    level,
                    span: Span::DUMMY,
                });
            }
        }
        let p = RProb { events, span: Span::DUMMY };
        let pp = ProbProgram::compile(&dag, &p);
        let got = check_only_r(&pp, &dag, &funcs, &types, &is_right, u64::MAX);
        // the definition: for every right-side type, the event is the same for every
        // assignment of *all* left-side response functions
        let lrad: Vec<usize> = lvars.iter().map(|&v| funcs[v].len()).collect();
        let mut want = true;
        let mut assign = vec![0u32; dag.n()];
        let mut scratch = Vec::new();
        for t in 0..types.n_types {
            types.fill(t, &mut assign);
            let mut seen: Option<bool> = None;
            for_all(&lrad, |l| {
                for (i, &v) in lvars.iter().enumerate() { assign[v] = l[i]; }
                let e = pp.holds(&funcs, &assign, &mut scratch);
                match seen {
                    None => seen = Some(e),
                    Some(s) if s != e => want = false,
                    _ => {}
                }
            });
        }
        prop_assert_eq!(got.holds, want);
        // the syntactic conditions are sufficient
        if got.syntactic { prop_assert!(got.holds); }
        if !got.holds { prop_assert!(got.witness.is_some()); }
    }

    #[test]
    fn p_matrix_is_proposition_2(seed in any::<u64>()) {
        let mut rng = Rng(seed | 1);
        let dag = random_dag(&mut rng, 4, 2, true);
        let funcs: Vec<VarFunctions> = (0..dag.n()).map(|v| VarFunctions::all(&dag, v).unwrap()).collect();
        let is_right = random_right(&mut rng, &dag);
        let rvars: Vec<usize> = (0..dag.n()).filter(|&v| is_right[v]).collect();
        let lvars: Vec<usize> = (0..dag.n()).filter(|&v| !is_right[v]).collect();
        // ternary variables with two ternary parents have 3^9 response functions: skip DAGs
        // whose type space or left-side enumeration is too large to check exhaustively
        let types = RightTypes::enumerate(&funcs, rvars.clone(), &[], 1 << 16);
        prop_assume!(types.is_ok());
        let types = types.unwrap();
        let n_left: f64 = lvars.iter().map(|&v| funcs[v].len() as f64).product();
        prop_assume!(n_left * (types.n_types.min(64) as f64) <= 2e6);
        let (p, zeros) = build_p(&dag, &funcs, &types, &lvars, &Observation::joint(dag.n()));
        prop_assert!(zeros.iter().all(|z| !p.rows.contains(z)));
        let n_l: usize = lvars.iter().map(|&v| dag.levels[v] as usize).product();
        for col in &p.columns {
            prop_assert_eq!(col.len(), n_l);
        }
        let row_of: BTreeMap<String, usize> =
            p.rows.iter().enumerate().map(|(i, o)| (o.symbol.clone(), i)).collect();
        let factual: Vec<_> = (0..dag.n()).map(|v| compile_factual(&dag, v)).collect();
        let lrad: Vec<usize> = lvars.iter().map(|&v| funcs[v].len()).collect();
        let mut assign = vec![0u32; dag.n()];
        let mut scratch = Vec::new();
        let mut ok = true;
        for t in 0..types.n_types.min(64) {
            types.fill(t, &mut assign);
            for_all(&lrad, |l| {
                for (i, &v) in lvars.iter().enumerate() { assign[v] = l[i]; }
                let w: Vec<u32> = factual.iter().map(|pr| pr.eval(&funcs, &assign, &mut scratch)).collect();
                let event = rvars.iter().map(|&v| (dag.names[v].clone(), w[v])).collect();
                let given = lvars.iter().map(|&v| (dag.names[v].clone(), w[v])).collect();
                let sym = co_lp::Observable::new(event, given).symbol;
                match row_of.get(&sym) {
                    Some(&i) => ok &= p.get(i, t) == 1,
                    None => ok = false,
                }
            });
        }
        prop_assert!(ok);
    }
}
