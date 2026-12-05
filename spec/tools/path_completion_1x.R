# Root cause of the two causaloptim 1.1.0 path-completion failures (card E4).
#
# Usage: Rscript spec/tools/path_completion_1x.R
#
# For the two corpus cases iv_med_implicit and med_xleft_implicit (and one extra
# non-corpus graph, iv_chain) this script
#   1. prints the paths from X to Y returned by check_parents() (used by
#      check_linear_objective) and by find_all_paths() (used by
#      create_effect_vector);
#   2. runs the unmodified 1.1.0 linearity check and analyze_graph() on
#      p{Y(X = 1) = 1} and on its explicitly nested equivalent;
#   3. replaces check_parents() and then also find_all_paths() in the causaloptim
#      namespace (this R process only) by an all-paths walk, and shows when the
#      implicit query then gives the same c0 and R as the explicit nesting.
# Read-only use of causaloptim: assignInNamespace() affects this process only.
# Output is quoted in spec/reports/path-completion.md.

suppressPackageStartupMessages({
  library(causaloptim)
  library(igraph)
})

cases <- list(
  iv_med = list(
    graph = graph_from_literal(Z -+ X, X -+ M, M -+ Y, X -+ Y, Ul -+ Z,
                               Ur -+ X, Ur -+ M, Ur -+ Y),
    explicit = "p{Y(M(X = 1), X = 1) = 1}"),
  med_xleft = list(
    graph = graph_from_literal(X -+ M, M -+ Y, X -+ Y, Ur -+ M, Ur -+ Y),
    explicit = "p{Y(M(X = 1), X = 1) = 1}"),
  # not a corpus case: a base variable with a parent that is not a parent of Y.
  iv_chain = list(
    graph = graph_from_literal(Z -+ X, X -+ M, M -+ Y, Ul -+ Z,
                               Ur -+ X, Ur -+ M, Ur -+ Y),
    explicit = "p{Y(M(X = 1)) = 1}")
)
implicit <- "p{Y(X = 1) = 1}"

paths_str <- function(p) {
  if (!is.list(p)) p <- list(p)
  flat <- list()
  walk <- function(x) {
    if (is.list(x)) for (e in x) walk(e) else flat[[length(flat) + 1]] <<- x
  }
  walk(p)
  keep <- vapply(flat, function(v) v[1] == "X" && v[length(v)] == "Y", TRUE)
  vapply(flat[keep], paste, "", collapse = " -> ")
}

# All directed paths from `from` to `to`, in the list format check_linear_objective
# expects (each element a character vector from `from` to `to`).
all_paths <- function(parent_lookup, from, to, prev = NULL) {
  out <- list()
  rec <- function(node, suffix) {
    if (node == from) {
      out[[length(out) + 1]] <<- c(node, suffix)
      return(invisible())
    }
    for (pa in parent_lookup[[node]]) rec(pa, c(node, suffix))
  }
  rec(to, character(0))
  out
}

# find_all_paths() with the same all-paths walk.
all_paths_fap <- function(respvars, from, to) {
  parent_lookup <- lapply(respvars, function(var) {
    unique(unlist(lapply(var$values, function(fun) names(formals(fun)))))
  })
  vapply(all_paths(parent_lookup, from, to), paste, "", collapse = " -> ")
}

original_check_parents <- causaloptim::check_parents
original_find_all_paths <- causaloptim::find_all_paths
restore <- function() {
  assignInNamespace("check_parents", original_check_parents, "causaloptim")
  assignInNamespace("find_all_paths", original_find_all_paths, "causaloptim")
}

attempt <- function(g, effect) {
  tryCatch(list(ok = TRUE, obj = analyze_graph(g, constraints = NULL, effectt = effect)),
           error = function(e) list(ok = FALSE, msg = conditionMessage(e)))
}

compare <- function(label, im, ex) {
  if (!im$ok) {
    cat(label, ": error: ", im$msg, "\n", sep = "")
  } else {
    cat(label, ": ok; c0 identical to explicit: ",
        identical(as.vector(im$obj$c0), as.vector(ex$obj$c0)),
        "; R identical: ", identical(im$obj$R, ex$obj$R), "\n", sep = "")
  }
}

run_case <- function(name, cs) {
  restore()
  g <- initialize_graph(cs$graph)
  cm <- create_causalmodel(graph = g, prob.form = list(
    out = V(g)$name[V(g)$leftside == 0 & V(g)$latent == 0],
    cond = V(g)$name[V(g)$leftside == 1 & V(g)$latent == 0]))
  respvars <- cm$data$response_functions
  parent_lookup <- lapply(respvars, function(var) {
    unique(unlist(lapply(var$values, function(fun) names(formals(fun)))))
  })
  cat("== ", name, ": implicit ", implicit, ", explicit ", cs$explicit, " ==\n", sep = "")
  cat("parents: ", paste(names(parent_lookup),
                          vapply(parent_lookup, function(p) paste0("{", paste(p, collapse = ","), "}"), ""),
                          sep = " <- ", collapse = "; "), "\n", sep = "")
  cat("check_parents(X, Y):  ", paste(paths_str(original_check_parents(parent_lookup, "X", "Y")), collapse = " | "), "\n", sep = "")
  cat("find_all_paths(X, Y): ", paste(find_all_paths(respvars, "X", "Y"), collapse = " | "), "\n", sep = "")
  roots <- names(parent_lookup)[vapply(parent_lookup, is.null, TRUE)]
  for (r in setdiff(roots, "X")) {
    cat("find_all_paths(", r, ", Y): ", paste(find_all_paths(respvars, r, "Y"), collapse = " | "), "\n", sep = "")
  }

  cat("1.1.0 check_linear_objective: implicit ", check_linear_objective(cm, implicit),
      ", explicit ", check_linear_objective(cm, cs$explicit), "\n", sep = "")
  ex <- attempt(g, cs$explicit)
  stopifnot(ex$ok)
  compare("1.1.0 analyze_graph(implicit)", attempt(g, implicit), ex)

  assignInNamespace("check_parents", all_paths, "causaloptim")
  cat("check_parents patched: check_linear_objective(implicit) ", check_linear_objective(cm, implicit), "\n", sep = "")
  compare("check_parents patched: analyze_graph(implicit)", attempt(g, implicit), ex)

  assignInNamespace("find_all_paths", all_paths_fap, "causaloptim")
  cat("both patched: find_all_paths(X, Y): ", paste(causaloptim:::find_all_paths(respvars, "X", "Y"), collapse = " | "), "\n", sep = "")
  compare("both patched: analyze_graph(implicit)", attempt(g, implicit), ex)
  restore()
  cat("\n")
}

for (nm in names(cases)) run_case(nm, cases[[nm]])
