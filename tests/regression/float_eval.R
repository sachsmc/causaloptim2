suppressPackageStartupMessages(library(causaloptim2))
for (spec in c("X -> Y; X <-> Y", "Z -> X -> Y; X <-> Y")) {
  m <- model(spec, query = "ATE(X -> Y)")
  b <- solve(m)
  d <- sample_distribution(m, 50)
  ev <- evaluate(b, probs = d)
  pv <- attr(ev, "probability_violations")
  cat(spec, "R: draws with probability_violations", sum(lengths(pv) > 0), "/ 50; valid", sum(ev$valid), "\n")
  cat("  example:", pv[[1]][1], "\n")
  ev2 <- evaluate(b, probs = setNames(rep(1/4, length(observables(b))), observables(b)))
  cat("  uniform 1/4 doubles: valid", ev2$valid, "\n")
}
