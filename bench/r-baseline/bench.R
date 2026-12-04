suppressPackageStartupMessages({library(causaloptim); library(igraph)})
cat("causaloptim", as.character(packageVersion("causaloptim")), "\n")
tm <- function(label, g, eff, constraints = NULL) {
  t1 <- system.time(obj <- analyze_graph(g, constraints = constraints, effectt = eff))["elapsed"]
  t2 <- system.time(b <- optimize_effect_2(obj))["elapsed"]
  cat(sprintf("%-38s |q|=%5d |p|=%3d  analyze=%7.2fs  optimize=%7.2fs  terms(L/U)=%d/%d\n",
              label, length(obj$variables), length(obj$parameters), t1, t2,
              length(b$expressions$lower), length(b$expressions$upper)))
}
ate <- "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}"
g <- graph_from_literal(X -+ Y, Ur -+ X, Ur -+ Y) |> initialize_graph()
tm("confounded X->Y", g, ate)
g <- graph_from_literal(Z -+ X, X -+ Y, Ul -+ Z, Ur -+ X, Ur -+ Y) |> initialize_graph()
tm("IV binary", g, ate)
g3 <- g; V(g3)$nvals[V(g3)$name == "Z"] <- 3
tm("IV ternary Z", g3, ate)
g3b <- g; V(g3b)$nvals[V(g3b)$name == "X"] <- 3
tm("IV ternary X", g3b, "p{Y(X = 2) = 1} - p{Y(X = 0) = 1}")
g <- graph_from_literal(Z1 -+ X, Z2 -+ X, Z2 -+ Z1, Ul -+ Z1, Ul -+ Z2, X -+ Y, Ur -+ X, Ur -+ Y) |> initialize_graph()
tm("two IVs (MIV)", g, ate)
g <- graph_from_literal(X -+ Z, Z -+ Y, X -+ Y, Ur -+ Z, Ur -+ Y) |> initialize_graph()
tm("mediator NDE", g, "p{Y(X = 1, Z(X = 0)) = 1} - p{Y(X = 0, Z(X = 0)) = 1}")
g <- graph_from_literal(Z -+ X, X -+ M, M -+ Y, X -+ Y, Ul -+ Z, Ur -+ X, Ur -+ M, Ur -+ Y) |> initialize_graph()
tm("IV + mediator, total effect", g, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}")
