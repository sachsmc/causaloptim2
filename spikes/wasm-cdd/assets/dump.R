# Dump the dual H-representations of the "IV ternary Z and X" baseline case
# (bench/r-baseline/bench2.R) in cdd .ine format, and rcdd's V-representation
# of each, so the spike's cddlib/lrslib builds can be checked against rcdd.
#
# Usage (from spikes/wasm-cdd):  Rscript assets/dump.R
#
# Writes, for opt in {min, max}:
#   assets/ivtern_<opt>.ine      dual H-rep exactly as causaloptim:::opt_effect builds it
#   assets/ivtern_<opt>.rcdd.ext rcdd::scdd output in cdd .ext format (exact rationals)
#   assets/ivtern_<opt>.rcdd.txt canonical sorted list of generators (see canon below)
#   assets/rcdd_timing.txt       rcdd::scdd wall time per H-rep (median of 3)
suppressPackageStartupMessages({library(causaloptim); library(igraph); library(rcdd)})

args <- commandArgs(trailingOnly = FALSE)
here <- dirname(normalizePath(sub("^--file=", "", args[grep("^--file=", args)])))

g <- graph_from_literal(Z -+ X, X -+ Y, Ul -+ Z, Ur -+ X, Ur -+ Y) |> initialize_graph()
V(g)$nvals[V(g)$name %in% c("Z", "X")] <- 3
obj <- analyze_graph(g, constraints = NULL, effectt = "p{Y(X = 2) = 1} - p{Y(X = 0) = 1}")
cat("|q| =", length(obj$variables), " |p| =", length(obj$parameters), "\n")

# Copy of the H-rep construction in causaloptim:::opt_effect (R/process-optimizer.R).
dual_hrep <- function(opt, obj) {
  c0 <- obj$c0; n <- nrow(c0); A_e <- obj$R; m_e <- nrow(A_e)
  A_l <- obj$iqR; if (is.null(A_l)) A_l <- matrix(0, 0, n)
  b_l <- obj$iqb; if (is.null(b_l)) b_l <- matrix(0, 0, 1)
  m_l <- nrow(A_l)
  a1 <- rbind(cbind(t(A_l), t(A_e)), cbind(diag(1, m_l, m_l), matrix(0, m_l, m_e)))
  b1 <- rbind(c0, matrix(0, m_l, 1))
  if (opt == "max") { a1 <- -a1; b1 <- -b1 }
  makeH(a1 = d2q(a1), b1 = d2q(b1))
}

# rcdd matrices are cdd matrices with two leading columns: [linearity flag, rest of cdd row].
write_cdd <- function(m, file, kind, name) {
  lin <- which(m[, 1] == "1")
  body <- m[, -1, drop = FALSE]
  out <- c(name, paste0(kind, "-representation"))
  if (length(lin)) out <- c(out, paste("linearity", length(lin), paste(lin, collapse = " ")))
  out <- c(out, "begin", sprintf("%d %d rational", nrow(body), ncol(body)),
           apply(body, 1, paste, collapse = " "), "end")
  writeLines(out, file)
}

# Canonical generator list: one line per generator, "V"/"R"/"L" tag then exact
# rationals in lowest terms. Rays are scaled so the first nonzero entry has |x| = 1.
# Lines are only meaningful as a span, so the comparison script treats them separately.
canon <- function(vrep) {
  rows <- character(0)
  for (i in seq_len(nrow(vrep))) {
    lin <- vrep[i, 1] == "1"; isv <- vrep[i, 2] == "1"; x <- vrep[i, -(1:2)]
    tag <- if (lin) "L" else if (isv) "V" else "R"
    if (tag != "V") {
      nz <- which(qsign(x) != "0")[1]
      x <- qdq(x, rep(qabs(x[nz]), length(x)))
    }
    rows <- c(rows, paste(tag, paste(x, collapse = " ")))
  }
  sort(rows, method = "radix")
}

timing <- character(0)
for (opt in c("min", "max")) {
  h <- dual_hrep(opt, obj)
  write_cdd(h, file.path(here, sprintf("ivtern_%s.ine", opt)), "H", sprintf("ivtern_%s", opt))
  ts <- numeric(3)
  for (k in 1:3) ts[k] <- system.time(v <- scdd(h))["elapsed"]
  vo <- v$output
  write_cdd(vo, file.path(here, sprintf("ivtern_%s.rcdd.ext", opt)), "V", sprintf("ivtern_%s rcdd", opt))
  cv <- canon(vo)
  writeLines(cv, file.path(here, sprintf("ivtern_%s.rcdd.txt", opt)))
  cat(sprintf("%s: H %d x %d; output %d rows (%d vertices, %d rays, %d lines); scdd median %.3fs\n",
              opt, nrow(h), ncol(h) - 2, nrow(vo), sum(startsWith(cv, "V")),
              sum(startsWith(cv, "R")), sum(startsWith(cv, "L")), median(ts)))
  timing <- c(timing, sprintf("%s %.4f", opt, median(ts)))
}
writeLines(c(paste("# rcdd", packageVersion("rcdd"), "scdd() median wall seconds of 3"), timing),
           file.path(here, "rcdd_timing.txt"))
