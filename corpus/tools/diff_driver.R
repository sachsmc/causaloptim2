#!/usr/bin/env Rscript
# corpus/tools/diff_driver.R -- causaloptim 1.1.0 reference data for generated problems (card E6).
#
# For each .cobound file (e.g. from `causaloptim2 gen`), builds the 1.x model (igraph with leftside/latent/nvals and
# edge.monotone from the file; Ul/Ur latent nodes on each side, since 1.x always merges the confounding within a side),
# runs create_causalmodel + create_linearcausalproblem + optimize_effect_2 once under a time limit, and then runs the F3
# extractor (corpus/tools/extract.R, process_case, unchanged) to write
#   <out-dir>/<id>.expected.json     exactly the corpus format (corpus/README.md); `expected_error` when 1.x rejects
#                                    the query
#   <out-dir>/<id>.1x.json           status sidecar: ok | rejected | model_error | timeout | driver_error, the 1.x
#                                    message, and the 1.x pipeline timings
# <id> is the file stem. The .cobound must have explicit `sides`, or the causaloptim2 binary must be available
# (`--cli=PATH`, default target/release/causaloptim2) to report the automatic sides (`causaloptim2 check`).
#
# Usage:  Rscript corpus/tools/diff_driver.R [--out-dir=DIR] [--timeout=60] [--query=STRING] [--id=ID]
#                                           [--seed-id=ID] [--cli=PATH] [--relax-checks] file.cobound [...]
#   --out-dir   default: the directory of each input file
#   --timeout   seconds for the 1.x pipeline (create_causalmodel + create_linearcausalproblem + optimize_effect_2);
#               slower problems get status `timeout` and no expected.json
#   --query     replace the query (one input file only), e.g. the parent-normal form for triage
#   --id        output stem (one input file only)
#   --seed-id   seed the 20 sample points as for this id (default: the output id); the points depend only on the
#               model, so a re-run with another query on the same model can share them
# Deterministic: a second run writes byte-identical expected.json files.

suppressPackageStartupMessages({ library(causaloptim); library(igraph); library(rcdd); library(jsonlite) })

file_arg <- sub("^--file=", "", grep("^--file=", commandArgs(FALSE), value = TRUE)[1])
TOOLS_DD <- normalizePath(dirname(file_arg))
ROOT_DD <- normalizePath(file.path(TOOLS_DD, "..", ".."))

args <- commandArgs(trailingOnly = TRUE)
opt <- function(name, default = NULL) {
  v <- grep(paste0("^--", name, "="), args, value = TRUE)
  if (length(v)) sub(paste0("^--", name, "="), "", v[1]) else default
}
files <- args[!grepl("^--", args)]
if (!length(files)) stop("usage: diff_driver.R [options] file.cobound ...")
TIMEOUT <- as.numeric(opt("timeout", "60"))
OUT_OPT <- opt("out-dir")
QUERY_OPT <- opt("query")
ID_OPT <- opt("id")
SEED_ID_OPT <- opt("seed-id")
CLI <- opt("cli", file.path(ROOT_DD, "target", "release", "causaloptim2"))
RELAX <- "--relax-checks" %in% args
if ((!is.null(QUERY_OPT) || !is.null(ID_OPT)) && length(files) != 1L) stop("--query and --id need exactly one file")

# --relax-checks (triage only): run 1.x without its two graph-specific query checks in create_linearcausalproblem,
# "Cannot intervene on V because it has children on the leftside" and the Condition 6 path check (which crashes with
# "invalid argument type" when a left-side variable has no directed path to the query variables, `!NULL`). The rest of
# 1.x (the OnlyR/linearity check, R, c0, the dual and its vertices) is unchanged. causaloptim2 subsumes both checks
# in the exact OnlyR test (spec/query-language.md §3), so the relaxed 1.x answer is the reference for those queries.
if (RELAX) {
  clp_src <- deparse(causaloptim::create_linearcausalproblem)
  i1 <- grep("if (any(any.children.onleft) == TRUE) {", clp_src, fixed = TRUE)
  i2 <- grep("if (any(!chkpaths)) {", clp_src, fixed = TRUE)
  stopifnot(length(i1) == 1L, length(i2) == 1L)
  clp_src[i1] <- sub("any(any.children.onleft) == TRUE", "FALSE", clp_src[i1], fixed = TRUE)
  clp_src[i2] <- sub("any(!chkpaths)", "FALSE", clp_src[i2], fixed = TRUE)
  relaxed_clp <- eval(parse(text = clp_src))
  environment(relaxed_clp) <- asNamespace("causaloptim")
  assign("create_linearcausalproblem", relaxed_clp, envir = globalenv())
}

# Load extract.R's definitions without running its main() (as corpus/tools/extract_fixtures.R does), with the seed
# taken from cs$seed_id when given.
src <- readLines(file.path(TOOLS_DD, "extract.R"))
src <- sub("^file_arg <- .*$", sprintf("file_arg <- %s", deparse(file.path(TOOLS_DD, "extract.R"))), src)
stopifnot(grepl("main()", src[length(src)], fixed = TRUE))   # last line is the (X3-guarded) main() call
src <- src[-length(src)]
seed_line <- grep("seed <- as.integer\\(\\(sum\\(utf8ToInt\\(id\\)", src)
stopifnot(length(seed_line) == 1L)
src[seed_line] <- gsub("utf8ToInt(id)", "utf8ToInt(seed_id)", src[seed_line], fixed = TRUE)
src[seed_line] <- paste0("  seed_id <- if (is.null(cs$seed_id)) id else cs$seed_id; ", src[seed_line])
eval(parse(text = src), envir = globalenv())
TMP_OUT <- file.path(tempdir(), "diff_driver")
dir.create(TMP_OUT, showWarnings = FALSE, recursive = TRUE)
OUTDIR <- TMP_OUT   # process_case writes <id>.cobound and <id>.expected.json here; only the latter is kept

auto_sides <- function(file) {
  if (!file.exists(CLI)) stop("no `sides` in ", file, " and no causaloptim2 binary at ", CLI)
  out <- suppressWarnings(system2(CLI, c("check", shQuote(file), "--format", "json"), stdout = TRUE, stderr = FALSE))
  rep <- fromJSON(paste(out, collapse = "\n"), simplifyVector = FALSE)
  if (!isTRUE(rep$ok)) stop("causaloptim2 check rejects ", file)
  list(left = unlist(rep$sides$left), right = unlist(rep$sides$right))
}

# The 1.x graph of a .cobound document: observed variables in file order, then Ul (if the left side is not empty)
# and Ur; Ul -> every left variable, Ur -> every right variable (1.x imposes worst-case confounding within each side,
# so the drawn latent sets do not change the 1.x model); edge.monotone from monotone_edges.
graph_of <- function(doc, sides) {
  nm <- vapply(doc$variables, function(v) v$name, "")
  lev <- vapply(doc$variables, function(v) as.integer(v$levels), 1L)
  left <- nm %in% sides$left
  stopifnot(all(xor(left, nm %in% sides$right)))
  vtx <- data.frame(name = nm, leftside = as.numeric(left), latent = 0, nvals = lev, stringsAsFactors = FALSE)
  from <- vapply(doc$edges, function(e) e$from, ""); to <- vapply(doc$edges, function(e) e$to, "")
  mono <- vapply(seq_along(from), function(i) any(vapply(doc$monotone_edges, function(m) m$from == from[i] && m$to == to[i], TRUE)), TRUE)
  if (length(doc$monotone_edges) && sum(mono) != length(doc$monotone_edges)) stop("a monotone edge is not an edge")
  if (any(left)) {
    vtx <- rbind(vtx, data.frame(name = "Ul", leftside = 1, latent = 1, nvals = 2))
    from <- c(from, rep("Ul", sum(left))); to <- c(to, nm[left]); mono <- c(mono, rep(FALSE, sum(left)))
  }
  vtx <- rbind(vtx, data.frame(name = "Ur", leftside = 0, latent = 1, nvals = 2))
  from <- c(from, rep("Ur", sum(!left))); to <- c(to, nm[!left]); mono <- c(mono, rep(FALSE, sum(!left)))
  ed <- data.frame(from = from, to = to, rlconnect = 0, edge.monotone = as.numeric(mono), stringsAsFactors = FALSE)
  graph_from_data_frame(ed, directed = TRUE, vertices = vtx)
}

elapsed <- function() proc.time()[["elapsed"]]

run_one <- function(file) {
  file <- normalizePath(file)
  id <- if (!is.null(ID_OPT)) ID_OPT else sub("\\.cobound$", "", basename(file))
  outdir <- if (is.null(OUT_OPT)) dirname(file) else OUT_OPT
  dir.create(outdir, showWarnings = FALSE, recursive = TRUE)
  side <- list(id = id, file = file, query = NULL, status = NULL, message = NULL, times = NULL)
  if (RELAX) side$relaxed_checks <- TRUE
  write_side <- function() write_json_file(side, file.path(outdir, paste0(id, ".1x.json")))
  doc <- fromJSON(file, simplifyVector = FALSE)
  if (!is.null(doc$observation) && !identical(doc$observation$regime, "joint")) {
    side$status <- "unsupported"; side$message <- "observation regimes are not driven"; write_side(); return(side$status)
  }
  query <- if (!is.null(QUERY_OPT)) QUERY_OPT else doc$query
  side$query <- query
  sides <- if (!is.null(doc$sides)) list(left = unlist(doc$sides$left), right = unlist(doc$sides$right)) else auto_sides(file)
  g <- graph_of(doc, sides)
  assign("DIFF_G", g, envir = globalenv())
  assign("DIFF_ARGS", default_model_args(g), envir = globalenv())
  cons <- unlist(doc$constraints)
  cs <- list(id = id, title = doc$metadata$title %||% id, source = paste0("co-gen: ", basename(file)),
             graph = "DIFF_G", effect = query, constraints = if (length(cons)) cons else NULL,
             prob_form = DIFF_ARGS$prob.form, p_vals = "DIFF_ARGS$p.vals")
  if (!is.null(SEED_ID_OPT)) cs$seed_id <- SEED_ID_OPT

  # 1.x pipeline once, timed, under the time limit
  t <- list(); stage <- "create_causalmodel"
  t0 <- elapsed()
  setTimeLimit(elapsed = TIMEOUT, transient = TRUE)
  res <- tryCatch({
    cm <- make_cm(cs, g); t$create_causalmodel_s <- elapsed() - t0
    stage <- "create_linearcausalproblem"; t1 <- elapsed()
    lp <- tryCatch(create_linearcausalproblem(cm, query), error = function(e) e)
    t$create_linearcausalproblem_s <- elapsed() - t1
    if (inherits(lp, "error")) list(status = "rejected", message = conditionMessage(lp)) else {
      stage <- "optimize_effect_2"; t2 <- elapsed()
      b <- optimize_effect_2(lp); t$optimize_effect_2_s <- elapsed() - t2
      if (!length(b$expressions$lower) || !length(b$expressions$upper))
        list(status = "empty_bounds", message = sprintf("optimize_effect_2 returns %d lower and %d upper terms (scdd gives no vertex)",
                                                        length(b$expressions$lower), length(b$expressions$upper)))
      else list(status = "ok", message = NULL)
    }
  }, error = function(e) list(status = if (grepl("time limit|elapsed time", conditionMessage(e))) "timeout" else "model_error",
                              message = paste0(stage, ": ", conditionMessage(e))))
  setTimeLimit(elapsed = Inf)
  t$total_s <- elapsed() - t0
  if (t$total_s > TIMEOUT && res$status != "timeout") res <- list(status = "timeout", message = sprintf("%.1f s", t$total_s))
  side$times <- lapply(t, function(x) signif(x, 4))
  side$status <- res$status; side$message <- res$message
  if (!res$status %in% c("ok", "rejected", "empty_bounds")) { write_side(); return(side$status) }

  if (res$status == "rejected") {
    cs$expect <- "error"; cs$error_stage <- "create_linearcausalproblem"
    cs$error_note <- "1.x rejects the query (differential run, card E6)."
  }
  if (res$status == "empty_bounds") {
    # 1.x accepts the query but optimize_effect_2 has no term to print, so there are no bounds to extract. Record
    # the case like an expected error at stage optimize_effect_2 (the model, constraints and sample points are still
    # extracted): process_case() sees the 1.x message through a failing create_linearcausalproblem wrapper.
    cs$expect <- "error"; cs$error_stage <- "optimize_effect_2"
    cs$error_note <- paste("1.x accepts the query, but optimize_effect_2 returns empty bounds (MAX {} / MIN {}).",
                           "The cause requires separate triage; an identically zero objective is one possibility.")
    msg <- res$message
    assign("create_linearcausalproblem", function(...) stop(msg, call. = FALSE), envir = globalenv())
    on.exit(if (RELAX) assign("create_linearcausalproblem", relaxed_clp, envir = globalenv())
            else rm("create_linearcausalproblem", envir = globalenv()), add = TRUE)
  }
  r <- tryCatch(process_case(cs), error = function(e) e)
  if (inherits(r, "error")) {
    side$status <- "driver_error"; side$message <- conditionMessage(r); write_side(); return(side$status)
  }
  ok <- file.copy(file.path(TMP_OUT, paste0(id, ".expected.json")), file.path(outdir, paste0(id, ".expected.json")),
                  overwrite = TRUE)
  stopifnot(ok)
  unlink(file.path(TMP_OUT, paste0(id, c(".expected.json", ".cobound"))))
  side$n_q <- r$info$n_q; side$n_p <- r$info$n_p
  if (res$status == "ok") side$terms <- list(lower = r$info$terms_lower, upper = r$info$terms_upper)
  write_side()
  side$status
}

for (f in files) {
  st <- tryCatch(run_one(f), error = function(e) {
    id <- if (!is.null(ID_OPT)) ID_OPT else sub("\\.cobound$", "", basename(f))
    outdir <- if (is.null(OUT_OPT)) dirname(f) else OUT_OPT
    write_json_file(list(id = id, file = f, status = "driver_error", message = conditionMessage(e)),
                    file.path(outdir, paste0(id, ".1x.json")))
    "driver_error"
  })
  say("%-12s %s", st, f)
}
