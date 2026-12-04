# Run causaloptim 1.1.0 on a model and print its bounds in the bound-result
# term structure (spec/bound-result.schema.json), as JSON on stdout.
#
# Usage: Rscript spec/tools/causaloptim1x_result.R <case>
#   case = balke_pearl | iv_med_explicit | med_xleft_explicit |
#          iv_med_implicit | med_xleft_implicit
#
# Used by spec/tools/check_balke_pearl.py (to check the hand-written example
# spec/examples/balke-pearl.bound.json against 1.1.0) and to produce the
# evidence quoted in spec/path-completion.md. Read-only use of causaloptim.

suppressPackageStartupMessages({
  library(causaloptim)
  library(igraph)
  library(jsonlite)
})

args <- commandArgs(trailingOnly = TRUE)
case <- if (length(args) >= 1) args[[1]] else "balke_pearl"

cases <- list(
  balke_pearl = list(
    graph = graph_from_literal(Z -+ X, X -+ Y, Ul -+ Z, Ur -+ X, Ur -+ Y),
    effect = "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}"),
  iv_med_explicit = list(
    graph = graph_from_literal(Z -+ X, X -+ M, M -+ Y, X -+ Y, Ul -+ Z,
                               Ur -+ X, Ur -+ M, Ur -+ Y),
    effect = "p{Y(M(X = 1), X = 1) = 1}"),
  iv_med_implicit = list(
    graph = graph_from_literal(Z -+ X, X -+ M, M -+ Y, X -+ Y, Ul -+ Z,
                               Ur -+ X, Ur -+ M, Ur -+ Y),
    effect = "p{Y(X = 1) = 1}"),
  med_xleft_explicit = list(
    graph = graph_from_literal(X -+ M, M -+ Y, X -+ Y, Ur -+ M, Ur -+ Y),
    effect = "p{Y(M(X = 1), X = 1) = 1}"),
  med_xleft_implicit = list(
    graph = graph_from_literal(X -+ M, M -+ Y, X -+ Y, Ur -+ M, Ur -+ Y),
    effect = "p{Y(X = 1) = 1}")
)
if (!case %in% names(cases)) stop("unknown case: ", case)
cs <- cases[[case]]
g <- initialize_graph(cs$graph)

res <- tryCatch({
  obj <- analyze_graph(g, constraints = NULL, effectt = cs$effect)
  bnd <- optimize_effect_2(obj)
  list(ok = TRUE, obj = obj, bnd = bnd)
}, error = function(e) list(ok = FALSE, error = conditionMessage(e)))

if (!res$ok) {
  cat(toJSON(list(case = case, effect = cs$effect, error = res$error),
             auto_unbox = TRUE, pretty = TRUE), "\n")
  quit(status = 0)
}

params <- res$obj$parameters
rightvars <- attr(params, "rightvars")
condvars <- attr(params, "condvars")

# 1.x parameter name -> canonical observable symbol (spec/observable-naming.md):
# p<right levels>_<cond levels>; single-digit levels only (binary/ternary here).
symbol_of <- function(pn) {
  parts <- strsplit(sub("^p", "", pn), "_", fixed = TRUE)[[1]]
  rl <- strsplit(parts[1], "")[[1]]
  cl <- if (length(parts) > 1 && nchar(parts[2]) > 0) strsplit(parts[2], "")[[1]] else character(0)
  ev <- setNames(as.integer(rl), rightvars)
  gv <- setNames(as.integer(cl), condvars)
  ev <- ev[order(names(ev))]
  gv <- gv[order(names(gv))]
  item <- function(v) paste0(names(v), "_", v, collapse = "_")
  sym <- paste0("p_", item(ev))
  if (length(gv) > 0) sym <- paste0(sym, "__", item(gv))
  disp <- paste0("p[", paste0(names(ev), "=", ev, collapse = ","),
                 if (length(gv) > 0) paste0("|", paste0(names(gv), "=", gv, collapse = ",")) else "",
                 "]")
  list(symbol = sym, display = disp, event = as.list(ev), given = as.list(gv), name1x = pn)
}
obs <- lapply(params, symbol_of)
lookup <- setNames(vapply(obs, `[[`, "", "symbol"), params)

# Parse a 1.x affine term string such as "-1 + p00_0 - 2p10_1".
parse_term <- function(s) {
  s <- gsub("\\s+", "", s)
  toks <- regmatches(s, gregexpr("[+-]?[^+-]+", s))[[1]]
  const <- 0
  coefs <- list()
  for (t in toks) {
    sgn <- if (startsWith(t, "-")) -1 else 1
    t <- sub("^[+-]", "", t)
    m <- regmatches(t, regexec("^([0-9]*)(p[0-9_]+)?$", t))[[1]]
    if (length(m) == 0) stop("cannot parse term token: ", t)
    num <- if (nchar(m[2]) > 0) as.integer(m[2]) else 1L
    if (nchar(m[3]) == 0) {
      const <- const + sgn * num
    } else {
      key <- lookup[[m[3]]]
      coefs[[key]] <- (if (is.null(coefs[[key]])) 0 else coefs[[key]]) + sgn * num
    }
  }
  coefs <- coefs[vapply(coefs, function(v) v != 0, TRUE)]
  coefs <- coefs[order(names(coefs))]
  list(constant = as.character(const),
       coefficients = lapply(coefs, as.character))
}

lower <- lapply(trimws(res$bnd$expressions$lower), parse_term)
upper <- lapply(trimws(res$bnd$expressions$upper), parse_term)

oc <- res$obj$causal_model$observable_constraints
obs_constraints <- list()
if (length(oc$character) > 0) {
  a <- oc$numeric$a; b <- oc$numeric$b; l <- oc$numeric$l
  keep_text <- oc$character
  # Re-derive the kept rows: 1.x drops standard probabilistic rows from the
  # character form; we keep exactly the rows that have a character rendering.
  for (txt in keep_text) {
    obs_constraints[[length(obs_constraints) + 1]] <- txt
  }
}

out <- list(
  case = case,
  effect = cs$effect,
  rightvars = rightvars,
  condvars = condvars,
  parameters_1x = unname(as.character(params)),
  observables = setNames(lapply(obs, function(o) list(display = o$display, event = o$event,
                                                      given = if (length(o$given)) o$given else setNames(list(), character(0)),
                                                      name1x = o$name1x)),
                         unname(lookup)),
  lower = list(kind = "max", terms = lower),
  upper = list(kind = "min", terms = upper),
  observable_constraints_1x = obs_constraints,
  observable_constraints_numeric = if (length(oc$character) > 0)
    list(a = oc$numeric$a, b = oc$numeric$b, l = oc$numeric$l) else NULL,
  causaloptim_version = as.character(packageVersion("causaloptim"))
)
cat(toJSON(out, auto_unbox = TRUE, pretty = TRUE, null = "null"), "\n")
