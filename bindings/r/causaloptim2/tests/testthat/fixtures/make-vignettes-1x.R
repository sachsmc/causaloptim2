# Build the 1.x reference fixture for the vignette-parity tests (run with causaloptim 1.1.0
# installed, from the package root: Rscript tests/testthat/fixtures/make-vignettes-1x.R).
#
# Each case is one programmatic example of the causaloptim 1.1.0 vignettes (example-code,
# certification, hyperarc-example, shinyapp): the 1.x igraph, effectt and constraints, plus an
# exact rational sample point from 1.x `sample_distribution_rational()` and the 1.x bound values
# from `interpret_bounds()` at that point. test-vignettes.R converts the same inputs with
# `from_causaloptim()` and compares.
suppressMessages({
  library(causaloptim)
  library(igraph)
})
stopifnot(utils::packageVersion("causaloptim") == "1.1.0")

out <- list()
add <- function(id, graph, effectt, constraints = NULL, seed = 1, supported = TRUE) {
  g <- initialize_graph(graph)
  obj <- analyze_graph(g, constraints = constraints, effectt = effectt)
  opp <- optimize_effect_2(obj)
  f <- interpret_bounds(opp$bounds, obj$parameters)
  set.seed(seed)
  pr <- sample_distribution_rational(obj$causal_model)
  pr <- pr[obj$parameters]
  stopifnot(!any(is.na(pr)), setequal(names(pr), obj$parameters))
  num <- vapply(pr, function(s) {
    parts <- strsplit(s, "/", fixed = TRUE)[[1]]
    if (length(parts) == 1) as.numeric(parts[1]) else as.numeric(parts[1]) / as.numeric(parts[2])
  }, numeric(1))
  vals <- unlist(do.call(f, as.list(num)))
  out[[length(out) + 1L]] <<- list(
    id = id, graph = g, effectt = effectt, constraints = constraints,
    p = pr, lower = as.numeric(vals[1]), upper = as.numeric(vals[2]), supported = supported
  )
  cat("case", id, ": lower", vals[1], "upper", vals[2], "\n")
}

# --- vignette example-code -------------------------------------------------
b <- graph_from_literal(X -+ Y, Ur -+ X, Ur -+ Y)
V(b)$nvals <- c(3, 2, 2)
add("example-code-1", b, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}", seed = 11)
add("example-code-2", b, "p{Y(X = 2) = 1} - p{Y(X = 0) = 1}", seed = 12)
add("example-code-3", b, "p{Y(X = 2) = 1} - p{Y(X = 1) = 1}", seed = 13)

b1 <- graph_from_literal(
  Z1 -+ X, Z2 -+ X, Z2 -+ Z1, Ul -+ Z1, Ul -+ Z2,
  X -+ Y, Ur -+ X, Ur -+ Y
)
V(b1)$leftside <- c(1, 0, 1, 1, 0, 0)
V(b1)$latent <- c(0, 0, 0, 1, 0, 1)
V(b1)$nvals <- c(2, 2, 2, 2, 2, 2)
E(b1)$rlconnect <- c(0, 0, 0, 0, 0, 0, 0, 0)
E(b1)$edge.monotone <- c(0, 0, 0, 0, 0, 0, 0, 0)
add("example-code-multi", b1, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}", seed = 14)

b2 <- graph_from_literal(Z1 -+ X, Ul -+ Z1, X -+ Y, Ur -+ X, Ur -+ Y)
V(b2)$leftside <- c(1, 0, 1, 0, 0)
V(b2)$latent <- c(0, 0, 1, 0, 1)
V(b2)$nvals <- c(2, 2, 2, 2, 2)
E(b2)$rlconnect <- c(0, 0, 0, 0, 0)
E(b2)$edge.monotone <- c(0, 0, 0, 0, 0)
add("example-code-single", b2, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}", seed = 15)

b3 <- graph_from_literal(Z3 -+ X, Ul -+ Z3, X -+ Y, Ur -+ X, Ur -+ Y)
V(b3)$leftside <- c(1, 0, 1, 0, 0)
V(b3)$latent <- c(0, 0, 1, 0, 1)
V(b3)$nvals <- c(4, 2, 2, 2, 2)
E(b3)$rlconnect <- c(0, 0, 0, 0, 0)
E(b3)$edge.monotone <- c(0, 0, 0, 0, 0)
add("example-code-quad", b3, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}", seed = 16)

# measurement error in the outcome: a counterfactual constraint
b4 <- graph_from_literal(Ul -+ X -+ Y -+ Y2, Ur -+ Y, Ur -+ Y2)
V(b4)$leftside <- c(1, 1, 0, 0, 0)
V(b4)$latent <- c(1, 0, 1, 0, 1)
V(b4)$nvals <- c(2, 2, 2, 2, 2)
E(b4)$rlconnect <- c(0, 0, 0, 0, 0)
E(b4)$edge.monotone <- c(0, 0, 0, 0, 0)
add("example-code-measurement-error", b4, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}",
  constraints = "Y2(Y = 1) >= Y2(Y = 0)", seed = 17, supported = FALSE
)

# --- vignette certification ------------------------------------------------
bc <- graph_from_literal(X -+ Y, Ur -+ X, Ur -+ Y) |> initialize_graph()
add("certification-confounded", bc, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}", seed = 1)

biv <- graph_from_literal(Z -+ X, X -+ Y, Ul -+ Z, Ur -+ X, Ur -+ Y) |> initialize_graph()
add("certification-iv", biv, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}", seed = 2)

bmed <- graph_from_literal(X -+ Z, Z -+ Y, X -+ Y, Ur -+ Z, Ur -+ Y) |> initialize_graph()
add("certification-mediator", bmed, "p{Y(X = 1, Z = 0) = 1} - p{Y(X = 0, Z = 0) = 1}", seed = 3)

# --- vignette hyperarc -----------------------------------------------------
gh <- graph_from_literal(X1 -+ X2, X2 -+ X3, Ur -+ X2:X3) |> initialize_graph()
add("hyperarc-local", gh, "p{X3(X2 = 1) = 1}", seed = 4)

# --- vignette shinyapp -----------------------------------------------------
bs <- graph_from_literal(Z -+ X, X -+ Y, Ul -+ Z, Ur -+ X, Ur -+ Y)
V(bs)$leftside <- c(1, 0, 0, 1, 0)
V(bs)$latent <- c(0, 0, 0, 1, 1)
V(bs)$nvals <- c(2, 2, 2, 2, 2)
E(bs)$rlconnect <- E(bs)$edge.monotone <- c(0, 0, 0, 0, 0)
add("shinyapp-iv-monotone", bs, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}",
  constraints = "X(Z = 1) >= X(Z = 0)", seed = 5
)

dir.create("tests/testthat/fixtures", showWarnings = FALSE, recursive = TRUE)
saveRDS(out, "tests/testthat/fixtures/vignettes-1x.rds", version = 2)
cat("wrote", length(out), "cases\n")
