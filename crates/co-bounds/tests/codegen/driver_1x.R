# Interoperability check of the 1.x text style (crates/co-bounds/tests/export.rs): the bound
# strings of `export --format text --style 1x` are turned into an R function by causaloptim
# 1.x `interpret_bounds()` and evaluated on the sample points.
# Usage: Rscript driver_1x.R DIR CASE...
# Reads DIR/CASE.1x.txt (the two bound strings) and DIR/CASE.1x.csv (columns named by the 1.x
# parameter names); writes DIR/CASE.1x.out (lower,upper per row).
suppressPackageStartupMessages(library(causaloptim))
args <- commandArgs(trailingOnly = TRUE)
dir <- args[1]
for (case in args[-1]) {
  txt <- paste(readLines(file.path(dir, paste0(case, ".1x.txt"))), collapse = "\n")
  i <- regexpr("\nMIN \\{", txt)
  bounds <- c(lower = substr(txt, 1, i - 1), upper = substr(txt, i, nchar(txt)))
  df <- read.csv(file.path(dir, paste0(case, ".1x.csv")), check.names = FALSE)
  f <- interpret_bounds(bounds, names(df))
  res <- suppressWarnings(do.call(f, as.list(df)))
  writeLines(sprintf("%.17g,%.17g", res$lower, res$upper),
             file.path(dir, paste0(case, ".1x.out")))
}
