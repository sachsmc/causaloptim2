suppressPackageStartupMessages({library(causaloptim); library(igraph)})
tm <- function(label, g, eff, constraints = NULL) {
  r <- tryCatch({
  t1 <- system.time(obj <- analyze_graph(g, constraints = constraints, effectt = eff))["elapsed"]
  t2 <- system.time(b <- optimize_effect_2(obj))["elapsed"]
  sprintf("%-38s |q|=%5d |p|=%3d  analyze=%7.2fs  optimize=%7.2fs  terms(L/U)=%d/%d",
              label, length(obj$variables), length(obj$parameters), t1, t2,
              length(b$expressions$lower), length(b$expressions$upper))
  }, error = function(e) sprintf("%-38s ERROR: %s", label, conditionMessage(e)))
  cat(r, "\n")
}
g <- graph_from_literal(Z -+ X, X -+ M, M -+ Y, X -+ Y, Ul -+ Z, Ur -+ X, Ur -+ M, Ur -+ Y) |> initialize_graph()
tm("IV+med, p{Y(X=1)=1}", g, "p{Y(X = 1) = 1}")
tm("IV+med, explicit nested", g, "p{Y(M(X = 1), X = 1) = 1}")
g2 <- graph_from_literal(X -+ M, M -+ Y, X -+ Y, Ur -+ M, Ur -+ Y) |> initialize_graph()
tm("med (X left), p{Y(X=1)=1}", g2, "p{Y(X = 1) = 1}")
g <- graph_from_literal(Z -+ X, X -+ Y, Ul -+ Z, Ur -+ X, Ur -+ Y) |> initialize_graph()
V(g)$nvals[V(g)$name %in% c("Z", "X")] <- 3
tm("IV ternary Z and X", g, "p{Y(X = 2) = 1} - p{Y(X = 0) = 1}")
g <- graph_from_literal(Z1 -+ X, Z2 -+ X, Z2 -+ Z1, Ul -+ Z1, Ul -+ Z2, X -+ Y, Ur -+ X, Ur -+ Y) |> initialize_graph()
tm("two IVs + monotone", g, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}",
   constraints = list("X(Z1 = 1, Z2 = 1) >= X(Z1 = 0, Z2 = 1)"))
