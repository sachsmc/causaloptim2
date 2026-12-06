//! Property tests (card E2 acceptance): on random DAGs with at most 7 variables and random
//! latent sets, the automatic right side is the unique ⊆-minimal admissible right side found by
//! brute force over all bipartitions, and every admissible right side contains it.
//! `exhaustive_up_to_four_variables` checks the same claim on every DAG with at most four
//! variables, every district structure and every outcome set.

use co_model::{minimal_sets, Model, VarSet};
use proptest::prelude::*;
use serde_json::{json, Value};

/// All set partitions of `0..n` (each block becomes one latent set if it has >= 2 members).
fn set_partitions(n: usize) -> Vec<Vec<Vec<usize>>> {
    let mut out: Vec<Vec<Vec<usize>>> = vec![vec![]];
    for v in 0..n {
        let mut next = Vec::new();
        for p in &out {
            for b in 0..p.len() {
                let mut q = p.clone();
                q[b].push(v);
                next.push(q);
            }
            let mut q = p.clone();
            q.push(vec![v]);
            next.push(q);
        }
        out = next;
    }
    out
}

#[test]
fn exhaustive_up_to_four_variables() {
    // WLOG the topological order is 0..n (outcome sets range over all subsets, so relabelling
    // adds nothing). Districts only matter up to their partition, so one latent set per block.
    let mut checked = 0usize;
    for n in 1..=4usize {
        let pairs: Vec<(usize, usize)> = (0..n)
            .flat_map(|i| (i + 1..n).map(move |j| (i, j)))
            .collect();
        for emask in 0u32..(1 << pairs.len()) {
            let edges: Vec<(usize, usize)> = pairs
                .iter()
                .enumerate()
                .filter(|(k, _)| emask >> k & 1 == 1)
                .map(|(_, &p)| p)
                .collect();
            for part in set_partitions(n) {
                let latent_sets: Vec<Vec<usize>> =
                    part.into_iter().filter(|b| b.len() >= 2).collect();
                for omask in 1u32..(1 << n) {
                    let outcomes: Vec<usize> = (0..n).filter(|&v| omask >> v & 1 == 1).collect();
                    let c = Case {
                        n,
                        perm: (0..n).collect(),
                        edges: edges.clone(),
                        latent_sets: latent_sets.clone(),
                        outcomes,
                    };
                    let (m, o) = build(&c);
                    let auto = m.auto_sides(&o).right;
                    let adm = m.admissible_right_sides_brute_force(&o).unwrap();
                    assert_eq!(
                        minimal_sets(&adm),
                        vec![auto.clone()],
                        "counterexample: {c:?}"
                    );
                    assert!(
                        adm.iter().all(|r| auto.is_subset(r)),
                        "counterexample: {c:?}"
                    );
                    checked += 1;
                }
            }
        }
    }
    // 1 + 2*2*3 + 8*5*7 + 64*15*15 cases
    assert_eq!(checked, 1 + 12 + 280 + 14400);
}

#[derive(Clone, Debug)]
struct Case {
    n: usize,
    perm: Vec<usize>,
    edges: Vec<(usize, usize)>,
    latent_sets: Vec<Vec<usize>>,
    outcomes: Vec<usize>,
}

fn case_strategy() -> impl Strategy<Value = Case> {
    (1usize..=7).prop_flat_map(|n| {
        let pairs: Vec<(usize, usize)> = (0..n)
            .flat_map(|i| (i + 1..n).map(move |j| (i, j)))
            .collect();
        let np = pairs.len();
        (
            Just(n),
            Just((0..n).collect::<Vec<usize>>()).prop_shuffle(),
            proptest::collection::vec(proptest::bool::weighted(0.35), np),
            proptest::collection::vec(proptest::collection::btree_set(0..n, 0..=n), 0..=3),
            proptest::collection::btree_set(0..n, 1..=n.clamp(1, 3)),
            Just(pairs),
        )
            .prop_map(|(n, perm, mask, sets, outcomes, pairs)| Case {
                n,
                perm,
                edges: pairs
                    .into_iter()
                    .zip(mask)
                    .filter(|(_, b)| *b)
                    .map(|(p, _)| p)
                    .collect(),
                latent_sets: sets
                    .into_iter()
                    .filter(|s| s.len() >= 2)
                    .map(|s| s.into_iter().collect())
                    .collect(),
                outcomes: outcomes.into_iter().collect(),
            })
    })
}

fn build(c: &Case) -> (Model, VarSet) {
    // Topological order is 0..n; names are assigned through a random permutation so that
    // declaration order and topological order differ.
    let name = |i: usize| format!("V{}", c.perm[i]);
    let variables: Vec<Value> = (0..c.n)
        .map(|i| json!({"name": name(i), "levels": 2}))
        .collect();
    let edges: Vec<Value> = c
        .edges
        .iter()
        .map(|&(a, b)| json!({"from": name(a), "to": name(b)}))
        .collect();
    let sets: Vec<Value> = c
        .latent_sets
        .iter()
        .map(|s| json!({"members": s.iter().map(|&i| name(i)).collect::<Vec<_>>()}))
        .collect();
    let m = Model::from_json_value(json!({
        "schema_version": "1.0.0", "variables": variables, "edges": edges, "latent_sets": sets
    }))
    .expect("random DAG loads");
    let outcome_names: Vec<String> = c.outcomes.iter().map(|&i| name(i)).collect();
    let o = m.var_set(&outcome_names).unwrap();
    (m, o)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn auto_right_side_is_the_unique_minimal_admissible_one(c in case_strategy()) {
        let (m, o) = build(&c);
        let sa = m.auto_sides(&o);
        let admissible = m.admissible_right_sides_brute_force(&o).unwrap();
        // the auto side is admissible
        prop_assert!(m.check_partition(&sa.left, &sa.right, &o).is_empty());
        prop_assert!(admissible.contains(&sa.right));
        // unique minimal element, equal to the auto side
        let mins = minimal_sets(&admissible);
        prop_assert_eq!(mins, vec![sa.right.clone()]);
        // every admissible right side contains it (so it is also the minimum by size)
        for r in &admissible {
            prop_assert!(sa.right.is_subset(r));
        }
        // alternatives enumerate exactly the admissible sides
        let mut alts = m.alternative_right_sides(&o, usize::MAX);
        alts.sort();
        let mut adm = admissible.clone();
        adm.sort();
        prop_assert_eq!(alts, adm);
    }

    #[test]
    fn enlarging_gives_the_minimal_admissible_superset(c in case_strategy(), extra in proptest::collection::btree_set(0usize..7, 0..3)) {
        let (m, o) = build(&c);
        let extra: VarSet = extra.into_iter().filter(|&v| v < m.n_vars()).collect();
        let sa = m.auto_sides(&o);
        let big = sa.enlarge_right(&m, &extra);
        prop_assert!(m.check_partition(&big.left, &big.right, &o).is_empty());
        prop_assert!(sa.right.is_subset(&big.right) && extra.is_subset(&big.right));
        let need: VarSet = sa.right.union(&extra).copied().collect();
        let candidates: Vec<VarSet> = m.admissible_right_sides_brute_force(&o).unwrap()
            .into_iter().filter(|r| need.is_subset(r)).collect();
        prop_assert_eq!(minimal_sets(&candidates), vec![big.right.clone()]);
        // every right-side variable has a reason, and the explanation chain terminates
        for &v in &big.right {
            prop_assert!(big.reasons.contains_key(&v));
            prop_assert!(big.explain(&m, v).ends_with('.'));
        }
    }

    #[test]
    fn checks_on_the_auto_partition_have_no_errors(c in case_strategy()) {
        let (m, o) = build(&c);
        let sa = m.auto_sides(&o);
        let d = m.check_sides(&sa);
        prop_assert!(d.iter().all(|x| !x.is_error()), "{:?}", d);
        // the drawn-vs-used diff is consistent with the drawn sets
        let diff = m.confounding_diff(&sa.left, &sa.right);
        prop_assert!(diff.drawn_spanning.is_empty());
        let r_covered = sa.right.len() < 2
            || diff.drawn_right.iter().any(|&i| sa.right.is_subset(&m.latent_sets()[i].members));
        prop_assert_eq!(diff.right_added, !r_covered);
    }

    #[test]
    fn suggested_move_right_fixes_resolve_the_violation(c in case_strategy(), mask in 0u32..128) {
        // For an arbitrary partition with the outcomes on the right, applying the first
        // MoveToRight fix of any diagnostic gives a partition without that diagnostic's problem;
        // applying all of them in turn reaches an admissible partition.
        let (m, o) = build(&c);
        let mut right: VarSet = (0..m.n_vars()).filter(|&v| mask >> v & 1 == 1).collect();
        right.extend(o.iter().copied());
        for _ in 0..=m.n_vars() {
            let left: VarSet = m.all_vars().difference(&right).copied().collect();
            let d = m.check_partition(&left, &right, &o);
            let Some(first) = d.first() else { break };
            let fix = first.fixes.iter().find_map(|f| match &f.action {
                co_model::FixAction::MoveToRight { variables } => Some(variables.clone()),
                _ => None,
            });
            let vars = fix.expect("every condition error offers a move-right fix");
            let add = m.var_set(&vars).unwrap();
            prop_assert!(!add.is_empty());
            right.extend(add);
        }
        let left: VarSet = m.all_vars().difference(&right).copied().collect();
        prop_assert!(m.check_partition(&left, &right, &o).is_empty());
    }
}
