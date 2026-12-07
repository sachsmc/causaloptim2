#!/usr/bin/env Rscript
# corpus/tools/extract.R -- golden-corpus extractor (card F3).
#
# Runs every case of corpus/tools/cases.R through causaloptim 1.1.0 and writes
#   corpus/cases/<id>.cobound            schema-valid model (spec/cobound.schema.json)
#   corpus/cases/<id>.expected.json      exact reference data (see corpus/README.md)
#   bench/baseline-1.1.0.json            median-of-5 timings   (skipped with --skip-timing)
#   corpus/README.md, corpus/coverage.md generated documentation
#
# Usage:  Rscript corpus/tools/extract.R [--skip-timing] [--only=id1,id2]
# Read-only use of causaloptim 1.1.0 (the installed package and the checkout
# named by $CAUSALOPTIM_1X, default /home/micsac/Code/causaloptim).
# corpus/cases/* is deterministic: a second run is byte-identical.

suppressPackageStartupMessages({
  library(causaloptim); library(igraph); library(rcdd)
})

args <- commandArgs(trailingOnly = TRUE)
SKIP_TIMING <- "--skip-timing" %in% args
ONLY <- sub("^--only=", "", grep("^--only=", args, value = TRUE))
ONLY <- if (length(ONLY)) strsplit(ONLY, ",")[[1]] else NULL

file_arg <- sub("^--file=", "", grep("^--file=", commandArgs(FALSE), value = TRUE)[1])
TOOLS <- normalizePath(dirname(file_arg))
ROOT <- normalizePath(file.path(TOOLS, "..", ".."))
SRC1X <- Sys.getenv("CAUSALOPTIM_1X", "/home/micsac/Code/causaloptim")
OUTDIR <- file.path(ROOT, "corpus", "cases")
BASELINE <- file.path(ROOT, "bench", "baseline-1.1.0.json")
dir.create(OUTDIR, showWarnings = FALSE, recursive = TRUE)
dir.create(dirname(BASELINE), showWarnings = FALSE, recursive = TRUE)

source(file.path(TOOLS, "lib.R"))
source(file.path(TOOLS, "cases.R"))

N_POINTS <- 20L
REPS <- 5L
RNGkind("Mersenne-Twister", "Inversion", "Rejection")
stopifnot(!anyDuplicated(vapply(CASES, `[[`, "", "id")))

`%||%` <- function(a, b) if (is.null(a)) b else a
say <- function(...) cat(sprintf(...), "\n", sep = "")

# ------------------------------------------------------------ model building
eval_code <- function(code, vars = list()) {
  env <- list2env(vars, parent = globalenv())
  eval(parse(text = code), envir = env)
}

# What analyze_graph() does before it calls create_causalmodel()
# (R/analyze-graph.R:82-110), so that the model is the one 1.x builds.
default_model_args <- function(g) {
  leftind <- vertex_attr(g)$leftside
  cond.vars <- V(g)[leftind == 1 & names(V(g)) != "Ul"]
  right.vars <- V(g)[leftind == 0 & names(V(g)) != "Ur"]
  observed.variables <- V(g)[V(g)$latent == 0]
  var.values <- lapply(names(observed.variables),
                       function(varname) seq(from = 0, to = causaloptim:::numberOfValues(g, varname) - 1))
  names(var.values) <- names(observed.variables)
  list(p.vals = do.call(expand.grid, var.values),
       prob.form = list(out = names(right.vars[right.vars$latent == 0]),
                        cond = names(cond.vars[cond.vars$latent == 0])))
}

make_cm <- function(cs, g, redundant = FALSE) {
  if (!is.null(cs$custom_model)) return(eval_code(cs$custom_model, list(g = g)))
  if (is.null(cs$prob_form)) {
    a <- default_model_args(g)
  } else {
    a <- list(p.vals = eval_code(cs$p_vals), prob.form = cs$prob_form)
  }
  cons <- cs$constraints
  if (length(cons) > 1L) cons <- as.list(cons)
  create_causalmodel(graph = g, respvars = NULL, p.vals = a$p.vals, prob.form = a$prob.form,
                     constraints = cons, redundant = redundant)
}

# ---------------------------------------------------------- graph -> .cobound
graph_summary <- function(g) {
  nm <- V(g)$name
  lat <- V(g)$latent == 1
  lev <- as.integer(V(g)$nvals %||% rep(2L, length(nm)))
  left <- V(g)$leftside == 1
  el <- as_edgelist(g, names = TRUE)
  ne <- if (nrow(el)) nrow(el) else 0L
  mono <- if (ne) (E(g)$edge.monotone %||% rep(0, ne)) == 1 else logical(0)
  obs <- nm[!lat]
  representable <- TRUE; reasons <- character(0)
  latent_sets <- list(); dropped <- character(0)
  for (l in nm[lat]) {
    parents <- el[el[, 2] == l, 1]
    children <- el[el[, 1] == l, 2]
    if (length(parents) > 0L || any(children %in% nm[lat])) {
      representable <- FALSE
      reasons <- c(reasons, sprintf("latent node %s has a parent or a latent child", l))
      next
    }
    if (length(children) >= 2L) {
      latent_sets[[length(latent_sets) + 1L]] <- list(name = l, members = csort(children))
    } else dropped <- c(dropped, l)
  }
  if (!all(el[, 1] %in% nm[lat] | el[, 1] %in% obs)) stop("unexpected vertex")
  keep <- (el[, 1] %in% obs) & (el[, 2] %in% obs)
  edges <- el[keep, , drop = FALSE]
  ord <- order(edges[, 1], edges[, 2], method = "radix")
  edges <- edges[ord, , drop = FALSE]
  mono_edges <- el[keep & mono, , drop = FALSE]
  mono_edges <- mono_edges[order(mono_edges[, 1], mono_edges[, 2], method = "radix"), , drop = FALSE]
  if (length(latent_sets)) {
    latent_sets <- latent_sets[order(vapply(latent_sets, function(s) paste(s$members, collapse = ","), ""), method = "radix")]
  }
  list(variables = lapply(which(!lat), function(i) list(name = nm[i], levels = lev[i], side = if (left[i]) "left" else "right")),
       edges = edges, monotone = mono_edges, latent_sets = latent_sets, dropped_latents = dropped,
       latent_nodes = nm[lat], representable = representable, reasons = reasons,
       left = nm[!lat & left], right = nm[!lat & !left])
}

edges_json <- function(m) lapply(seq_len(nrow(m)), function(i) inline(list(from = m[i, 1], to = m[i, 2])))

cobound_doc <- function(cs, gs, status_note) {
  meta <- list(title = cs$title,
               description = paste0("Golden-corpus case '", cs$id, "' extracted from causaloptim 1.1.0 by corpus/tools/extract.R. ",
                                    "Latent sets come from the 1.x latent nodes (Ul/Ur); `sides` is the 1.x `leftside` attribute",
                                    if (length(gs$dropped_latents)) paste0("; the latent node(s) ", paste(gs$dropped_latents, collapse = ", "),
                                                                          " have a single observed child and are dropped") else "", "."),
               citation = paste(cs$source, collapse = "; "),
               corpus = list(case = cs$id, status = if (identical(cs$expect, "error")) "expected_error" else "ok"))
  if (identical(cs$expect, "error")) meta$corpus$expected_error <- inline(list(stage = cs$error_stage, note = cs$error_note))
  doc <- list(schema_version = "1.0.0", metadata = meta,
              variables = lapply(gs$variables, function(v) inline(list(name = v$name, levels = v$levels))),
              edges = edges_json(gs$edges))
  doc$latent_sets <- lapply(gs$latent_sets, function(s) inline(list(members = as.list(s$members), name = s$name)))
  doc$sides <- inline(list(left = as.list(csort(gs$left)), right = as.list(csort(gs$right))))
  if (nrow(gs$monotone)) doc$monotone_edges <- edges_json(gs$monotone)
  if (!is.null(cs$observation)) {
    doc$observation <- list(regime = cs$observation$regime,
                            condition = inline(lapply(cs$observation$condition, function(v) v)),
                            description = "Only units with S = 1 are observed (1.x: S = 1 only in p.vals).")
  }
  if (length(cs$constraints)) doc$constraints <- as.list(cs$constraints)
  doc$query <- trimws(cs$effect)
  doc
}

# --------------------------------------------------------- exact computations
dual_hrep <- function(obj, opt) {
  # R/process-optimizer.R opt_effect() with iqR = iqb = NULL (m_l = 0)
  stopifnot(is.null(obj$iqR), is.null(obj$iqb))
  a1 <- t(obj$R); b1 <- obj$c0
  if (opt == "max") { a1 <- -a1; b1 <- -b1 }
  rcdd::makeH(a1 = rcdd::d2q(a1), b1 = rcdd::d2q(b1))
}
enumerate <- function(hrep) rcdd::scdd(input = hrep, adjacency = TRUE, inputadjacency = TRUE,
                                       incidence = TRUE, inputincidence = TRUE)

split_vrep <- function(vrep) {
  out <- vrep$output
  num <- rcdd::q2d(out)
  is_pt <- num[, 1] == 0 & num[, 2] == 1
  list(vertices = out[is_pt, -c(1, 2), drop = FALSE], other = out[!is_pt, , drop = FALSE])
}

terms_from_vertices <- function(Y, symbols) {
  lapply(seq_len(nrow(Y)), function(i) {
    y <- Y[i, ]
    co <- y[-1]
    nz <- co != "0"
    if (any(nz)) {
      nm <- symbols[nz]; o <- order(nm, method = "radix")
      coefs <- as.list(setNames(unname(co[nz])[o], nm[o]))
    } else coefs <- jobj()
    list(constant = unname(y[1]), coefficients = coefs)
  })
}
term_key <- function(t) paste0(t$constant, "|", paste(names(t$coefficients), unlist(t$coefficients), sep = "=", collapse = ","))

# 1.x lists a row of the observable-constraint polytope in `character` unless it
# is a standard probabilistic row (R/causal-model.R:213-240, same logic).
listed_rows <- function(cm) {
  num <- cm$observable_constraints$numeric
  a <- num$a; b <- num$b; l <- num$l
  prob.form <- cm$data$prob.form; params <- cm$data$parameters
  if (!is.null(prob.form$cond)) {
    cond.vals <- cm$data$p.vals[, prob.form$cond, drop = FALSE]
    cond.str <- apply(cond.vals, MARGIN = 1, function(x) paste(x, collapse = "_"))
    sets <- lapply(unique(cond.str), function(x) which(cond.str == x))
  } else sets <- list(seq_along(params))
  keep <- logical(nrow(a))
  for (i in seq_len(nrow(a))) {
    if (l[i] == 0) {
      if (sum(a[i, ] == -1) == 1 & b[i] == 0) next
      nonzeros <- which(a[i, ] != 0)
      nomatch <- sapply(sets, function(x) length(setdiff(nonzeros, x)) == 0)
      if (sum(nomatch == TRUE) == 1 & all(a[i, ][nonzeros] == b[i]) & abs(b[i]) == 1) next
    } else if (l[i] == 1) {
      nonzeros <- which(a[i, ] != 0)
      match <- sapply(sets, function(x) length(setdiff(nonzeros, x)) == 0 & length(setdiff(x, nonzeros)) == 0)
      if (sum(match == TRUE) == 1 & all(a[i, ][nonzeros] == b[i]) & abs(b[i]) == 1) next
    }
    keep[i] <- TRUE
  }
  keep
}

observable_constraints_json <- function(cm, symbols) {
  num <- cm$observable_constraints$numeric
  a <- num$a; b <- num$b; l <- num$l
  stopifnot(all(a == round(a)), all(b == round(b)), all(l %in% c(0, 1)))
  keep <- listed_rows(cm)
  txt <- cm$observable_constraints$character
  stopifnot(sum(keep) == length(txt))
  rows <- vector("list", nrow(a)); k <- 0L
  for (i in seq_len(nrow(a))) {
    nz <- which(a[i, ] != 0)
    nm <- symbols[nz]; o <- order(nm, method = "radix")
    row <- list(relation = if (l[i] == 1) "eq" else "le",
                coefficients = as.list(setNames(num_to_q(a[i, nz])[o], nm[o])),
                bound = num_to_q(b[i]),
                listed_1x = keep[i])
    if (keep[i]) { k <- k + 1L; row$text_1x <- txt[k] }
    rows[[i]] <- row
  }
  list(meaning = "sum_j coefficients[j] * p[j]  (relation)  bound; eq: equality, le: less than or equal. Rows come from the facets of the response-function polytope (rcdd::scdd of the V-representation of the columns of R[-1, ]).",
       n_rows = nrow(a), n_listed_1x = sum(keep), rows = rows,
       a = mat_rows(rcdd::d2q(a)), b = as.list(num_to_q(b)), l = as.list(num_to_q(l)))
}

# Exact feasibility of a sample point against the observable constraints.
satisfies_observable <- function(cm, p) {
  num <- cm$observable_constraints$numeric
  ap <- rcdd::qmatmult(rcdd::d2q(num$a), matrix(p, ncol = 1))
  diff <- rcdd::qmq(as.character(ap), rcdd::d2q(num$b))
  s <- rcdd::qsign(diff)
  all(s[num$l == 1] == 0) && all(s[num$l == 0] <= 0)
}

evaluate_point <- function(Ylo, Yup, p) {
  vlo <- exact_term_values(Ylo, p); vup <- exact_term_values(Yup, p)
  lo <- rcdd::qmax(vlo); up <- rcdd::qmin(vup)
  list(lower = lo, upper = up, lower_active = active_set(vlo, lo), upper_active = active_set(vup, up))
}

# ----------------------------------------------------- response functions etc.
response_functions_json <- function(cm) {
  rf <- cm$data$response_functions
  lapply(setNames(names(rf), names(rf)), function(v) {
    r <- rf[[v]]
    parents <- names(formals(r$values[[1]])) %||% character(0)
    list(parents = as.list(parents),
         functions = lapply(seq_along(r$index), function(j) {
           m <- r$matrices[[j]]
           list(index = r$index[j], columns = as.list(colnames(m)), table = mat_rows(m))
         }))
  })
}

q_variables_json <- function(cm, obj, rightvars) {
  lk <- cm$data$q.vals
  first <- !duplicated(lk$vars)
  u <- lk[first, , drop = FALSE]
  stopifnot(identical(as.character(u$vars), as.character(obj$variables)))
  lapply(seq_len(nrow(u)), function(i) {
    resp <- as.list(setNames(as.integer(unlist(u[i, rightvars, drop = FALSE])), rightvars))
    inline(list(name = as.character(u$vars[i]), response = inline(resp)))
  })
}

# ------------------------------------------------------------- graph file check
graph_signature <- function(g) {
  gs <- graph_summary(g)
  vv <- vapply(gs$variables, function(v) paste(v$name, v$levels, v$side, sep = ":"), "")
  list(variables = sort(vv, method = "radix"),
       edges = paste(gs$edges[, 1], gs$edges[, 2], sep = ">"),
       latent_sets = vapply(gs$latent_sets, function(s) paste(s$members, collapse = ","), ""))
}
read_graph_file <- function(rel) {
  g <- suppressMessages(suppressWarnings(readRDS(file.path(SRC1X, "tests", "testthat", rel))))
  if (!inherits(g, "igraph")) stop(rel, " is not a graph")
  suppressMessages(igraph::upgrade_graph(g))
}

# ------------------------------------------------------------------- timings
median_time <- function(f, reps = REPS) {
  ts <- numeric(reps)
  for (i in seq_len(reps)) { gc(FALSE); ts[i] <- system.time(f())[["elapsed"]] }
  median(ts)
}

time_case <- function(cs, g, hreps) {
  out <- list(create_causalmodel_s = median_time(function() make_cm(cs, g)))
  cm <- make_cm(cs, g)
  if (identical(cs$expect, "error")) {
    out$create_linearcausalproblem_s <- median_time(function() try(create_linearcausalproblem(cm, cs$effect), silent = TRUE))
    out$total_s <- out$create_causalmodel_s + out$create_linearcausalproblem_s
    return(out)
  }
  out$create_linearcausalproblem_s <- median_time(function() create_linearcausalproblem(cm, cs$effect))
  obj <- create_linearcausalproblem(cm, cs$effect)
  out$optimize_effect_2_s <- median_time(function() optimize_effect_2(obj))
  out$scdd_min_s <- median_time(function() enumerate(hreps$min))
  out$scdd_max_s <- median_time(function() enumerate(hreps$max))
  out$scdd_s <- out$scdd_min_s + out$scdd_max_s
  out$total_s <- out$create_causalmodel_s + out$create_linearcausalproblem_s + out$optimize_effect_2_s
  out
}

# ------------------------------------------------------------------ one case
process_case <- function(cs) {
  id <- cs$id
  g <- eval_code(cs$graph)
  gs <- graph_summary(g)
  want_cobound <- !identical(cs$cobound, FALSE)
  if (want_cobound != gs$representable) stop(id, ": representability mismatch: ", paste(gs$reasons, collapse = "; "))
  for (f in cs$graph_files) {
    a <- graph_signature(read_graph_file(f)); b <- graph_signature(g)
    if (!identical(a, b)) stop(id, ": graph differs from ", f)
  }
  cm <- make_cm(cs, g)
  params <- cm$data$parameters
  rv_attr <- as.character(attr(params, "rightvars"))     # the response-function variables of the model (may include latent ones)
  rightvars <- as.character(unlist(cm$data$prob.form$out)); condvars <- as.character(unlist(cm$data$prob.form$cond))
  pv <- cm$data$p.vals
  obs <- lapply(seq_along(params), function(j) {
    ev <- setNames(as.integer(unlist(pv[j, rightvars, drop = FALSE])), rightvars)
    gv <- if (length(condvars)) setNames(as.integer(unlist(pv[j, condvars, drop = FALSE])), condvars) else integer(0)
    s <- observable_symbol(ev, gv)
    list(name_1x = unname(params[j]), symbol = s$symbol, display = s$display,
         event = inline(as.list(s$event)), given = inline(if (length(s$given)) as.list(s$given) else jobj()))
  })
  symbols <- vapply(obs, `[[`, "", "symbol")
  stopifnot(!anyDuplicated(symbols))

  # linear problem (or the expected 1.x error)
  lp <- tryCatch(create_linearcausalproblem(cm, cs$effect), error = function(e) e)
  failed <- inherits(lp, "error")
  if (failed != identical(cs$expect, "error"))
    stop(id, ": expected ", cs$expect %||% "ok", " but 1.x ", if (failed) paste("failed:", conditionMessage(lp)) else "succeeded")
  if (is.null(cs$custom_model) && is.null(cs$prob_form) && !failed) {   # replica of analyze_graph agrees with 1.x
    ag <- analyze_graph(g, constraints = if (length(cs$constraints) > 1L) as.list(cs$constraints) else cs$constraints, effectt = cs$effect)
    stopifnot(identical(ag$R, lp$R), identical(ag$c0, lp$c0), identical(ag$parameters, lp$parameters))
  }

  seed <- as.integer((sum(utf8ToInt(id) * seq_along(utf8ToInt(id))) %% 100000L) + 1000000L)
  set.seed(seed)
  pts <- lapply(seq_len(N_POINTS), function(i) unname(sample_distribution_rational(cm)))
  stopifnot(all(vapply(pts, function(p) satisfies_observable(cm, p), TRUE)))

  doc <- list(
    schema = "corpus-expected/1",
    case = id, title = cs$title, source = as.list(cs$source),
    status = if (failed) "expected_error" else "ok",
    versions = list(causaloptim = as.character(packageVersion("causaloptim")), rcdd = as.character(packageVersion("rcdd")),
                    igraph = as.character(packageVersion("igraph")), R = R.version.string),
    query = list(effect = cs$effect, constraints = as.list(cs$constraints)),
    model = list(variables = lapply(gs$variables, function(v) inline(v)),
                 sides_1x = inline(list(left = as.list(gs$left), right = as.list(gs$right))),
                 latent_nodes = as.list(gs$latent_nodes),
                 cobound = if (want_cobound) paste0(id, ".cobound") else NULL,
                 cobound_note = if (!want_cobound) paste(cs$cobound_note) else NULL,
                 observation = cs$observation$regime %||% "joint"),
    rightvars = as.list(rightvars), condvars = as.list(condvars), response_variables = as.list(rv_attr),
    parameters = obs,
    response_functions = response_functions_json(cm),
    R_matrix = list(note = "R has one row per observable plus the normalisation row first (row 0 is the all-ones row); p = R q.",
                    rows = mat_rows(rcdd::d2q(cm$counterfactual_constraints$numeric$R))))
  doc$cm_checks <- list(linear_if_true = cm$counterfactual_constraints$linear.if.true,
                        n_columns_R = ncol(cm$counterfactual_constraints$numeric$R),
                        n_parameters = length(params))
  doc$observable_constraints <- observable_constraints_json(cm, symbols)

  hreps <- list(); Yl <- NULL; Yu <- NULL; bnd <- NULL
  if (failed) {
    doc$expected_error <- list(stage = cs$error_stage, message_1x = conditionMessage(lp), note = cs$error_note)
  } else {
    obj <- lp
    stopifnot(is.null(obj$iqR))
    bnd <- optimize_effect_2(obj)
    doc$q_variables <- q_variables_json(cm, obj, rv_attr)
    doc$R <- mat_rows(rcdd::d2q(obj$R)); doc$c0 <- as.list(num_to_q(obj$c0)); doc$iqR <- NULL; doc$iqb <- NULL
    doc$objective_1x <- obj$objective
    dual <- list(); vtx <- list()
    for (opt in c("min", "max")) {
      h <- dual_hrep(obj, opt); v <- enumerate(h)
      logs <- if (opt == "min") bnd$logs$lower else bnd$logs$upper
      stopifnot(identical(v$output, logs$output))                 # exactly what optimize_effect_2 enumerates
      sp <- split_vrep(v); hreps[[opt]] <- h; vtx[[opt]] <- sp$vertices
      dual[[opt]] <- list(
        bound = if (opt == "min") "lower" else "upper",
        meaning = "H-representation {y : rows} in rcdd format [linearity, b, -a] (b - a y >= 0; linearity 1 = equality) built exactly as opt_effect() does; vertices are the points of scdd's V-representation, in scdd's order.",
        hrep = list(n_rows = nrow(h), rows = mat_rows(h)),
        n_vertices = nrow(sp$vertices), vertices = mat_rows(sp$vertices),
        other_vrep_rows = mat_rows(sp$other))
    }
    doc$dual <- dual
    Yl <- vtx$min; Yu <- vtx$max
    tl <- terms_from_vertices(Yl, symbols); tu <- terms_from_vertices(Yu, symbols)
    doc$bounds <- list(lower = list(kind = "max", terms = tl), upper = list(kind = "min", terms = tu),
                       printed_1x = list(lower = unname(bnd$bounds["lower"]), upper = unname(bnd$bounds["upper"])),
                       expressions_1x = list(lower = as.list(bnd$expressions$lower), upper = as.list(bnd$expressions$upper)),
                       n_terms = list(lower = length(tl), upper = length(tu)))
    stopifnot(length(bnd$expressions$lower) == length(tl), length(bnd$expressions$upper) == length(tu))

    # redundant = TRUE variants (test-inequalities.R, test-known-bounds.R)
    if (isTRUE(cs$redundant)) {
      cmr <- make_cm(cs, g, redundant = TRUE)
      br <- optimize_effect_2(obj, redundant = TRUE)
      Ylr <- split_vrep(enumerate(dual_hrep_redundant(obj, "min")))$vertices
      Yur <- split_vrep(enumerate(dual_hrep_redundant(obj, "max")))$vertices
      tlr <- terms_from_vertices(Ylr, symbols); tur <- terms_from_vertices(Yur, symbols)
      doc$redundant_variant <- list(
        observable_constraints_listed_1x = length(cmr$observable_constraints$character),
        same_listed_constraints_as_default = identical(cmr$observable_constraints$character, cm$observable_constraints$character),
        terms_equal_as_sets = setequal(vapply(tl, term_key, ""), vapply(tlr, term_key, "")) &&
          setequal(vapply(tu, term_key, ""), vapply(tur, term_key, "")),
        n_terms = list(lower = length(tlr), upper = length(tur)),
        optimize_effect_2_terms_equal_as_sets = setequal(br$expressions$lower, bnd$expressions$lower) &&
          setequal(br$expressions$upper, bnd$expressions$upper))
      stopifnot(isTRUE(doc$redundant_variant$terms_equal_as_sets), isTRUE(doc$redundant_variant$optimize_effect_2_terms_equal_as_sets))
    }
  }

  # sample points
  mk_point <- function(p, label = NULL) {
    pt <- list(p = as.list(p))
    if (!is.null(label)) pt$label <- label
    if (!failed) {
      ev <- evaluate_point(Yl, Yu, p)
      pt$lower <- ev$lower; pt$upper <- ev$upper
      pt$lower_active_terms <- as.list(ev$lower_active); pt$upper_active_terms <- as.list(ev$upper_active)
    }
    pt$satisfies_observable_constraints <- satisfies_observable(cm, p)
    pt
  }
  doc$sampling <- list(seed = seed, rng = "Mersenne-Twister/Inversion/Rejection", n_points = N_POINTS,
                       sampler = "causaloptim::sample_distribution_rational(cm); set.seed(seed) once, then 20 draws in sequence",
                       p_order = "parameters[] order; values are exact rationals (reduced strings)")
  doc$sample_points <- lapply(pts, mk_point)

  # named points (published data, an infeasible point)
  if (length(cs$extra_points)) {
    doc$extra_points <- lapply(cs$extra_points, function(ep) {
      stopifnot(setequal(names(ep$values), unname(params)))
      p <- as.character(rcdd::q2q(unname(ep$values[unname(params)])))
      pt <- mk_point(p, ep$label)
      if (!is.null(ep$violates_constraints)) stopifnot(identical(pt$satisfies_observable_constraints, !ep$violates_constraints))
      if (!is.null(ep$published) && !failed) {
        lo <- as.numeric(rcdd::q2d(pt$lower)); up <- as.numeric(rcdd::q2d(pt$upper))
        pt$published <- list(lower = ep$published$lower, upper = ep$published$upper, digits = ep$published$digits)
        tol <- 0.5 * 10^(-ep$published$digits) + 1e-9
        stopifnot(abs(lo - ep$published$lower) <= tol, abs(up - ep$published$upper) <= tol)
        pt$published_agrees <- TRUE
      }
      pt
    })
  }

  # old 1.x result for the same problem (MIV-bounds-result.RData)
  if (!is.null(cs$legacy_bounds) && !failed) {
    old <- readRDS(file.path(SRC1X, "tests", "testthat", cs$legacy_bounds))
    fo <- interpret_bounds(old$bounds, params)
    fn <- interpret_bounds(bnd$bounds, params)
    dmax <- 0
    for (p in pts) {
      pd <- as.list(setNames(as.numeric(rcdd::q2d(p)), params))
      dmax <- max(dmax, abs(unlist(do.call(fo, pd)) - unlist(do.call(fn, pd))))
    }
    stopifnot(dmax < 1e-9)
    doc$legacy_check <- list(file = cs$legacy_bounds, agrees_at_sample_points_1e9 = TRUE)
  }

  # .cobound
  if (want_cobound) write_json_file(cobound_doc(cs, gs), file.path(OUTDIR, paste0(id, ".cobound")))
  write_json_file(doc, file.path(OUTDIR, paste0(id, ".expected.json")))

  info <- list(id = id, status = doc$status, n_q = ncol(cm$counterfactual_constraints$numeric$R), n_p = length(params),
               terms_lower = if (failed) NA_integer_ else length(Yl) / 1L, terms_upper = NA_integer_)
  if (!failed) { info$terms_lower <- nrow(Yl); info$terms_upper <- nrow(Yu) }
  list(info = info, g = g, hreps = hreps)
}

# redundant = TRUE as in opt_effect(): hrep <- rcdd::redundant(hrep)$output
dual_hrep_redundant <- function(obj, opt) rcdd::redundant(dual_hrep(obj, opt))$output

# ------------------------------------------------------------------ coverage scan
scan_calls <- function() {
  pat <- "\\b(analyze_graph|create_causalmodel|create_linearcausalproblem)\\s*\\("
  found <- list()
  tdir <- file.path(SRC1X, "tests", "testthat")
  for (f in sort(list.files(tdir, pattern = "^test-.*\\.R$"))) {
    ln <- readLines(file.path(tdir, f), warn = FALSE)
    starts <- grep("^\\s*test_that\\(", ln)
    calls <- which(grepl(pat, ln) & !grepl("^\\s*#", ln))
    for (c in calls) {
      s <- max(starts[starts <= c])
      key <- paste0("tests/testthat/", f, ":", s)
      found[[key]] <- c(found[[key]], c)
    }
  }
  vdir <- file.path(SRC1X, "vignettes")
  for (f in sort(list.files(vdir, pattern = "\\.Rmd$"))) {
    ln <- readLines(file.path(vdir, f), warn = FALSE)
    inchunk <- FALSE
    for (i in seq_along(ln)) {
      if (grepl("^```\\{r", ln[i])) { inchunk <- TRUE; next }
      if (grepl("^```\\s*$", ln[i])) { inchunk <- FALSE; next }
      if (inchunk && grepl(pat, ln[i]) && !grepl("^\\s*#", ln[i])) found[[paste0("vignettes/", f, ":", i)]] <- i
    }
  }
  found
}

check_coverage <- function(found, ids) {
  mapped <- names(COVERAGE)
  miss <- setdiff(names(found), mapped); stale <- setdiff(mapped, names(found))
  if (length(miss) || length(stale))
    stop("coverage table out of sync with the sources.\n  unmapped: ", paste(miss, collapse = ", "),
         "\n  stale: ", paste(stale, collapse = ", "))
  all_ids <- unique(unlist(c(COVERAGE, COVERAGE_RJ, lapply(COVERAGE_INDIRECT, `[[`, "cases"))))
  bad <- setdiff(all_ids, ids)
  if (length(bad)) stop("coverage refers to unknown case ids: ", paste(bad, collapse = ", "))
  invisible(TRUE)
}

test_titles <- function(file) {
  ln <- readLines(file.path(SRC1X, "tests", "testthat", file), warn = FALSE)
  idx <- grep("^\\s*test_that\\(", ln)
  vapply(idx, function(i) {
    m <- regmatches(ln[i], regexec("test_that\\(\\s*(?:desc\\s*=\\s*)?\"([^\"]*)\"", ln[i], perl = TRUE))[[1]]
    if (length(m) == 2) m[2] else {
      m2 <- regmatches(ln[i + 1], regexec("desc\\s*=\\s*\"([^\"]*)\"", ln[i + 1], perl = TRUE))[[1]]
      if (length(m2) == 2) m2[2] else "(unnamed)"
    }
  }, "")
}

# ---------------------------------------------------------------------- driver
run_all <- function() {
  cases <- if (is.null(ONLY)) CASES else Filter(function(cs) cs$id %in% ONLY, CASES)
  results <- list()
  for (cs in cases) {
    if (!is.null(cs$skip)) { say("[skip] %s: %s", cs$id, cs$skip); next }
    t0 <- proc.time()[["elapsed"]]
    r <- process_case(cs)
    say("[ok]   %-24s %-14s |q|=%-5d |p|=%-3d terms L/U = %s/%s  (%.1fs)", cs$id, r$info$status, r$info$n_q, r$info$n_p,
        r$info$terms_lower, r$info$terms_upper, proc.time()[["elapsed"]] - t0)
    results[[cs$id]] <- r
  }
  results
}

cpu_model <- function() {
  l <- tryCatch(readLines("/proc/cpuinfo"), error = function(e) character(0))
  m <- sub("^model name\\s*:\\s*", "", grep("^model name", l, value = TRUE))
  if (length(m)) m[1] else "unknown"
}
mem_gb <- function() {
  l <- tryCatch(readLines("/proc/meminfo"), error = function(e) character(0))
  k <- as.numeric(sub("[^0-9]*([0-9]+).*", "\\1", grep("^MemTotal", l, value = TRUE)))
  if (length(k)) round(k / 1024 / 1024, 1) else NA_real_
}

write_baseline <- function(results) {
  say("timing (median of %d runs) ...", REPS)
  cases <- list()
  for (cs in CASES) {
    r <- results[[cs$id]]
    if (is.null(r)) next
    tm <- time_case(cs, r$g, r$hreps)
    cases[[cs$id]] <- c(list(status = r$info$status, n_q = r$info$n_q, n_p = r$info$n_p,
                             terms_lower = if (is.na(r$info$terms_lower)) NULL else r$info$terms_lower,
                             terms_upper = if (is.na(r$info$terms_upper)) NULL else r$info$terms_upper),
                        lapply(tm, function(v) signif(v, 4)))
    say("[time] %-24s total %s s", cs$id, format(tm$total_s %||% tm$create_causalmodel_s))
  }
  doc <- list(schema = "bench-baseline/1",
              description = "causaloptim 1.1.0 timings per corpus case: median of 5 runs of elapsed wall-clock seconds (system.time) for create_causalmodel, create_linearcausalproblem, optimize_effect_2 and the two rcdd::scdd calls inside it (scdd_min = lower bound, scdd_max = upper bound). total_s = the sum of the first three. Error cases record the failing stage.",
              repetitions = REPS, statistic = "median elapsed seconds",
              machine = list(cpu = cpu_model(), logical_cores = parallel::detectCores(), memory_gb = mem_gb(),
                             os = paste(Sys.info()[c("sysname", "release")], collapse = " "),
                             R = R.version.string, platform = R.version$platform,
                             causaloptim = as.character(packageVersion("causaloptim")),
                             rcdd = as.character(packageVersion("rcdd")), igraph = as.character(packageVersion("igraph"))),
              generated = format(Sys.time(), "%Y-%m-%d %H:%M:%S %Z"),
              cases = cases)
  write_json_file(doc, BASELINE)
  invisible(doc)
}

read_baseline <- function() {
  if (!file.exists(BASELINE)) return(NULL)
  jsonlite::fromJSON(BASELINE, simplifyVector = FALSE)
}

fmt_ms <- function(s) if (is.null(s)) "" else sprintf("%.0f", 1000 * s)

write_docs <- function(results, found, baseline) {
  # The observation-regime cases of card X1 are written by corpus/tools/extract_x1.R; extract.R
  # neither rewrites nor counts them, but documents them so that a rerun keeps this section.
  X1_README <- c(
    "",
    "## Observation-regime cases (card X1)",
    "",
    "Four further cases test observation regimes for which 1.x has no input syntax (`spec/observation-regimes.md`). They are written by",
    "`Rscript corpus/tools/extract_x1.R` (deterministic; a second run is byte-identical), not by `extract.R`, and are not in the table above:",
    "",
    "| id | regime | terms L / U |",
    "|---|---|---|",
    "| `iv_bivariate` | `marginal`: Ramsahai's bivariate IV tables {P(X, Z), P(Y, Z)} | 10 / 10 |",
    "| `iv_experimental_arm` | `joint` plus the arm do(X = 1) observing Y | 4 / 4 |",
    "| `iv_missing_cell` | `missing_cells`: (X = 1, Y = 0, Z = 1) | 8 / 8 |",
    "| `iv_missing_x1_z1` | `missing_cells`: {X = 1, Z = 1} | 2 / 2 |",
    "",
    "Their `expected.json` has a subset of the keys above (`R`, `c0`, `q_variables`, `parameters`, `dual`, `bounds`, `observable_constraints`, `sampling`, `sample_points`, `extra_points`; `model.observation` names the regime) plus",
    "`reference`, which says how the data were made:",
    "",
    "* 1.x `create_causalmodel` and `create_linearcausalproblem` build the joint model.",
    "* The observable rows of `R` are replaced by the observed functionals, built in R independently of the Rust engine: a table cell is the sum",
    "  of the joint rows it pools within a stratum, and an arm cell is the 1.x `c0` of `p{O(V = v) = o}`.",
    "* 1.x `optimize_effect_2` runs on the result.",
    "* The missing-cell cases are also run through 1.x's own input, a `p.vals` subset, and give identical `R` and dual vertices.",
    "* At every sample point `p = M q` the exact LP optima (rcdd `lpcdd`) equal the bounds.",
    "",
    "Experimental-arm parameters carry `do` and the symbol form `p_Y_1__do_X_1` (`spec/observable-naming.md` §7). They have no 1.x timing",
    "baseline.")
  # ---- corpus/README.md
  rows <- character(0)
  for (cs in CASES) {
    r <- results[[cs$id]]
    if (is.null(r)) next
    b <- baseline$cases[[cs$id]]
    tot <- if (is.null(b)) "" else fmt_ms(b$total_s %||% b$create_causalmodel_s)
    rows <- c(rows, sprintf("| `%s` | %s | %d | %d | %s | %s | %s |", cs$id, paste(sprintf("`%s`", cs$source), collapse = "<br>"),
                            r$info$n_q, r$info$n_p,
                            if (is.na(r$info$terms_lower)) "error" else sprintf("%d / %d", r$info$terms_lower, r$info$terms_upper),
                            tot, if (r$info$status == "expected_error") "expected_error" else if (identical(cs$cobound, FALSE)) "ok (no .cobound)" else "ok"))
  }
  n_ok <- sum(vapply(results, function(r) r$info$status == "ok", TRUE))
  n_err <- sum(vapply(results, function(r) r$info$status == "expected_error", TRUE))
  readme <- c(
    "# corpus/ -- golden corpus extracted from causaloptim 1.1.0",
    "",
    "Reference data for every engine card (decision D10: the models of the 1.1.0 test suite are the benchmark and parity set).",
    "Generated by `corpus/tools/extract.R`; do not edit `corpus/cases/*` by hand. The separately maintained",
    "`corpus/sensitivity/` directory contains hand-authored X2 cases and is not a 1.x baseline or timing set.",
    "",
    "The X2 E5 corpus test is `cargo test -p co-bounds --test sensitivity_corpus`. Each `.points.json` names its companion",
    "`.cobound` and gives exact rational data and parameter values with either exact bounds or infeasibility. The defier case",
    "uses X(0)=1, X(1)=0, Y(0)=Y(1)=0: the observed deterministic strata force every compatible type to be a defier, so",
    "the point is infeasible below delta=1; at delta=1 both outcome potential values are observed and the ATE is 0. Delta=2",
    "is infeasible because it is outside the declared range. These are hand-derived checks, not 1.x output.",
    "",
    "`corpus/relaxation/` (card X3) holds Bellot's (2026) graphs outside the Sachs et al. class: hand-written drawn models",
    "and 1.x reference data on the merged model (`corpus/tools/extract_x3.R`; see `corpus/relaxation/README.md`). They are",
    "not in the 1.x baseline or timing set. `corpus/sharpness-labels.json` gives the expected guarantee label of every corpus",
    "model (`cargo test -p co-bounds --test sharpness_labels`).",
    "",
    sprintf("* **%d cases** (%d `ok`, %d `expected_error`); %d have a `.cobound` file.", length(results), n_ok, n_err,
            sum(vapply(CASES, function(cs) !is.null(results[[cs$id]]) && !identical(cs$cobound, FALSE), TRUE))),
    "* `corpus/cases/<id>.cobound` -- the model as a `.cobound` v1 project file (`spec/cobound.schema.json`); `sides` is the 1.x `leftside` attribute, latent sets come from the `Ul`/`Ur` nodes.",
    "* `corpus/cases/<id>.expected.json` -- exact reference data (see below).",
    "* `bench/baseline-1.1.0.json` -- median-of-5 timings and machine information.",
    "* `corpus/coverage.md` -- every `test_that` block / vignette call that builds a model, mapped to case ids.",
    "",
    "## Regenerating and verifying",
    "",
    "```sh",
    "Rscript corpus/tools/extract.R                 # cases + timings + docs (about 10 minutes with the timings)",
    "Rscript corpus/tools/extract.R --skip-timing   # cases + docs only; keeps bench/baseline-1.1.0.json",
    "Rscript corpus/tools/extract.R --only=iv_ate   # a subset (docs then list only that subset)",
    "",
    "uv venv .venv && uv pip install --python .venv/bin/python jsonschema     # once",
    ".venv/bin/python spec/tools/validate.py corpus/cases/*.cobound          # schema + normative checks",
    ".venv/bin/python corpus/tools/verify.py                                  # exact check from the JSON alone (no R)",
    "Rscript corpus/tools/verify.R                                             # agreement with 1.x interpret_bounds to 1e-9",
    "```",
    "",
    "Needs causaloptim 1.1.0, rcdd and igraph installed in R, and the 1.1.0 checkout (tests and vignettes are scanned for the coverage",
    "table) at `$CAUSALOPTIM_1X` (default `/home/micsac/Code/causaloptim`). A second run produces byte-identical `corpus/cases/*`;",
    "only `bench/baseline-1.1.0.json` and the time column of the table below change.",
    "",
    "## `expected.json`",
    "",
    "| Key | Content |",
    "|---|---|",
    "| `versions` | causaloptim, rcdd, igraph and R versions |",
    "| `query` | the 1.x effect string and constraint strings |",
    "| `model` | variables with levels and 1.x side, latent nodes, `.cobound` file name (or why there is none) |",
    "| `rightvars`, `condvars` | the 1.x `prob.form` order (the first right variable varies fastest in the parameter order) |",
    "| `parameters` | 1.x parameter names in order, with the F2 observable symbol (`p_X_1_Y_0__Z_1`), display form and structured `event`/`given` |",
    "| `response_functions` | per variable: parents and every response function (index, table) |",
    "| `q_variables` | the 1.x response-function variables `q<i>_<j>...` in column order of `R`, with the response index of each right variable |",
    "| `R_matrix`, `R`, `c0`, `iqR`, `iqb` | `R_matrix` is the counterfactual constraint matrix of the model (normalisation row first); `R`, `c0` are the linear-problem matrices; exact rationals as strings; `iqR`/`iqb` are `null` (1.1.0 never sets them) |",
    "| `dual.min`, `dual.max` | the dual H-representation exactly as `opt_effect()` builds it (rcdd format `[linearity, b, -a]`), and its vertices in scdd order; `min` gives the lower bound, `max` the upper bound |",
    "| `bounds` | `lower` (max of terms) and `upper` (min of terms); each term is `{constant, coefficients{symbol: rational}}` derived from the exact vertices; `printed_1x` and `expressions_1x` are the strings 1.x prints (cross-check only) |",
    "| `observable_constraints` | rows `sum coefficients*p (eq / le) bound` of `create_causalmodel()`, flagged `listed_1x` when 1.x prints them, plus the numeric `a`, `b`, `l` |",
    "| `sampling`, `sample_points` | 20 seeded points from `sample_distribution_rational()`; per point the exact `p` (in `parameters` order), `lower`, `upper` (rcdd rational arithmetic), the 0-based indices of the active terms and an exact feasibility flag |",
    "| `extra_points` | named points: published data (RJ paper 5.1, 5.2) with the published rounded bounds, and an infeasible point for `iv_ate` |",
    "| `redundant_variant`, `legacy_check` | `redundant = TRUE` gives the same term sets; the old `MIV-bounds-result.RData` agrees numerically |",
    "| `expected_error` | for `expected_error` cases: failing stage, 1.x message and note; no bounds are recorded |",
    "",
    "Term order is scdd's; consumers must compare terms as sets. A term is `constant + sum coefficients[symbol] * p[symbol]`.",
    "",
    "## Cases",
    "",
    "|q| = columns of `R` (response-function variables), |p| = observable parameters, L/U = number of lower / upper terms,",
    "time = 1.1.0 `create_causalmodel` + `create_linearcausalproblem` + `optimize_effect_2`, median of 5 runs, in ms (machine in `bench/baseline-1.1.0.json`).",
    "",
    "<!-- cases-table:begin -->",
    "| id | source | \\|q\\| | \\|p\\| | terms L / U | time (ms) | status |",
    "|---|---|---|---|---|---|---|",
    rows,
    "<!-- cases-table:end -->",
    "",
    "## Notes",
    "",
    "* **Expected errors.** `iv_med_implicit` and `med_xleft_implicit` are the two known 1.x path-completion failures (note: \"1.x path-completion inconsistency; 2.0 must succeed\"); `iv_med_explicit` and `med_xleft_explicit` are their explicitly nested equivalents. `iv_treated_nonlinear` and `iv_contaminated` are rejected by 1.x for a good reason (the objective is not linear in the DAG); they are recorded so that 2.0 reports a diagnostic instead of a wrong bound.",
    "* **No `.cobound`.** `interventional_direct` (latent response variables `Am`, `Ay` with edited response functions) and `meas_error_outcome` (latent outcome `Y`) cannot be written in `.cobound` 1.0, which observes every declared variable. Their 1.x reference data are still recorded; co-bounds runs them from fixtures in `crates/co-bounds/tests/data` that use the `.cobound` 1.1 `marginal` observation regime (card X1).",
    "* **Latent nodes with one child** (`Ul -+ Z`) have no effect on the model and are dropped from `latent_sets`.",
    "* **Outcome-dependent sampling** cases use `observation: {regime: \"selection\", condition: {S: 1}}` (card X1, `spec/observation-regimes.md` §4: the selected cells are known population probabilities, exactly as 1.x).",
    "* **Graph files.** `test-graphs/*.RData|rds` are checked to describe the same graph as the case they are listed with (`unconfounded_xy`, `confounded_xy`, `iv_ate`, `med_total`, `two_ivs`); `MIV-bounds-result.RData` is the old result checked against `two_ivs` (`legacy_check`).",
    "* **Not run in the 1.1.0 test suite.** `iv_z4`, `iv_single_z1` (vignette chunk `eval = FALSE`) are included because the vignette builds them.",
    "* **Differential cases.** `diff-<n>.*` are not written by this script: they are the triaged discrepancies of the differential run against 1.1.0 (card E6), built by `corpus/tools/diff_cases.py` from `corpus/tools/diff_cases.json` and described in `spec/reports/differential.md`. Their `expected.json` has an extra `differential` block (class, root cause, the original 1.x outcome, and the 1.x reference run used). The counts above cover the cases of this script only.")
  skipped <- Filter(function(cs) !is.null(cs$skip), CASES)
  if (length(skipped)) readme <- c(readme, vapply(skipped, function(cs) sprintf("* **Listed, not run: `%s`** -- %s", cs$id, cs$skip), ""))
  readme <- c(readme, X1_README)
  writeLines(readme, file.path(ROOT, "corpus", "README.md"))

  # ---- corpus/coverage.md
  cov <- c("# Coverage of causaloptim 1.1.0 model-building calls",
           "",
           "Every `test_that` block in `tests/testthat/` and every vignette code line that calls `analyze_graph()`, `create_causalmodel()` or",
           "`create_linearcausalproblem()`, mapped to the corpus case ids. `corpus/tools/extract.R` scans the sources and stops if this table",
           "(`COVERAGE` in `corpus/tools/cases.R`) and the scan disagree, so an unmapped call cannot go unnoticed.",
           "",
           sprintf("Scan: %d blocks/lines found, %d mapped, 0 unmapped.", length(found), sum(names(found) %in% names(COVERAGE))),
           "")
  for (f in c("test-known-bounds.R", "test-certification.R", "test-check-linearity.R", "test-inequalities.R", "test-processing.R")) {
    ttl <- test_titles(f)
    ln <- grep("^\\s*test_that\\(", readLines(file.path(SRC1X, "tests", "testthat", f), warn = FALSE))
    cov <- c(cov, sprintf("## tests/testthat/%s", f), "", "| line | `test_that` block | calls (lines) | cases |", "|---|---|---|---|")
    for (i in seq_along(ln)) {
      key <- sprintf("tests/testthat/%s:%d", f, ln[i])
      calls <- found[[key]]
      ind <- Filter(function(z) identical(z$key, key), COVERAGE_INDIRECT)
      cases <- if (!is.null(calls)) COVERAGE[[key]] else if (length(ind)) ind[[1]]$cases else NULL
      note <- if (is.null(calls) && length(ind)) paste0(" (indirect: ", ind[[1]]$note, ")") else if (is.null(calls)) " (no model-building call)" else ""
      cov <- c(cov, sprintf("| %d | %s | %s | %s%s |", ln[i], ttl[i], if (is.null(calls)) "none" else paste(calls, collapse = ", "),
                            if (length(cases)) paste(sprintf("`%s`", cases), collapse = ", ") else "-", note))
    }
    cov <- c(cov, "")
  }
  cov <- c(cov, "## tests/testthat/test-server.R", "",
           "No block calls the three functions directly (the shiny `testServer` blocks reach `analyze_graph()` through `optimizeGraph()`). The blocks that build and solve a model:",
           "", "| block | note | cases |", "|---|---|---|")
  for (z in COVERAGE_INDIRECT) if (grepl("test-server", z$key)) cov <- c(cov, sprintf("| `%s` %s | %s | %s |", z$key, z$desc, z$note, paste(sprintf("`%s`", z$cases), collapse = ", ")))
  cov <- c(cov, "", "The other blocks of `test-server.R` test graph and query parsing and the input checks; their query strings are covered by `spec/syntax-inventory.md`.", "",
           "## Other blocks that exercise corpus models without a direct call", "")
  for (z in COVERAGE_INDIRECT) if (!grepl("test-server", z$key)) cov <- c(cov, sprintf("* `%s` (%s): %s Cases: %s.", z$key, z$desc, z$note, paste(sprintf("`%s`", z$cases), collapse = ", ")))
  cov <- c(cov, "", "## vignettes/", "", "| file:line | cases |", "|---|---|")
  for (k in names(COVERAGE)) if (grepl("^vignettes", k)) cov <- c(cov, sprintf("| `%s` | %s |", k, paste(sprintf("`%s`", COVERAGE[[k]]), collapse = ", ")))
  cov <- c(cov, "", "`vignettes/example-code.Rmd:55`, `:69`, `:83` are in a chunk with `eval = FALSE` (\"takes a few minutes\" in 0.7; seconds in 1.1.0) and are included.", "",
           "## RJ paper (`refs/jonzon2023-rjournal.md`, not part of the repository)", "", "| line | cases |", "|---|---|")
  for (k in names(COVERAGE_RJ)) cov <- c(cov, sprintf("| `%s` | %s |", k, paste(sprintf("`%s`", COVERAGE_RJ[[k]]), collapse = ", ")))
  cov <- c(cov, "", "Line 454 is the schematic description of the `analyze_graph` workflow (no model). Sections 5.1 (mediation) and 5.2 (Mendelian randomization) are the cases `rj_med_*` and `mr_ternary_iv`, with the published data as `extra_points`.", "",
           "## Case -> sources", "", "| case | sources |", "|---|---|")
  for (cs in CASES) cov <- c(cov, sprintf("| `%s` | %s |", cs$id, paste(sprintf("`%s`", cs$source), collapse = ", ")))
  writeLines(cov, file.path(ROOT, "corpus", "coverage.md"))
}

main <- function() {
  say("causaloptim %s, rcdd %s, igraph %s", packageVersion("causaloptim"), packageVersion("rcdd"), packageVersion("igraph"))
  found <- scan_calls()
  check_coverage(found, vapply(CASES, `[[`, "", "id"))
  say("coverage scan: %d blocks/lines with model-building calls, all mapped", length(found))
  results <- run_all()
  baseline <- if (SKIP_TIMING || !is.null(ONLY)) read_baseline() else write_baseline(results)
  if (is.null(baseline)) baseline <- list(cases = list())
  write_docs(results, found, if (!is.null(baseline$cases)) baseline else list(cases = list()))
  say("done: %d cases written to %s", length(results), OUTDIR)
}
if (!isTRUE(getOption("corpus.extract.no_main"))) main()   # extract_x3.R sources the functions only
