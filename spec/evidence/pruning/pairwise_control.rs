//! Synthetic instrumentation control, based on dominance.rs pairwise tie test.
use co_bounds::{dominance::prune_bound, num::Q, Bound, BoundKind, CddBackend, Term};
use co_lp::{LinearProblem, PMatrix};
use std::collections::BTreeMap;

fn q(n: i64) -> Q { Q::from_integer(n.into()) }
fn main() {
    let obs = co_lp::Observable::new([(String::from("X"), 1)].into(), BTreeMap::new());
    let p = LinearProblem {
        column_names: vec!["a".into(), "b".into()],
        p: PMatrix { rows: vec![obs], row_block: vec![None], left_marginals: vec![],
                     columns: vec![vec![], vec![0]] },
        objective: None, constraint_rows: vec![],
    };
    for kind in [BoundKind::Max, BoundKind::Min] {
        let (worse, better) = if kind == BoundKind::Max { (0, 1) } else { (1, 0) };
        let t = |c| Term::new(q(c), [("p_X_1".into(), q(1))]);
        let bound = Bound { kind, terms: vec![t(worse), t(better), t(better)] };
        let result = prune_bound(&bound, &p, &CddBackend).unwrap();
        assert_eq!(result.kept_indices, vec![2]);
        println!("kind={kind:?} kept={:?}", result.kept_indices);
    }
}
