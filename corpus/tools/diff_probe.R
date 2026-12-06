#!/usr/bin/env Rscript
# Inspect the stock 1.x objective or error call stack without enumerating its dual.
# Usage: Rscript corpus/tools/diff_probe.R corpus/cases/diff-253.cobound
# Uses the same graph translation as diff_driver.R, but never modifies 1.x checks.
src <- readLines('corpus/tools/diff_driver.R')
i <- grep('^file_arg <- ', src)
stopifnot(length(i) == 1L)
src[i] <- sprintf('file_arg <- %s', deparse(normalizePath('corpus/tools/diff_driver.R')))
end <- grep('^for \\(f in files\\)', src)
stopifnot(length(end) == 1L)
eval(parse(text = src[seq_len(end - 1L)]), envir = .GlobalEnv)
stopifnot(length(files) == 1L)
doc <- fromJSON(files[1], simplifyVector = FALSE)
sides <- list(left = unlist(doc$sides$left), right = unlist(doc$sides$right))
g <- graph_of(doc, sides)
assign('DIFF_G', g, envir = .GlobalEnv)
assign('DIFF_ARGS', default_model_args(g), envir = .GlobalEnv)
cons <- unlist(doc$constraints)
cs <- list(id = 'probe', title = 'probe', source = 'probe', graph = 'DIFF_G', effect = doc$query,
           constraints = if (length(cons)) cons else NULL, prob_form = DIFF_ARGS$prob.form,
           p_vals = 'DIFF_ARGS$p.vals')
cat('CREATING MODEL\n'); flush.console()
cm <- make_cm(cs, g)
cat('CREATING LP\n'); flush.console()
lp <- tryCatch(withCallingHandlers(create_linearcausalproblem(cm, doc$query), error = function(e) {
  cat('CALL STACK\n'); print(sys.calls()); cat('MESSAGE', conditionMessage(e), '\n'); flush.console()
}), error = function(e) e)
if (!inherits(lp, 'error')) {
  cat('C0:', length(lp$c0), 'nonzero', sum(lp$c0 != 0), 'values', paste(sort(unique(lp$c0)), collapse = ','), '\n')
  cat('OBJECTIVE:', lp$objective, '\n'); flush.console()
}
