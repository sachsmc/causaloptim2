//! A compact copy of the model's DAG for the construction stage: names, levels, parents in
//! declaration order, children and a topological order. Variable indices are the model's
//! [`co_model::VarId`]s (declaration order), which are also the [`co_query::VarId`] indices of a
//! vocabulary built with [`vocabulary`].

use co_model::Model;
use co_query::Vocabulary;

/// The DAG of a model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dag {
    /// Variable names, in declaration order.
    pub names: Vec<String>,
    /// Number of levels of each variable.
    pub levels: Vec<u32>,
    /// Parents of each variable, ascending (declaration order).
    pub parents: Vec<Vec<usize>>,
    /// Children of each variable, ascending.
    pub children: Vec<Vec<usize>>,
    /// A topological order (parents before children).
    pub topo: Vec<usize>,
}

impl Dag {
    /// The DAG of a validated model.
    pub fn from_model(m: &Model) -> Dag {
        let n = m.n_vars();
        Dag {
            names: (0..n).map(|v| m.name(v).to_string()).collect(),
            levels: (0..n).map(|v| m.var(v).levels).collect(),
            parents: (0..n)
                .map(|v| m.parents(v).iter().copied().collect())
                .collect(),
            children: (0..n)
                .map(|v| m.children(v).iter().copied().collect())
                .collect(),
            topo: m.topological_order(),
        }
    }

    /// Build from parent lists (names `V0`, `V1`, … unless given). Panics on a cycle. For
    /// tests and generators.
    pub fn from_parents(names: Vec<String>, levels: Vec<u32>, parents: Vec<Vec<usize>>) -> Dag {
        let n = names.len();
        assert_eq!(levels.len(), n);
        assert_eq!(parents.len(), n);
        let mut parents = parents;
        let mut children = vec![Vec::new(); n];
        for (v, ps) in parents.iter_mut().enumerate() {
            ps.sort_unstable();
            ps.dedup();
            for &p in ps.iter() {
                children[p].push(v);
            }
        }
        // Kahn's algorithm, smallest index first.
        let mut indeg: Vec<usize> = parents.iter().map(Vec::len).collect();
        let mut ready: std::collections::BTreeSet<usize> =
            (0..n).filter(|&v| indeg[v] == 0).collect();
        let mut topo = Vec::with_capacity(n);
        while let Some(&v) = ready.iter().next() {
            ready.remove(&v);
            topo.push(v);
            for &c in &children[v] {
                indeg[c] -= 1;
                if indeg[c] == 0 {
                    ready.insert(c);
                }
            }
        }
        assert_eq!(topo.len(), n, "graph has a cycle");
        Dag {
            names,
            levels,
            parents,
            children,
            topo,
        }
    }

    /// Number of variables.
    pub fn n(&self) -> usize {
        self.names.len()
    }

    /// `ancestors[u]` is true iff `u` has a directed path to `v` (`u != v`).
    pub fn ancestors_of(&self, v: usize) -> Vec<bool> {
        let mut seen = vec![false; self.n()];
        let mut stack = self.parents[v].clone();
        while let Some(u) = stack.pop() {
            if !seen[u] {
                seen[u] = true;
                stack.extend(self.parents[u].iter().copied());
            }
        }
        seen
    }

    /// True if there is a directed path from `from` to `to` whose interior avoids every
    /// variable for which `blocked` is true (the endpoints are not checked).
    pub fn path_avoiding(&self, from: usize, to: usize, blocked: &[bool]) -> bool {
        let mut seen = vec![false; self.n()];
        let mut stack = vec![from];
        seen[from] = true;
        while let Some(u) = stack.pop() {
            for &w in &self.children[u] {
                if w == to {
                    return true;
                }
                if blocked[w] || seen[w] {
                    continue;
                }
                seen[w] = true;
                stack.push(w);
            }
        }
        false
    }
}

/// The co-query vocabulary of a model, with variables in declaration order (so that
/// `co_query::VarId(i)` is the model's variable `i`) and the declared parameters.
pub fn vocabulary(m: &Model) -> Vocabulary {
    Vocabulary::new((0..m.n_vars()).map(|v| (m.name(v).to_string(), m.var(v).levels)))
        .with_parameters(m.parameters().iter().map(|p| p.name.clone()))
}
