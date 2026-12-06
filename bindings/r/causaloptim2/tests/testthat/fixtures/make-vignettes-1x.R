# Build the 1.x reference fixture for the vignette-parity tests (run with causaloptim 1.1.0
# installed, from the package root:
# Rscript tests/testthat/fixtures/make-vignettes-1x.R /path/to/causaloptim/vignettes
# An installed package's doc/ directory also works if it contains the Rmd sources).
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
oracle <- list()
numeric_p <- function(p) vapply(p, function(s) {
  parts <- strsplit(as.character(s), "/", fixed = TRUE)[[1]]
  as.numeric(parts[1]) / if (length(parts) == 1L) 1 else as.numeric(parts[2])
}, numeric(1))
add <- function(id, graph, effectt, constraints = NULL, seed = 1) {
  g <- initialize_graph(graph)
  obj <- analyze_graph(g, constraints = constraints, effectt = effectt)
  opp <- optimize_effect_2(obj)
  f <- interpret_bounds(opp$bounds, obj$parameters)
  oracle[[id]] <<- f
  set.seed(seed)
  points <- replicate(4, {
    pr <- sample_distribution_rational(obj$causal_model)[obj$parameters]
    stopifnot(!any(is.na(pr)), setequal(names(pr), obj$parameters))
    list(p = pr, values = unlist(do.call(f, as.list(numeric_p(pr)))))
  }, simplify = FALSE)
  out[[length(out) + 1L]] <<- list(
    id = id, graph = g, effectt = effectt, constraints = constraints,
    points = points
  )
  cat("case", id, ":", length(points), "points\n")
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
  constraints = "Y2(Y = 1) >= Y2(Y = 0)", seed = 17
)

# Exercise the exact program in the simulation vignette, on the first ten usable draws.
args <- commandArgs(trailingOnly = TRUE)
vignettes <- if (length(args)) args[1] else system.file("doc", package = "causaloptim")
src <- readLines(file.path(vignettes, "example-code.Rmd"), warn = FALSE)
start <- grep("^joint <- function", src)
end <- grep("^## simulate and compare", src) - 1L
stopifnot(length(start) == 1L, length(end) == 1L, end > start)
legacy <- new.env()
eval(parse(text = src[start:end]), legacy)
df <- expand.grid(Z1 = 0:1, Z2 = 0:1, X = 0:1, Y = 0:1)
df$Z3 <- with(df, 2 * Z1 + Z2)
paired <- list()
ids <- paste0("example-code-", c("multi", "single", "quad"))
set.seed(211129)
while (length(paired) < 10L) {
  df$Prob <- legacy$joint(df, rnorm(12, sd = 2), runif(1), runif(1))
  if (any(df$Prob == 0)) next
  cond <- legacy$get_cond_probs(df)
  paired[[length(paired) + 1L]] <- setNames(Map(function(f, p) {
    list(p = unlist(p), values = unlist(do.call(f, p)))
  }, oracle[ids], cond), ids)
}
attr(out, "paired_iv") <- paired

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

# Run the old vignette's compact hyperarc oracle, without adding a second engine to 2.0.
src <- readLines(file.path(vignettes, "hyperarc-example.Rmd"), warn = FALSE)
chunk <- function(label) {
  start <- which(startsWith(src, paste0("```{r ", label, "}")))
  stopifnot(length(start) == 1L)
  end <- start + match("```", src[-seq_len(start)]) - 1L
  eval(parse(text = src[(start + 1L):end]), legacy)
}
legacy$makeH <- rcdd::makeH
legacy$scdd <- rcdd::scdd
for (label in c("graph-setup", "card-R", "enumerate-hyperarcs", "run-enumeration",
                "local-bounds", "hyperarc-bounds")) chunk(label)
stopifnot(legacy$card_R == 16L, length(legacy$H) == 12L,
  setequal(trimws(legacy$local_result$expressions$lower), trimws(legacy$hyp_lower)),
  setequal(trimws(legacy$local_result$expressions$upper), trimws(legacy$hyp_upper)))
f_hyp <- interpret_bounds(c(
  paste0("MAX {\n", paste(legacy$hyp_lower, collapse = "\n"), "\n}"),
  paste0("MIN {\n", paste(legacy$hyp_upper, collapse = "\n"), "\n}")
), legacy$p_names)
attr(out, "hyperarc") <- list(local = legacy$card_R, compact = length(legacy$H),
  values = lapply(tail(out, 1L)[[1L]]$points, function(point) {
    unlist(do.call(f_hyp, as.list(numeric_p(point$p))))
  }))

# --- vignette shinyapp -----------------------------------------------------
bs <- graph_from_literal(Z -+ X, X -+ Y, Ul -+ Z, Ur -+ X, Ur -+ Y)
V(bs)$leftside <- c(1, 0, 0, 1, 0)
V(bs)$latent <- c(0, 0, 0, 1, 1)
V(bs)$nvals <- c(2, 2, 2, 2, 2)
E(bs)$rlconnect <- E(bs)$edge.monotone <- c(0, 0, 0, 0, 0)
add("shinyapp-iv-monotone", bs, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}",
  constraints = "X(Z = 1) >= X(Z = 0)", seed = 5
)
add("shinyapp-compliers", bs, "p{X(Z = 1) = 1; X(Z = 0) = 0}", seed = 6)
bm <- graph_from_literal(X -+ M, M -+ Y, X -+ Y, Ur -+ M:Y) |> initialize_graph()
add("shinyapp-nested", bm,
  "p{Y(M(X = 0), X = 1) = 1} - p{Y(M(X = 0), X = 0) = 1}", seed = 7)

dir.create("tests/testthat/fixtures", showWarnings = FALSE, recursive = TRUE)
saveRDS(out, "tests/testthat/fixtures/vignettes-1x.rds", version = 2)
cat("wrote", length(out), "cases\n")
