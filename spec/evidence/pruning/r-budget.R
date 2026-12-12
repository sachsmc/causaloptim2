args <- commandArgs(trailingOnly=TRUE)
.libPaths(c(args[1], .libPaths()))
library(causaloptim2)
m <- model("Z -> X -> Y; X <-> Y", query="ATE(X -> Y)")
warnings <- character()
b <- withCallingHandlers(solve(m, prune_budget=0), warning=function(w) {
  warnings <<- c(warnings, conditionMessage(w)); invokeRestart("muffleWarning")
})
plain <- solve(m, prune=FALSE)
stopifnot(identical(b$result$provenance$options$prune, FALSE),
          identical(b$result$provenance$options$prune_skipped_reason, "budget_exceeded"),
          any(grepl("W302", warnings, fixed=TRUE)),
          identical(b$result$lower, plain$result$lower),
          identical(b$result$upper, plain$result$upper))
cat("R budget fallback W302 and both unpruned terms verified\n")
