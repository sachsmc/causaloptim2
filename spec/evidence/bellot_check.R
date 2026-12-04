suppressPackageStartupMessages({library(causaloptim); library(igraph); library(rcdd)})
## Check a few of Bellot's (arXiv:2611.33950) numbers independently, in exact arithmetic.

## ---- (1) Pair chain X->W->Y, hyperedges {X,W},{W,Y}: LP with Lemma-2 constraint (25) ----
P16 <- c("000"="1/5","001"="1/20","010"="1/10","011"="3/20","100"="1/20","101"="1/10","110"="1/10","111"="1/4")
rtypes <- list(c(0,0), c(0,1), c(1,0), c(1,1))   # r(0), r(1)
grid <- expand.grid(x = 0:1, rW = 1:4, rY = 1:4)
nq <- nrow(grid)
fW <- function(k, x) rtypes[[k]][x + 1]; fY <- function(k, w) rtypes[[k]][w + 1]
Px <- c(qpq(qpq(P16["000"],P16["001"]), qpq(P16["010"],P16["011"])),
        qpq(qpq(P16["100"],P16["101"]), qpq(P16["110"],P16["111"])))
eq <- list(); rhs <- c()
for (x in 0:1) for (w in 0:1) for (y in 0:1) {
  a <- as.numeric(with(grid, x == get("x", envir = environment()) & mapply(fW, rW, x) == w & mapply(fY, rY, w) == y))
  a <- as.numeric(grid$x == x & mapply(fW, grid$rW, grid$x) == w & mapply(fY, grid$rY, mapply(fW, grid$rW, grid$x)) == y)
  eq[[length(eq) + 1]] <- as.character(a); rhs <- c(rhs, P16[paste0(x, w, y)])
}
## (25): sum_rW q(x,rW,rY) - P(X=x) * sum_{x',rW} q(x',rW,rY) = 0
for (x in 0:1) for (ry in 1:4) {
  a <- character(nq)
  for (j in seq_len(nq)) {
    v <- "0"
    if (grid$rY[j] == ry) { v <- qneg(Px[x + 1]); if (grid$x[j] == x) v <- qpq(v, "1") }
    a[j] <- v
  }
  eq[[length(eq) + 1]] <- a; rhs <- c(rhs, "0")
}
E <- do.call(rbind, eq)
## H-rep rows: [type, b, -A]  (type 1 = equality, 0 = inequality b - A x >= 0)
hr <- rbind(cbind("1", rhs, qneg(E)),
            cbind("0", "0", diag_q <- t(sapply(seq_len(nq), function(j) { v <- rep("0", nq); v[j] <- "1"; v }))))
hr <- rbind(hr, c("1", "1", rep("-1", nq)))   # sum q = 1
solve <- function(obj, minimize) { r <- lpcdd(hr, as.character(obj), minimize = minimize); r$optimal.value }
pns <- as.numeric(mapply(function(w, y) fY(y, fW(w, 1)) == 1 & fY(y, fW(w, 0)) == 0, grid$rW, grid$rY))
py1 <- as.numeric(mapply(function(w, y) fY(y, fW(w, 1)) == 1, grid$rW, grid$rY))
cat("Pair chain, two hyperedges (LP with constraint 25):\n")
cat("  PNS     in [", solve(pns, TRUE), ",", solve(pns, FALSE), "]   Bellot: [0, 3/5]\n")
cat("  P(Y1=1) in [", solve(py1, TRUE), ",", solve(py1, FALSE), "]   Bellot: [0.35, 0.85]\n")

## ---- (2) Same graph, one hyperedge {X,W,Y}: causaloptim 1.1.0 ----
evalb <- function(g, eff, pv) {
  obj <- analyze_graph(g, constraints = NULL, effectt = eff)
  b <- optimize_effect_2(obj)
  f <- interpret_bounds(b$bounds, obj$parameters)
  do.call(f, as.list(pv[obj$parameters]))
}
g1 <- graph_from_literal(X -+ W, W -+ Y, Ur -+ X, Ur -+ W, Ur -+ Y) |> initialize_graph()
obj <- analyze_graph(g1, constraints = NULL, effectt = "p{Y(X = 1) = 1}")
cat("causaloptim parameter names:", obj$parameters, "\n")
## causaloptim names p{X}{W}{Y}_ for an all-right-side graph; build from P16
pv <- setNames(as.numeric(sapply(P16, function(s) eval(parse(text = s)))), paste0("p", names(P16), "_"))
cat("One hyperedge (causaloptim):\n")
print(evalb(g1, "p{Y(X = 1) = 1; Y(X = 0) = 0}", pv)); cat("  Bellot: [0, 0.65]\n")
print(evalb(g1, "p{Y(X = 1) = 1}", pv)); cat("  Bellot: [0.35, 0.85]\n")

## ---- (3) Mediated chain X->W->Y with only X<->W: causaloptim must relax to one hyperedge ----
Pxw <- matrix(c(0.25, 0.25, 0.15, 0.35), 2, byrow = TRUE); pyw <- c(0.4, 0.6)
pv3 <- c(); for (x in 0:1) for (w in 0:1) for (y in 0:1)
  pv3[paste0("p", x, w, y, "_")] <- Pxw[x + 1, w + 1] * ifelse(y == 1, pyw[w + 1], 1 - pyw[w + 1])
cat("Mediated chain, causaloptim relaxation (one hyperedge), ATE:\n")
print(evalb(g1, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}", pv3)); cat("  Bellot: relaxed [-0.48, 0.52]; sharp with Y pinned [-0.08, 0.12]\n")
## pinned version by hand: ATE = (k1 - k0) * ATE_{X->W}, ATE_{X->W} has Manski bounds on the X<->W bow
k <- pyw; p11 <- Pxw[2, 2]; p01 <- Pxw[1, 2]; pX1 <- sum(Pxw[2, ]); pX0 <- sum(Pxw[1, ])
L_W <- p11 - p01 - pX1 + Pxw[2, 2] * 0 ; L_W <- p11 - (p01 + pX1)
U_W <- (p11 + pX0) - p01
cat("Pinned (by hand):", sort((k[2] - k[1]) * c(L_W, U_W)), "\n")
