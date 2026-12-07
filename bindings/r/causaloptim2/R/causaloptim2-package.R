#' causaloptim2: exact causal bounds via a Rust engine
#'
#' `causaloptim2` computes sharp symbolic bounds on causal effects with exact rational
#' arithmetic. A model is a DAG with categorical variables, latent sets, a query and optional
#' constraints; `solve()` enumerates the vertices of the dual polyhedra exactly with the vendored
#' cddlib and returns the bounds as max/min of affine functions of the observable distribution.
#'
#' The package exposes the whole engine, not only a loader (decision D11):
#'
#' * models: [model()], [from_igraph()], [to_igraph()], [from_causaloptim()] and the editing
#'   functions ([add_edge()], [add_latent()], [set_levels()], [set_monotone()],
#'   [set_observation()], [set_sides()]);
#' * queries and constraints: [set_query()], [add_constraint()], [add_parameter()],
#'   [parse_query()], [expand_query()], [check_query()];
#' * bounds: [solve()], [solve_many()], [solve_at()], and the accessors [lower_terms()],
#'   [upper_terms()], [observables()], [observable_constraints()], [sharpness()], [provenance()];
#' * data: [evaluate()], [observable_probs()], [check_observable_constraints()],
#'   [as_function()], [bootstrap()];
#' * intermediates: [compile_model()], [response_types()], [p_matrix()], [objective()], [lp()],
#'   [dual_vertices()], [explain()];
#' * certificates: [certificates()], [certify_at()], [verify_certificate()];
#' * export: [export()] (LaTeX, MathML, Markdown, text, JSON, R, Python, JS, Stan, Julia),
#'   [latex()], [export_lp()] (cdd `.ine`, lrs, MPS, CPLEX LP);
#' * simulation: [sample_distribution()], [sample_distribution_rational()], [simulate_bounds()],
#'   [random_model()];
#' * input and output: [read_cobound()], [write_cobound()], [read_bounds()], [write_bounds()],
#'   [to_json()], [from_json()], [model_hash()].
#'
#' The package is GPL-2.0-or-later (decision D2) because it bundles cddlib.
#'
#' @name causaloptim2-package
#' @useDynLib causaloptim2, .registration = TRUE
"_PACKAGE"
