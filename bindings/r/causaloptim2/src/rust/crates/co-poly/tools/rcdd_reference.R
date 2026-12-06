#!/usr/bin/env Rscript
# Reference outputs from rcdd for co-poly's parity tests (card E3).
#
# Usage (from the repository root):  Rscript crates/co-poly/tools/rcdd_reference.R
# Writes crates/co-poly/tests/data/rcdd_reference.json with, for a few corpus cases:
#   * rcdd::redundant() of the stored min/max dual H-representations;
#   * rcdd::scdd() of the stored scdd output (V -> H);
#   * rcdd::lpcdd() of the primal LP  min/max c0.q  s.t.  R q = (1, p), q >= 0
#     at the first 3 sample points and at every extra point.
# All numbers are exact rational strings.
suppressPackageStartupMessages({
  library(rcdd)
  library(jsonlite)
})
args <- commandArgs(trailingOnly = FALSE)
here <- dirname(normalizePath(sub("^--file=", "", args[grep("^--file=", args)])))
root <- normalizePath(file.path(here, "..", "..", ".."))
cases <- c("iv_ate", "med_nde_mono", "mr_ternary_iv", "two_ivs", "ods_iv")

rows_to_matrix <- function(rows) {
  m <- do.call(rbind, lapply(rows, unlist))
  storage.mode(m) <- "character"
  m
}
mat_rows <- function(m) lapply(seq_len(nrow(m)), function(i) unname(m[i, ]))

primal_hrep <- function(R, p) {
  # variables q (ncol R); equalities (1,p) - R q = 0; q >= 0
  nr <- nrow(R); nq <- ncol(R)
  rhs <- c("1", p)
  eq <- cbind("1", rhs, qneg(R))
  nonneg <- cbind("0", "0", matrix(as.character(diag(nq)), nq, nq))
  out <- rbind(eq, nonneg)
  dimnames(out) <- NULL
  out
}

lp_entry <- function(R, c0, p, minimize) {
  h <- primal_hrep(R, p)
  res <- lpcdd(h, c0, objcon = "0", minimize = minimize)
  out <- list(minimize = minimize, solution_type = res$solution.type)
  for (nm in c("primal.solution", "dual.solution", "optimal.value", "dual.direction",
               "primal.direction")) {
    if (!is.null(res[[nm]])) out[[gsub(".", "_", nm, fixed = TRUE)]] <- unname(res[[nm]])
  }
  out
}

result <- list(
  generator = "crates/co-poly/tools/rcdd_reference.R",
  rcdd = as.character(packageVersion("rcdd")),
  R = R.version.string,
  cases = list()
)
for (cid in cases) {
  d <- fromJSON(file.path(root, "corpus", "cases", paste0(cid, ".expected.json")),
                simplifyVector = FALSE)
  R <- rows_to_matrix(d$R)
  c0 <- unlist(d$c0)
  entry <- list(case = cid)
  for (side in c("min", "max")) {
    h <- rows_to_matrix(d$dual[[side]]$hrep$rows)
    red <- redundant(h)
    v <- scdd(h)$output
    hv <- scdd(v)$output
    entry[[side]] <- list(
      redundant = list(
        output = mat_rows(red$output),
        implied_linearity = as.integer(red$implied.linearity),
        redundant = as.integer(red$redundant),
        new_position = as.integer(red$new.position)
      ),
      v_to_h = list(input = mat_rows(v), output = mat_rows(hv))
    )
  }
  pts <- c(d$sample_points[1:3], d$extra_points)
  entry$lp <- lapply(pts, function(pt) {
    p <- unlist(pt$p)
    list(p = p,
         min = lp_entry(R, c0, p, TRUE),
         max = lp_entry(R, c0, p, FALSE))
  })
  result$cases[[length(result$cases) + 1]] <- entry
}
out <- file.path(root, "crates", "co-poly", "tests", "data", "rcdd_reference.json")
writeLines(toJSON(result, auto_unbox = TRUE, pretty = FALSE, digits = NA), out)
cat("wrote", out, "\n")
