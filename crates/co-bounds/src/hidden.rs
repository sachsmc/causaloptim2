//! Hidden (unobserved) model variables: a minimal linear observation map, provisional until
//! card X1 defines observation regimes in `.cobound` (proposal A2).
//!
//! * A hidden **outcome-side** variable is marginalised out: the rows of `P` that differ only
//!   in its value are summed (each column has one 1 per conditioning stratum, so the summed
//!   rows stay 0/1). Example: a latent outcome `Y` measured by `Y2` (`meas_error_outcome`).
//! * A hidden **conditioning-side** variable must be a deterministic function of the other
//!   conditioning-side variables (a single remaining response function, e.g. after the
//!   restrictions `Am(A = 0) = 0`, `Am(A = 1) = 1`). The strata in which it disagrees with that
//!   function have probability zero and are dropped, and it is removed from the conditioning
//!   sets. Example: the copies `Am = A`, `Ay = A` of interventional direct effects
//!   (`interventional_direct`).
//!
//! Both are what causaloptim 1.x does for latent (non-`U`) variables and custom `p.vals`.

use std::collections::BTreeMap;

use co_lp::{Compiled, Diagnostic, Observable, PMatrix};

/// `B306`: an invalid hidden variable.
pub const INVALID_HIDDEN: &str = "B306";

/// The hidden variables a model requests through `extensions."x-hidden"` (a list of variable
/// names; provisional until card X1).
pub fn from_extensions(model: &co_model::Model) -> Vec<String> {
    model
        .document()
        .extensions
        .as_ref()
        .and_then(|x| x.get("x-hidden"))
        .and_then(serde_json::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn err(msg: String) -> Vec<Diagnostic> {
    vec![Diagnostic::error(INVALID_HIDDEN, msg)]
}

/// Apply the observation map of `hidden` to the compiled problem (in place): rewrite `P` of
/// the unmerged problem and recompute the merged columns.
pub fn hide(
    compiled: &mut Compiled,
    hidden: &[String],
    merge_columns: bool,
) -> Result<(), Vec<Diagnostic>> {
    if hidden.is_empty() {
        return Ok(());
    }
    let dag = &compiled.dag;
    let mut ids = Vec::new();
    for h in hidden {
        match dag.names.iter().position(|n| n == h) {
            Some(v) => ids.push(v),
            None => {
                return Err(err(format!(
                    "Hidden variable {h} is not a variable of the model."
                )))
            }
        }
    }
    let is_right = compiled.is_right();
    let hidden_left: Vec<usize> = dag
        .topo
        .iter()
        .copied()
        .filter(|v| ids.contains(v) && !is_right[*v])
        .collect();
    for &h in &hidden_left {
        if compiled.functions[h].len() != 1 {
            return Err(err(format!(
                "Hidden conditioning-side variable {} must be a deterministic function of its parents (it has {} remaining response functions); restrict it, e.g. with `{}(...) = level` constraints, or observe it.",
                dag.names[h],
                compiled.functions[h].len(),
                dag.names[h]
            )));
        }
        if let Some(&p) = compiled.functions[h].parents.iter().find(|&&p| is_right[p]) {
            return Err(err(format!(
                "Hidden conditioning-side variable {} has the outcome-side parent {}.",
                dag.names[h], dag.names[p]
            )));
        }
    }
    if (0..dag.n())
        .filter(|&v| is_right[v])
        .all(|v| ids.contains(&v))
    {
        return Err(err(
            "Every outcome-side variable is hidden, so nothing is observed.".into(),
        ));
    }
    let name_set: Vec<&str> = hidden.iter().map(String::as_str).collect();
    let p = &compiled.full.p;
    let mut map: Vec<Option<u32>> = Vec::with_capacity(p.n_rows());
    let mut rows: Vec<Observable> = Vec::new();
    let mut index: BTreeMap<String, u32> = BTreeMap::new();
    let mut values = vec![0u32; dag.n()];
    for o in &p.rows {
        for (n, &l) in &o.given {
            if let Some(v) = dag.names.iter().position(|x| x == n) {
                values[v] = l;
            }
        }
        let consistent = hidden_left.iter().all(|&h| {
            let f = &compiled.functions[h];
            values[h] == f.output(0, f.config_of(&values))
        });
        if !consistent {
            map.push(None);
            continue;
        }
        let strip = |m: &BTreeMap<String, u32>| -> BTreeMap<String, u32> {
            m.iter()
                .filter(|(n, _)| !name_set.contains(&n.as_str()))
                .map(|(n, l)| (n.clone(), *l))
                .collect()
        };
        let key = Observable::new(strip(&o.event), strip(&o.given));
        let i = *index.entry(key.symbol.clone()).or_insert_with(|| {
            rows.push(key);
            (rows.len() - 1) as u32
        });
        map.push(Some(i));
    }
    let columns: Vec<Vec<u32>> = p
        .columns
        .iter()
        .map(|c| {
            let mut v: Vec<u32> = c.iter().filter_map(|&i| map[i as usize]).collect();
            v.sort_unstable();
            v.dedup();
            v
        })
        .collect();
    let mut left_marginals: Vec<Observable> = Vec::new();
    let mut row_block = Vec::with_capacity(rows.len());
    for o in &rows {
        let b = match left_marginals.iter().position(|m| m.event == o.given) {
            Some(b) => b,
            None => {
                left_marginals.push(Observable::new(o.given.clone(), BTreeMap::new()));
                left_marginals.len() - 1
            }
        };
        row_block.push(b);
    }
    if left_marginals.len() == 1 && left_marginals[0].event.is_empty() {
        left_marginals.clear();
        row_block.iter_mut().for_each(|b| *b = 0);
    }
    compiled.full.p = PMatrix {
        rows,
        row_block,
        left_marginals,
        columns,
    };
    if merge_columns {
        let m = compiled.full.merge_columns();
        compiled.merged = Some(compiled.full.merged(&m));
        compiled.merge = Some(m);
    }
    let (n_cols, n_rows) = {
        let prob = compiled.problem();
        (prob.n_cols() as u64, prob.p.n_rows() as u64)
    };
    compiled.model_used.n_response_types = Some(n_cols);
    compiled.model_used.n_observables = Some(n_rows);
    Ok(())
}
