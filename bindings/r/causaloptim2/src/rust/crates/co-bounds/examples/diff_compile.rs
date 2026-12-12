//! Inspect the compiled objective without enumerating a dual polyhedron.
//! Useful when diagnosing large differential examples whose full solve is expensive.
use co_bounds::num;
use co_model::Model;

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: diff_compile MODEL.cobound");
    let model = Model::from_path(path).expect("load model");
    let compiled =
        co_lp::compile(&model, &co_lp::CompileOptions::default()).expect("compile model");
    let alpha = &compiled.full.objective.as_ref().expect("objective").alpha;
    let n_nonzero = alpha.iter().filter(|a| a.0 != num::zero()).count();
    println!(
        "{}",
        serde_json::json!({
            "query_expanded": compiled.query_expanded,
            "unmerged_columns": compiled.full.n_cols(),
            "merged_columns": compiled.problem().n_cols(),
            "nonzero_objective_coefficients": n_nonzero,
        })
    );
}
