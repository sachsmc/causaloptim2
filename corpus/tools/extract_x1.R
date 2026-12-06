#!/usr/bin/env Rscript
# corpus/tools/extract_x1.R -- reference data for the observation-regime corpus cases (card X1).
#
# causaloptim 1.1.0 has no syntax for marginal tables or experimental arms, but its engine is
# generic in the observation map: optimize_effect_2() bounds  c0' q  subject to  R q = (1, p),
# q >= 0, for whatever rows R has. This script builds the 1.x model of the full joint
# distribution (create_causalmodel + create_linearcausalproblem), replaces the observable rows
# of R by the rows of the observed functionals, built here in R and independently of the Rust
# engine:
#   * a cell of a marginal table = the sum of the joint rows it pools (within one stratum);
#   * a cell p{O(V = v) = o} of an experimental arm = the objective vector c0 that 1.x builds
#     for that counterfactual probability;
# and runs 1.x optimize_effect_2() (its own dual + rcdd) on the result. Missing cells use
# 1.x's own input, a p.vals subset, and are cross-checked against the row-deletion map.
#
# Writes corpus/cases/<id>.cobound (schema 1.1.0) and corpus/cases/<id>.expected.json in the
# format of corpus/tools/extract.R (corpus/README.md), plus `reference` (how the data were
# made). Sample points are p = M q for 20 seeded rational q (the sampler of 1.x
# sample_distribution_rational); at each point the exact LP optima (rcdd::lpcdd, GMP rationals)
# must equal the max/min of the terms (tightness), checked here.
#
# Usage:  Rscript corpus/tools/extract_x1.R      (deterministic: a second run is byte-identical)

suppressPackageStartupMessages({library(causaloptim); library(igraph); library(rcdd)})

file_arg <- sub("^--file=", "", grep("^--file=", commandArgs(FALSE), value = TRUE)[1])
TOOLS <- normalizePath(dirname(file_arg))
ROOT <- normalizePath(file.path(TOOLS, "..", ".."))
OUTDIR <- file.path(ROOT, "corpus", "cases")
source(file.path(TOOLS, "lib.R"))

N_POINTS <- 20L
RNGkind("Mersenne-Twister", "Inversion", "Rejection")
`%||%` <- function(a, b) if (is.null(a)) b else a
say <- function(...) cat(sprintf(...), "\n", sep = "")

IV_GRAPH <- "graph_from_literal(Z -+ X, X -+ Y, Ur -+ X, Ur -+ Y)"
ATE <- "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}"
IV_MODEL <- list(variables = list(list(name = "Z", levels = 2L), list(name = "X", levels = 2L), list(name = "Y", levels = 2L)),
                 edges = list(c("X", "Y"), c("Z", "X")), latent_sets = list(list(members = c("X", "Y"), name = "Ur")),
                 sides = list(left = "Z", right = c("X", "Y")),
                 pvals = "expand.grid(X = 0:1, Y = 0:1, Z = 0:1)", prob_form = list(out = c("X", "Y"), cond = "Z"))

CASES <- list(
  list(id = "iv_bivariate",
       title = "Balke-Pearl IV with only the bivariate tables P(X, Z) and P(Y, Z) observed (Ramsahai)",
       source = c("refs/jonzon2025-covariates-arXiv2502.03156v2.pdf section 3 (Ramsahai's bivariate IV observation)", "card X1"),
       note = "Ramsahai (2012): only the bivariate distributions {P(X, Z), P(Y, Z)} of the IV model are observed, not the trivariate one.",
       model = IV_MODEL, effect = ATE,
       observation = list(regime = "marginal", tables = list(list(variables = c("X", "Z")), list(variables = c("Y", "Z")))),
       tables = list(list(vars = c("X", "Z")), list(vars = c("Y", "Z"))), arms = list()),
  list(id = "iv_experimental_arm",
       title = "Balke-Pearl IV plus one experimental arm do(X = 1) observing Y (data fusion)",
       source = c("card X1"),
       note = "Observational P(X, Y | Z) and the arm P(Y(X = 1) = y); the arm adds the observable constraints linking the two.",
       model = IV_MODEL, effect = ATE,
       observation = list(regime = "joint", arms = list(list(do = c(X = 1L), observe = "Y"))),
       tables = list(list(vars = c("X", "Y", "Z"))), arms = list(list(do = c(X = 1L), observe = "Y")),
       infeasible_arm_point = TRUE),
  list(id = "iv_missing_cell",
       title = "Balke-Pearl IV with the cell (X = 1, Y = 0, Z = 1) unobserved",
       source = c("card X1"),
       note = "One missing cell is no loss of information (the cells of a stratum sum to one), so the bounds equal the Balke-Pearl bounds on the model; the terms are written without the missing cell.",
       model = IV_MODEL, effect = ATE,
       observation = list(regime = "missing_cells", cells = list(c(X = 1L, Y = 0L, Z = 1L))),
       tables = list(list(vars = c("X", "Y", "Z"), missing = list(c(X = 1L, Y = 0L, Z = 1L)))), arms = list(),
       pvals_missing = list(c(X = 1L, Y = 0L, Z = 1L))),
  list(id = "iv_missing_x1_z1",
       title = "Balke-Pearl IV with X = 1 unobserved in stratum Z = 1 (two missing cells)",
       source = c("card X1"),
       note = "Cells matching the partial assignment {X = 1, Z = 1} are unobserved: only their sum 1 - p[X=0,Y=0|Z=1] - p[X=0,Y=1|Z=1] is known.",
       model = IV_MODEL, effect = ATE,
       observation = list(regime = "missing_cells", cells = list(c(X = 1L, Z = 1L))),
       tables = list(list(vars = c("X", "Y", "Z"), missing = list(c(X = 1L, Z = 1L)))), arms = list(),
       pvals_missing = list(c(X = 1L, Z = 1L)))
)

# ------------------------------------------------------------------ observation map
arm_symbol <- function(event, do) {
  s <- observable_symbol(event, integer(0))
  dd <- do[csort(names(do))]
  list(symbol = paste0(s$symbol, "__do_", paste0(names(dd), "_", dd, collapse = "_")),
       display = sub("\\]$", paste0("|do(", paste0(names(dd), "=", dd, collapse = ","), ")]"), s$display),
       event = s$event, given = integer(0), do = dd)
}

# the 1.x response-function variables with the response index of each right variable (the
# format of corpus/tools/extract.R, q_variables_json)
q_variables_json <- function(cm, lp) {
  rightvars <- as.character(attr(lp$parameters, "rightvars"))
  lk <- cm$data$q.vals
  u <- lk[!duplicated(lk$vars), , drop = FALSE]
  stopifnot(identical(as.character(u$vars), as.character(lp$variables)))
  lapply(seq_len(nrow(u)), function(i) {
    resp <- as.list(setNames(as.integer(unlist(u[i, rightvars, drop = FALSE])), rightvars))
    inline(list(name = as.character(u$vars[i]), response = inline(resp)))
  })
}

matches <- function(row, cond) all(vapply(names(cond), function(v) row[[v]] == cond[[v]], TRUE))

observation_rows <- function(cs, cm, lp) {
  Rj <- lp$R[-1, , drop = FALSE]
  pv <- cm$data$p.vals
  stopifnot(nrow(Rj) == nrow(pv))
  right <- as.character(cm$data$prob.form$out); left <- as.character(cm$data$prob.form$cond)
  rows <- list()
  for (t in cs$tables) {
    tr <- intersect(right, t$vars); tl <- intersect(left, t$vars)
    stopifnot(length(tl) == length(left))      # the X1 corpus tables keep the conditioning side
    keep <- vapply(seq_len(nrow(pv)), function(i) {
      r <- as.list(pv[i, ])
      !any(vapply(t$missing %||% list(), function(m) matches(r, m), TRUE))
    }, TRUE)
    key <- apply(pv[, c(tl, tr), drop = FALSE], 1, paste, collapse = ",")
    for (k in unique(key[keep])) {
      idx <- which(key == k & keep)
      r1 <- pv[idx[1], ]
      ev <- setNames(as.integer(unlist(r1[tr])), tr); gv <- setNames(as.integer(unlist(r1[tl])), tl)
      if (length(idx) != sum(key == k)) stop("a missing pattern splits a table cell")
      w <- colSums(Rj[idx, , drop = FALSE])
      stopifnot(all(w %in% c(0, 1)))            # within one stratum: 0/1
      s <- observable_symbol(ev, gv)
      rows[[length(rows) + 1L]] <- list(obs = s, w = w)
    }
  }
  for (a in cs$arms) {
    levs <- expand.grid(lapply(setNames(a$observe, a$observe), function(v) 0:1))
    for (i in seq_len(nrow(levs))) {
      ev <- setNames(as.integer(unlist(levs[i, ])), a$observe)
      args <- paste0(names(a$do), " = ", a$do, collapse = ", ")
      eff <- paste0("p{", paste0(names(ev), "(", args, ") = ", ev, collapse = "; "), "}")
      al <- create_linearcausalproblem(cm, eff)
      stopifnot(identical(al$variables, lp$variables))
      w <- as.numeric(al$c0)
      stopifnot(all(w %in% c(0, 1)))
      rows[[length(rows) + 1L]] <- list(obs = arm_symbol(ev, a$do), w = w, effect_1x = eff)
    }
  }
  rows <- Filter(function(r) any(r$w != 0), rows)  # structural zeros, as 1.x
  rows
}

# --------------------------------------------------------------- 1.x engine helpers
dual_hrep <- function(R, c0, opt) {
  a1 <- t(R); b1 <- c0
  if (opt == "max") { a1 <- -a1; b1 <- -b1 }
  rcdd::makeH(a1 = rcdd::d2q(a1), b1 = rcdd::d2q(b1))
}
enumerate <- function(h) rcdd::scdd(input = h, adjacency = TRUE, inputadjacency = TRUE, incidence = TRUE, inputincidence = TRUE)
split_vrep <- function(vrep) {
  out <- vrep$output; num <- rcdd::q2d(out)
  is_pt <- num[, 1] == 0 & num[, 2] == 1
  list(vertices = out[is_pt, -c(1, 2), drop = FALSE], other = out[!is_pt, , drop = FALSE])
}
terms_from_vertices <- function(Y, symbols) {
  lapply(seq_len(nrow(Y)), function(i) {
    y <- Y[i, ]; co <- y[-1]; nz <- co != "0"
    coefs <- if (any(nz)) { nm <- symbols[nz]; o <- order(nm, method = "radix"); as.list(setNames(unname(co[nz])[o], nm[o])) } else jobj()
    list(constant = unname(y[1]), coefficients = coefs)
  })
}

# create_causalmodel's observable constraints (R/causal-model.R:213-240) on a given R, with
# the 1.x rule for standard rows applied to the strata `sets` (cells of one table and
# conditioning configuration, or of one arm).
observable_constraints <- function(R, sets) {
  hrep2 <- rcdd::scdd(rcdd::makeV(points = t(R[-1, , drop = FALSE])), representation = "V")
  foo <- hrep2$output
  l <- foo[, 1]; b <- foo[, 2]; a <- -foo[, -c(1, 2), drop = FALSE]
  keep <- logical(nrow(a))
  for (i in seq_len(nrow(a))) {
    if (l[i] == 0) {
      if (sum(a[i, ] == -1) == 1 & b[i] == 0) next
      nonzeros <- which(a[i, ] != 0)
      nomatch <- vapply(sets, function(x) length(setdiff(nonzeros, x)) == 0, TRUE)
      if (sum(nomatch) == 1 & all(a[i, ][nonzeros] == b[i]) & abs(b[i]) == 1) next
    } else if (l[i] == 1) {
      nonzeros <- which(a[i, ] != 0)
      match <- vapply(sets, function(x) length(setdiff(nonzeros, x)) == 0 & length(setdiff(x, nonzeros)) == 0, TRUE)
      if (sum(match) == 1 & all(a[i, ][nonzeros] == b[i]) & abs(b[i]) == 1) next
    }
    keep[i] <- TRUE
  }
  list(a = a, b = b, l = l, keep = keep)
}

oc_json <- function(oc, symbols) {
  a <- oc$a; b <- oc$b; l <- oc$l
  stopifnot(all(a == round(a)), all(b == round(b)))
  rows <- lapply(seq_len(nrow(a)), function(i) {
    nz <- which(a[i, ] != 0); nm <- symbols[nz]; o <- order(nm, method = "radix")
    list(relation = if (l[i] == 1) "eq" else "le", coefficients = as.list(setNames(num_to_q(a[i, nz])[o], nm[o])),
         bound = num_to_q(b[i]), listed_1x = oc$keep[i])
  })
  list(meaning = "sum_j coefficients[j] * p[j]  (relation)  bound; eq: equality, le: less than or equal. Rows: rcdd::scdd of the V-representation of the columns of R[-1, ] (as create_causalmodel); listed_1x applies the 1.x standard-row rule with the strata of the observation map.",
       n_rows = nrow(a), n_listed_1x = sum(oc$keep), rows = rows,
       a = mat_rows(rcdd::d2q(a)), b = as.list(num_to_q(b)), l = as.list(num_to_q(l)))
}

satisfies <- function(oc, p) {
  ap <- rcdd::qmatmult(rcdd::d2q(oc$a), matrix(p, ncol = 1))
  s <- rcdd::qsign(rcdd::qmq(as.character(ap), rcdd::d2q(oc$b)))
  all(s[oc$l == 1] == 0) && all(s[oc$l == 0] <= 0)
}

lp_optimum <- function(R, c0, p, minimize) {
  n <- ncol(R)
  h <- rcdd::makeH(a1 = rcdd::d2q(-diag(n)), b1 = rcdd::d2q(rep(0, n)),
                   a2 = rcdd::d2q(R), b2 = c("1", as.character(p)))
  out <- rcdd::lpcdd(h, rcdd::d2q(as.numeric(c0)), minimize = minimize)
  stopifnot(out$solution.type == "Optimal")
  out$optimal.value
}

# ------------------------------------------------------------------------ .cobound
cobound_doc <- function(cs) {
  m <- cs$model
  obs <- cs$observation
  ob <- list(regime = obs$regime)
  if (!is.null(obs$tables)) ob$tables <- lapply(obs$tables, function(t) inline(list(variables = as.list(t$variables))))
  if (!is.null(obs$cells)) ob$cells <- lapply(obs$cells, function(c) inline(as.list(c)))
  if (!is.null(obs$arms)) ob$arms <- lapply(obs$arms, function(a) inline(list(do = inline(as.list(a$do)), observe = as.list(a$observe))))
  ob$description <- cs$note
  list(schema_version = "1.1.0",
       metadata = list(title = cs$title,
                       description = paste0("Corpus case '", cs$id, "' (card X1, observation regime '", obs$regime,
                                            "'), written by corpus/tools/extract_x1.R. Reference data: the causaloptim 1.1.0 engine on the observation map (see the expected.json `reference`)."),
                       citation = paste(cs$source, collapse = "; "),
                       corpus = list(case = cs$id, status = "ok")),
       variables = lapply(m$variables, function(v) inline(v)),
       edges = lapply(m$edges, function(e) inline(list(from = e[1], to = e[2]))),
       latent_sets = lapply(m$latent_sets, function(s) inline(list(members = as.list(s$members), name = s$name))),
       sides = inline(list(left = as.list(m$sides$left), right = as.list(m$sides$right))),
       observation = ob,
       query = cs$effect)
}

# ------------------------------------------------------------------------ one case
process_case <- function(cs) {
  id <- cs$id
  g <- initialize_graph(eval(parse(text = cs$model$graph %||% IV_GRAPH)))
  pv <- eval(parse(text = cs$model$pvals))
  cm <- create_causalmodel(g, respvars = NULL, p.vals = pv, prob.form = cs$model$prob_form)
  lp <- create_linearcausalproblem(cm, cs$effect)
  stopifnot(is.null(lp$iqR))
  rows <- observation_rows(cs, cm, lp)
  symbols <- vapply(rows, function(r) r$obs$symbol, "")
  stopifnot(!anyDuplicated(symbols))
  names_1x <- paste0("p", seq_along(rows) - 1L, "_")
  R <- rbind(rep(1, ncol(lp$R)), do.call(rbind, lapply(rows, `[[`, "w")))
  dimnames(R) <- NULL
  obj <- lp; obj$R <- R
  obj$parameters <- structure(names_1x, key = "x1", rightvars = attr(lp$parameters, "rightvars"), condvars = attr(lp$parameters, "condvars"))
  bnd <- optimize_effect_2(obj)                          # the 1.x engine on the observation map

  # missing cells: 1.x's own input (a p.vals subset) gives the same R and the same bounds
  if (!is.null(cs$pvals_missing)) {
    keep <- !vapply(seq_len(nrow(pv)), function(i) any(vapply(cs$pvals_missing, function(m) matches(as.list(pv[i, ]), m), TRUE)), TRUE)
    cm2 <- create_causalmodel(g, respvars = NULL, p.vals = pv[keep, , drop = FALSE], prob.form = cs$model$prob_form)
    lp2 <- create_linearcausalproblem(cm2, cs$effect)
    stopifnot(identical(unname(lp2$R), R), identical(lp2$c0, lp$c0))
    b2 <- optimize_effect_2(lp2)
    stopifnot(identical(b2$logs$lower$output, bnd$logs$lower$output), identical(b2$logs$upper$output, bnd$logs$upper$output))
    say("  %s: p.vals subset (1.x input) == row-deletion map: identical R and dual vertices", id)
  }

  dual <- list(); vtx <- list()
  for (opt in c("min", "max")) {
    h <- dual_hrep(R, lp$c0, opt); v <- enumerate(h)
    logs <- if (opt == "min") bnd$logs$lower else bnd$logs$upper
    stopifnot(identical(v$output, logs$output))
    sp <- split_vrep(v); vtx[[opt]] <- sp$vertices
    dual[[opt]] <- list(bound = if (opt == "min") "lower" else "upper",
                        meaning = "H-representation {y : rows} in rcdd format [linearity, b, -a] built as opt_effect() does on the observation-map R; vertices in scdd order.",
                        hrep = list(n_rows = nrow(h), rows = mat_rows(h)),
                        n_vertices = nrow(sp$vertices), vertices = mat_rows(sp$vertices), other_vrep_rows = mat_rows(sp$other))
  }
  tl <- terms_from_vertices(vtx$min, symbols); tu <- terms_from_vertices(vtx$max, symbols)

  # strata for the standard-row rule: one table cell set per (table, conditioning config), one per arm
  skey <- vapply(rows, function(r) paste(paste(csort(names(r$obs$event)), collapse = ","),
                                         paste(names(r$obs$given), r$obs$given, collapse = ","),
                                         paste(names(r$obs$do %||% integer(0)), r$obs$do %||% integer(0), collapse = ","), sep = "|"), "")
  sets <- lapply(unique(skey), function(k) which(skey == k))
  oc <- observable_constraints(R, sets)

  seed <- as.integer((sum(utf8ToInt(id) * seq_along(utf8ToInt(id))) %% 100000L) + 1000000L)
  set.seed(seed)
  sampler <- function(k) get("rdirichlet", envir = asNamespace("causaloptim"))(k, alpha = 1)
  n <- ncol(R)
  mk_point <- function(p, label = NULL) {
    vlo <- exact_term_values(vtx$min, p); vup <- exact_term_values(vtx$max, p)
    lo <- rcdd::qmax(vlo); up <- rcdd::qmin(vup)
    pt <- list(p = as.list(p))
    if (!is.null(label)) pt$label <- label
    pt$lower <- lo; pt$upper <- up
    pt$lower_active_terms <- as.list(active_set(vlo, lo)); pt$upper_active_terms <- as.list(active_set(vup, up))
    pt$satisfies_observable_constraints <- satisfies(oc, p)
    pt
  }
  pts <- lapply(seq_len(N_POINTS), function(i) {
    w <- floor(1000 * sampler(n))
    qv <- rcdd::z2q(w, rep(sum(w), n))
    p <- as.character(rcdd::qmatmult(R[-1, , drop = FALSE], matrix(qv, ncol = 1)))
    pt <- mk_point(p)
    stopifnot(pt$satisfies_observable_constraints)
    # tightness at p = M q: exact LP optima equal the symbolic bounds
    stopifnot(lp_optimum(R, lp$c0, p, TRUE) == pt$lower, lp_optimum(R, lp$c0, p, FALSE) == pt$upper)
    pt
  })
  extra <- NULL
  if (isTRUE(cs$infeasible_arm_point)) {
    # the first sample point with the arm set to P(Y(X = 1) = 1) = 0: violates p[X=1,Y=1|Z=z] <= P(Y(1) = 1)
    p <- unlist(pts[[1]]$p)
    p[symbols == "p_Y_0__do_X_1"] <- "1"; p[symbols == "p_Y_1__do_X_1"] <- "0"
    pt <- mk_point(p, "sample point 1 with P(Y(X = 1) = 1) set to 0 (contradicts the observational data)")
    stopifnot(!pt$satisfies_observable_constraints)
    extra <- list(pt)
  }

  doc <- list(
    schema = "corpus-expected/1", case = id, title = cs$title, source = as.list(cs$source), status = "ok",
    reference = paste0("causaloptim 1.1.0 optimize_effect_2() on the observation map: the rows of R (create_linearcausalproblem on the joint model) ",
                       "replaced by the observed functionals built in corpus/tools/extract_x1.R (table cells = sums of joint rows within a stratum; ",
                       "arm cells = the 1.x objective vector of p{O(V = v) = o})",
                       if (!is.null(cs$pvals_missing)) "; identical to 1.x run on its own p.vals subset" else "",
                       ". Sample points p = M q (20 seeded rational q); exact LP optima (rcdd::lpcdd) equal the bounds at every sample point."),
    versions = list(causaloptim = as.character(packageVersion("causaloptim")), rcdd = as.character(packageVersion("rcdd")),
                    igraph = as.character(packageVersion("igraph")), R = R.version.string),
    query = list(effect = cs$effect, constraints = list()),
    model = list(variables = lapply(cs$model$variables, function(v) inline(c(v, list(side = if (v$name %in% cs$model$sides$left) "left" else "right")))),
                 sides_1x = inline(list(left = as.list(cs$model$sides$left), right = as.list(cs$model$sides$right))),
                 latent_nodes = list("Ur"), cobound = paste0(id, ".cobound"), cobound_note = NULL,
                 observation = cs$observation$regime),
    parameters = lapply(seq_along(rows), function(k) {
      o <- rows[[k]]$obs
      x <- list(name_1x = names_1x[k], symbol = o$symbol, display = o$display,
                event = inline(as.list(o$event)), given = inline(if (length(o$given)) as.list(o$given) else jobj()))
      if (length(o$do %||% integer(0))) x$do <- inline(as.list(o$do))
      if (!is.null(rows[[k]]$effect_1x)) x$effect_1x <- rows[[k]]$effect_1x
      x
    }),
    R = mat_rows(rcdd::d2q(R)), c0 = as.list(num_to_q(lp$c0)), q_variables = q_variables_json(cm, lp),
    observable_constraints = oc_json(oc, symbols),
    dual = dual,
    bounds = list(lower = list(kind = "max", terms = tl), upper = list(kind = "min", terms = tu),
                  printed_1x = list(lower = unname(bnd$bounds["lower"]), upper = unname(bnd$bounds["upper"])),
                  expressions_1x = list(lower = as.list(bnd$expressions$lower), upper = as.list(bnd$expressions$upper)),
                  n_terms = list(lower = length(tl), upper = length(tu))),
    sampling = list(seed = seed, rng = "Mersenne-Twister/Inversion/Rejection", n_points = N_POINTS,
                    sampler = "q = floor(1000 * causaloptim:::rdirichlet(|q|, alpha = 1)) normalised (the default sampler of sample_distribution_rational), p = R[-1, ] q",
                    p_order = "parameters[] order; values are exact rationals (reduced strings)"),
    sample_points = pts)
  if (!is.null(extra)) doc$extra_points <- extra
  write_json_file(cobound_doc(cs), file.path(OUTDIR, paste0(id, ".cobound")))
  write_json_file(doc, file.path(OUTDIR, paste0(id, ".expected.json")))
  say("%-22s |p| = %2d, terms %d / %d, %d observable-constraint rows (%d listed), LP == bounds at %d points",
      id, length(rows), length(tl), length(tu), nrow(oc$a), sum(oc$keep), length(pts))
}

say("causaloptim %s, rcdd %s", packageVersion("causaloptim"), packageVersion("rcdd"))
for (cs in CASES) process_case(cs)
