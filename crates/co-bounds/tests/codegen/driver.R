# Driver for the generated R code (crates/co-bounds/tests/export.rs).
# Usage: Rscript driver.R DIR CASE...
# For each CASE: source DIR/CASE.R, read DIR/CASE.csv (one column per observable), call the
# data-frame wrapper CASE(df) and write DIR/CASE.R.out (lower,upper,valid per row). The
# named-argument entry points CASE_lower/CASE_upper are checked against the wrapper.
args <- commandArgs(trailingOnly = TRUE)
dir <- args[1]
for (case in args[-1]) {
  source(file.path(dir, paste0(case, ".R")))
  df <- read.csv(file.path(dir, paste0(case, ".csv")), check.names = FALSE)
  res <- get(case)(df)
  lo <- do.call(get(paste0(case, "_lower")), as.list(df))
  up <- do.call(get(paste0(case, "_upper")), as.list(df))
  stopifnot(identical(lo, res$lower), identical(up, res$upper), nrow(res) == nrow(df))
  # named arguments in a different order, single row
  one <- rev(as.list(df[1, , drop = FALSE]))
  stopifnot(identical(do.call(get(case), c(list(NULL), one))$lower, res$lower[1]))
  writeLines(sprintf("%.17g,%.17g,%d", res$lower, res$upper, as.integer(res$valid)),
             file.path(dir, paste0(case, ".R.out")))
}
