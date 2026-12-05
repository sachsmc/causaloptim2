# interventional_direct (D4 evidence, step 2 of 3): bounds from the 1.x c0 vs bounds from the corrected alpha
# (same 1.x R), checked against the true effect in 20,000 random models of the DAG (q ~ Dirichlet, p = R q).
# Needs $IDIR_RDS from idir1.R.
suppressPackageStartupMessages({library(causaloptim); library(rcdd)})
IDIR_RDS <- Sys.getenv("IDIR_RDS", file.path(Sys.getenv("TMPDIR", "/tmp"), "idir.rds"))
d <- readRDS(IDIR_RDS)
obj <- d$obj; alpha <- d$alpha
b1x <- optimize_effect_2(obj)
obj2 <- obj; obj2$c0 <- matrix(as.integer(alpha), ncol = 1)
bok <- optimize_effect_2(obj2)
cat("1.x  lower:", b1x$bounds["lower"], "\n1.x  upper:", b1x$bounds["upper"], "\n")
cat("corr lower:", bok$bounds["lower"], "\ncorr upper:", bok$bounds["upper"], "\n\n")
R <- obj$R; pars <- obj$parameters
cat("dim R:", dim(R), " n params:", length(pars), "\n")
stopifnot(ncol(R) == length(alpha))
set.seed(20261205)
N <- 20000; nq <- ncol(R)
res <- t(replicate(N, {
  conc <- sample(c(0.1, 0.5, 1, 5), 1)
  q <- rgamma(nq, conc); q <- q / sum(q)
  p <- as.vector(R %*% q); p <- p[(length(p) - length(pars) + 1):length(p)]
  args <- as.list(p); names(args) <- pars
  c(truth = sum(alpha * q), q1x = sum(obj$c0[, 1] * q),
    lo1x = do.call(b1x$bounds_function, args)[1, 1], up1x = do.call(b1x$bounds_function, args)[1, 2],
    loOK = do.call(bok$bounds_function, args)[1, 1], upOK = do.call(bok$bounds_function, args)[1, 2])
}))
res <- as.data.frame(res)
tol <- 1e-9
cat("models sampled:", N, "\n")
cat("correct bounds contain truth in all:", all(res$truth >= res$loOK - tol & res$truth <= res$upOK + tol), "\n")
cat("1.x lower == correct lower (max |diff|):", max(abs(res$lo1x - res$loOK)), "\n")
cat("1.x upper - correct upper: min", min(res$up1x - res$upOK), " max", max(res$up1x - res$upOK), "\n")
v <- res$truth > res$up1x + tol
cat("truth ABOVE 1.x upper bound (1.x invalid):", sum(v), "of", N, sprintf("(%.1f%%)", 100 * mean(v)), "\n")
if (any(v)) cat("  worst excess of truth over 1.x upper:", max(res$truth - res$up1x), "\n")
w <- which.max(res$truth - res$up1x)
print(round(res[w, ], 4))
cat("\nwidth: 1.x mean", mean(res$up1x - res$lo1x), " correct mean", mean(res$upOK - res$loOK), "\n")
