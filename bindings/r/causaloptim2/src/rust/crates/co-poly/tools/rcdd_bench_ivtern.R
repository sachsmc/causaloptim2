#!/usr/bin/env Rscript
# rcdd side of the IV-ternary H->V benchmark (card E3); pairs with
#   cargo run --release -p co-poly --example bench_ivtern [-- REPS]
# Usage (from the repository root):  Rscript crates/co-poly/tools/rcdd_bench_ivtern.R [REPS]
# Times rcdd::scdd() on tests/data/ivtern_{min,max}.ine: one untimed warm-up, then the median
# of REPS (default 7) elapsed times. Reading the file is not timed.
suppressPackageStartupMessages(library(rcdd))
args <- commandArgs(trailingOnly = FALSE)
here <- dirname(normalizePath(sub("^--file=", "", args[grep("^--file=", args)])))
reps <- as.integer(commandArgs(trailingOnly = TRUE)[1])
if (is.na(reps)) reps <- 7L
data <- file.path(here, "..", "tests", "data")

read_ine <- function(path) {
  l <- trimws(readLines(path))
  lin <- integer(0)
  ll <- grep("^linearity", l, value = TRUE)
  if (length(ll)) lin <- as.integer(strsplit(ll, "[[:space:]]+")[[1]][-(1:2)])
  b <- which(l == "begin")
  e <- which(l == "end")
  size <- strsplit(l[b + 1], "[[:space:]]+")[[1]]
  body <- do.call(rbind, strsplit(l[(b + 2):(e - 1)], "[[:space:]]+"))
  stopifnot(nrow(body) == as.integer(size[1]), ncol(body) == as.integer(size[2]))
  flag <- rep("0", nrow(body)); flag[lin] <- "1"
  m <- cbind(flag, body)
  dimnames(m) <- NULL
  m
}

cat(sprintf("rcdd %s, %s, %d runs per side\n", packageVersion("rcdd"), R.version.string, reps))
for (side in c("min", "max")) {
  h <- read_ine(file.path(data, sprintf("ivtern_%s.ine", side)))
  v <- scdd(h)
  ts <- vapply(seq_len(reps), function(i) system.time(scdd(h))[["elapsed"]], numeric(1))
  cat(sprintf("ivtern_%s: H %dx%d -> %d generators; median %.3f s (min %.3f, max %.3f)\n",
              side, nrow(h), ncol(h) - 2, nrow(v$output), median(ts), min(ts), max(ts)))
}
