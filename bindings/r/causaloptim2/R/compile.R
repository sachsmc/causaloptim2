#' Compile a model into the LP problem
#'
#' Compilation is the cheap first stage: response types, the `P` matrix, the objective `alpha`, the
#' dual H-representation and the Conditions are all computed, but no vertex is enumerated. Use
#' it for methodologists' intermediates (`spec/api.md` §6) and for live diagnostics.
#'
#' @param m A `co_model`.
#' @param hyperarc Use the hyperarc encoding (`|H| <= |R|` LP variables). Not available in this
#'   build: the encoding is card P3.
#' @param merge_columns Merge identical columns of `[P; B; alpha]` (the merged problem is the one
#'   solved by default).
#' @return A `co_problem`.
#' @seealso [response_types()], [p_matrix()], [objective()], [lp()], [solve()]
#' @export
compile_model <- function(m, hyperarc = FALSE, merge_columns = TRUE) {
  .co_check_model(m)
  if (isTRUE(hyperarc)) {
    .co_abort(list(list(
      code = "B301", severity = "error",
      message = "the hyperarc encoding is not available in this build (card P3); use hyperarc = FALSE"
    )))
  }
  res <- .co_call("compile",
    model = m$json,
    options = list(merge_columns = isTRUE(merge_columns), hyperarc = FALSE)
  )
  structure(
    list(model = m, compile = res, options = list(hyperarc = FALSE, merge_columns = isTRUE(merge_columns))),
    class = "co_problem"
  )
}

#' @export
print.co_problem <- function(x, ...) {
  c <- x$compile
  cat("<co_problem>", c$model_hash, "\n")
  cat("  sides: left {", paste(unlist(c$sides$left), collapse = ", "), "}",
    " right {", paste(unlist(c$sides$right), collapse = ", "), "}",
    " (", c$side_origin, ")\n",
    sep = ""
  )
  if (!is.null(c$query_expanded)) cat("  query (expanded):", c$query_expanded, "\n")
  cat("  response types:", c$sizes$n_response_types,
    " | columns:", c$sizes$n_columns_merged,
    " (unmerged", c$sizes$n_columns_full, ")",
    " | observables:", c$sizes$n_observables, "\n", sep = ""
  )
  cat("  sharpness:", paste(unlist(c$sharpness_reasons), collapse = ", "), "\n")
  invisible(x)
}

#' Check a model
#'
#' Runs the graph and Condition checks (Conditions 1–4 for the chosen partition, `OnlyR` for
#' each probability, latent sets that span the sides) without enumerating vertices. The
#' diagnostics are returned as a data frame and errors are **not** raised, so this is usable for
#' live validation while editing.
#'
#' @param m A `co_model`.
#' @param merge_columns Merge identical columns before checking (rarely matters).
#' @return A list with `ok`, `diagnostics` (data frame), `sides`, `size` and `only_r`.
#' @export
check_model <- function(m, merge_columns = TRUE) {
  .co_check_model(m)
  req <- .co_call_raw("check", list(model = m$json, options = list(merge_columns = isTRUE(merge_columns))))
  df <- .co_diagnostics_df(req$result$diagnostics)
  list(
    ok = !any(df$severity == "error"),
    diagnostics = df,
    sides = list(left = as.character(unlist(req$result$sides$left)), right = as.character(unlist(req$result$sides$right))),
    size = req$result$size,
    only_r = req$result$only_r
  )
}

#' @keywords internal
.co_call_raw <- function(op, args) {
  txt <- jsonlite::toJSON(c(list(op = op), args), auto_unbox = TRUE, null = "null", digits = NA)
  out <- jsonlite::fromJSON(co_api(as.character(txt)), simplifyVector = FALSE)
  if (!isTRUE(out$ok)) {
    .co_abort(out$diagnostics)
  }
  out
}

#' Side partition of a model
#'
#' @param m A `co_model`.
#' @param alternatives Also list the admissible alternative partitions (smallest first, at most
#'   64), each with its estimated size.
#' @return A list with `left`, `right` and `origin`; with `alternatives = TRUE`, also
#'   `alternatives`, a data frame of partitions and their estimated `n_response_types`.
#' @export
sides <- function(m, alternatives = FALSE) {
  .co_check_model(m)
  c <- .co_call("compile",
    model = m$json,
    options = list(merge_columns = TRUE, alternatives = isTRUE(alternatives))
  )
  out <- list(
    left = as.character(unlist(c$sides$left)),
    right = as.character(unlist(c$sides$right)),
    origin = c$side_origin
  )
  if (isTRUE(alternatives)) {
    alts <- c$alternatives %||% list()
    out$alternatives <- data.frame(
      left = vapply(alts, function(a) paste(unlist(a$left), collapse = ","), character(1)),
      right = vapply(alts, function(a) paste(unlist(a$right), collapse = ","), character(1)),
      n_right = vapply(alts, function(a) length(unlist(a$right)), integer(1)),
      stringsAsFactors = FALSE
    )
  }
  out
}

#' The model actually used
#'
#' After side assignment the engine imposes worst-case confounding within each side. This
#' returns what was used: the sides, the drawn latent sets, the latent sets added, the number of
#' response types and observables, and the sharpness consequence (`spec/proposal.md` A4).
#'
#' @param m A `co_model`.
#' @return A list mirroring the `model_used` member of the bound result.
#' @export
model_used <- function(m) {
  .co_check_model(m)
  c <- .co_call("compile", model = m$json, options = list(merge_columns = TRUE))
  c$model_used
}

#' Estimated problem size
#'
#' `|q|` (right-side response types) and `|p|` (observable probabilities) before compiling.
#'
#' @param m A `co_model`.
#' @return A list with `n_response_types`, `log10_response_types`, `n_observables`,
#'   `per_variable` and `complexity`.
#' @export
model_size <- function(m) {
  .co_check_model(m)
  c <- .co_call("compile", model = m$json, options = list(merge_columns = TRUE))
  c$size
}

# ------------------------------------------------------------------ intermediates

#' Response types of a compiled problem
#'
#' One row per (merged) right-side response type: its code name, the familiar label where one
#' exists (`X:complier Y:never-taker`), its 1.x `q` name, the merged column it belongs to, and
#' one column per right-side variable giving the index of its response function. The response
#' function tables themselves (one per variable) are attached as the `functions` attribute.
#'
#' @param problem A `co_problem` from [compile_model()].
#' @return A data frame with one row per response type. The `functions` attribute is a list with
#'   one entry per right-side variable: its name, its parents and the table of its response
#'   functions.
#' @export
response_types <- function(problem) {
  .co_check_problem(problem)
  rt <- problem$compile$response_types
  types <- rt$types %||% list()
  vars <- vapply(rt$variables %||% list(), function(v) as.character(v$variable), character(1))
  out <- data.frame(
    name = vapply(types, function(t) as.character(t$name), character(1)),
    label = vapply(types, function(t) as.character(t$name), character(1)),
    name_1x = vapply(types, function(t) as.character(t$name_1x %||% NA_character_), character(1)),
    merged_column = vapply(types, function(t) as.integer(t$merged_column) + 1L, integer(1)),
    stringsAsFactors = FALSE
  )
  for (i in seq_along(vars)) {
    out[[vars[i]]] <- vapply(types, function(t) as.integer(unlist(t$functions)[i]) + 1L, integer(1))
  }
  attr(out, "functions") <- rt$variables
  out
}

#' The `P` matrix of a compiled problem
#'
#' `p = P q` (Prop. 2 of Sachs et al. 2023). `type = "P"` is the 0/1 matrix over the merged
#' columns; `"Pstar"` is `LambdaP` with the conditioning-side marginals as entries (symbolic); and
#' `"Lambda"` is the diagonal `Lambda`.
#'
#' @param problem A `co_problem`.
#' @param type `"P"`, `"Pstar"` or `"Lambda"`.
#' @param exact Return `gmp::bigq`/character rationals instead of doubles (`"Pstar"` and
#'   `"Lambda"` are symbolic and always character).
#' @return A matrix: numeric for `"P"`, character for `"Pstar"`, and the diagonal matrix `Lambda`
#'   (left-side marginals on the diagonal, named by observable) for `"Lambda"`.
#' @export
p_matrix <- function(problem, type = c("P", "Pstar", "Lambda"), exact = FALSE) {
  .co_check_problem(problem)
  type <- match.arg(type)
  c <- problem$compile
  p <- c$P
  rows <- as.character(unlist(p$rows))
  cols <- as.character(unlist(p$columns))
  nr <- length(rows)
  nc <- length(cols)
  m <- matrix(0, nr, nc, dimnames = list(rows, cols))
  if (length(p$entries)) {
    for (e in p$entries) {
      m[e[[1]] + 1L, e[[2]] + 1L] <- 1
    }
  }
  if (type == "P") {
    if (isTRUE(exact)) {
      .co_need_gmp()
      return(gmp::as.bigq(m))
    }
    return(m)
  }
  lam <- c$Lambda
  blocks <- lam$row_block
  marg <- as.character(unlist(lam$left_marginals))
  if (type == "Lambda") {
    out <- matrix("0", nr, nr, dimnames = list(rows, rows))
    for (i in seq_len(nr)) {
      b <- blocks[[i]]
      if (!is.null(b)) out[i, i] <- marg[b + 1L]
    }
    return(out)
  }
  out <- matrix("0", nr, nc, dimnames = list(rows, cols))
  for (j in seq_len(nc)) {
    for (i in which(m[, j] != 0)) {
      b <- blocks[[i]]
      out[i, j] <- if (is.null(b)) "1" else marg[b + 1L]
    }
  }
  out
}

#' The objective of a compiled problem
#'
#' The query as a linear form in the response-type probabilities: `alpha'q + c0` (Corollary 1).
#'
#' @param problem A `co_problem`.
#' @param exact Return `gmp::bigq` instead of doubles.
#' @param full Use the unmerged columns (one entry per response type) instead of the merged
#'   columns.
#' @return A list with `constant`, `alpha` (named by column), `total` (`alpha + constant`, the
#'   query value as a function of `q`) and `terms` (the atomic probabilities and their
#'   indicators).
#' @export
objective <- function(problem, exact = FALSE, full = FALSE) {
  .co_check_problem(problem)
  o <- if (isTRUE(full)) problem$compile$objective_full else problem$compile$objective
  if (is.null(o)) {
    return(NULL)
  }
  cols <- if (isTRUE(full)) {
    as.character(unlist(problem$compile$P_full$columns))
  } else {
    as.character(unlist(problem$compile$column_names))
  }
  # The engine's alpha already includes the constant, using sum(q) = 1.
  total <- .co_num_map(stats::setNames(o$alpha, cols), exact = exact)
  c0 <- .co_num_map(stats::setNames(list(o$constant), "constant"), exact = exact)
  alpha <- total - c0[[1]]
  terms <- lapply(o$terms, function(t) {
    list(
      coefficient = .co_num(list(t$coefficient), exact)[[1]],
      probability = as.character(t$probability),
      indicator = as.integer(unlist(t$indicator))
    )
  })
  list(constant = c0[[1]], alpha = alpha, total = total, terms = terms)
}

#' The LP of a compiled problem
#'
#' The primal bounds LP in exact rationals: minimise (lower) or maximise (upper) `alpha'q` subject to
#' `q >= 0`, `1'q = 1`, `P q = p` and the constraint rows `B q (rel) d`. The right-hand side of
#' `P q = p` is symbolic in the observables, which is why `b_eq` is a character vector of
#' rationals and observable symbols (see `b_eq_kind`). The objective coefficients include the
#' query's constant, folded into each coefficient using `1'q = 1`. The `b_eq_parameters` and
#' `b_ineq_parameters` lists carry the named parameter coefficients to add to each RHS constant.
#' Empty exact matrices remain character matrices
#' to preserve their zero-row dimensions (gmp cannot represent a 0-by-n matrix).
#'
#' @param problem A `co_problem`.
#' @param exact Return `gmp::bigq` matrices instead of double matrices.
#' @param side `"lower"` or `"upper"`.
#' @return A list with `A_eq`, `b_eq`, `b_eq_kind`, `A_ineq`, `b_ineq`, `objective`, `sense`,
#'   `variable_names`, `row_names`, `constraint_rows`, `observables` and parameter coefficients.
#' @export
lp <- function(problem, exact = FALSE, side = c("lower", "upper")) {
  .co_check_problem(problem)
  side <- match.arg(side)
  out <- .co_call("lp", model = problem$model$json, side = side,
                  options = problem$options[c("merge_columns")])
  var_names <- as.character(unlist(out$variable_names))
  out$A_eq <- .co_char_matrix(out$A_eq, var_names)
  out$A_ineq <- .co_char_matrix(out$A_ineq, var_names)
  if (isTRUE(exact)) {
    .co_need_gmp()
    # gmp drops the column dimension on a 0-row matrix; keep that case as
    # an empty character matrix rather than returning a wrongly shaped 0x0.
    if (nrow(out$A_eq)) out$A_eq <- gmp::as.bigq(out$A_eq)
    if (nrow(out$A_ineq)) out$A_ineq <- gmp::as.bigq(out$A_ineq)
  } else {
    to_numeric <- function(a) matrix(.co_rat_to_double(a), nrow(a), ncol(a), dimnames = dimnames(a))
    out$A_eq <- to_numeric(out$A_eq)
    out$A_ineq <- to_numeric(out$A_ineq)
  }
  out$b_eq <- as.character(unlist(out$b_eq))
  out$b_eq_kind <- as.character(unlist(out$b_eq_kind))
  out$b_ineq <- as.character(unlist(out$b_ineq))
  out$b_eq_parameters <- lapply(out$b_eq_parameters, .co_num_map, exact = exact)
  out$b_ineq_parameters <- lapply(out$b_ineq_parameters, .co_num_map, exact = exact)
  out$objective <- .co_num_map(stats::setNames(as.list(unlist(out$objective)), var_names), exact = exact)
  out$variable_names <- var_names
  out$row_names <- as.character(unlist(out$row_names))
  out$observables <- as.character(unlist(out$observables))
  out
}

#' @keywords internal
.co_char_matrix <- function(rows, var_names) {
  nr <- length(rows)
  if (nr == 0L) {
    return(matrix(character(0), 0L, length(var_names), dimnames = list(NULL, var_names)))
  }
  matrix(as.character(unlist(rows)), nrow = nr, byrow = TRUE,
         dimnames = list(NULL, var_names))
}

#' Dual vertices of a compiled problem
#'
#' Enumerates the dual polyhedron of one side and reports its vertices with the bound term each
#' maps to (before pruning). This solves the model, so it is the expensive intermediate.
#'
#' @param problem A `co_problem`.
#' @param side `"lower"` or `"upper"`.
#' @param exact Return `gmp::bigq` matrices instead of doubles.
#' @return A list with `coordinates` (the dual coordinate names: `"1"`, the observables and
#'   `"constraint <i>"`), `vertices` (a matrix, one row per vertex), `term_of_vertex` and
#'   `hrep` (the H-representation in rcdd layout).
#' @export
dual_vertices <- function(problem, side = c("lower", "upper"), exact = TRUE) {
  .co_check_problem(problem)
  side <- match.arg(side)
  m <- matrices(problem)
  d <- m$dual[[side]]
  coords <- as.character(unlist(d$coordinates))
  v <- d$vertices
  mat <- if (length(v)) {
    matrix(as.character(unlist(v)), ncol = length(coords), byrow = TRUE,
           dimnames = list(NULL, coords))
  } else {
    matrix(character(), 0, length(coords), dimnames = list(NULL, coords))
  }
  if (isTRUE(exact)) {
    .co_need_gmp()
    mat <- gmp::as.bigq(mat)
  } else {
    mat <- matrix(.co_rat_to_double(mat), nrow = nrow(mat), dimnames = dimnames(mat))
  }
  list(
    coordinates = coords,
    vertices = mat,
    term_of_vertex = as.integer(unlist(d$term_of_vertex)),
    hrep = d$hrep,
    rays = d$rays,
    lines = d$lines
  )
}

#' Everything about a compiled problem
#'
#' Solves the model and returns every intermediate in one list (the `matrices` JSON of the CLI):
#' response types, `P` and `P*`, `Lambda`, alpha, the constraint rows, both dual H-representations with
#' their vertices and the vertex → term map, and the observable H-representation.
#'
#' @param problem A `co_problem`.
#' @return A list; see `causaloptim2 matrices --format json`.
#' @export
explain <- function(problem) {
  .co_check_problem(problem)
  matrices(problem)
}

#' @keywords internal
matrices <- function(problem) {
  .co_check_problem(problem)
  .co_call("matrices", model = problem$model$json, options = problem$options[c("merge_columns")])
}

#' @keywords internal
.co_check_problem <- function(problem) {
  if (!inherits(problem, "co_problem")) {
    stop("`problem` must be a co_problem (see compile_model())", call. = FALSE)
  }
  invisible(problem)
}

# ------------------------------------------------------------------ query utilities

#' Parse a query
#'
#' @param text A query string.
#' @param model Optional `co_model`, used to resolve variable names.
#' @return A list with `canonical` (the canonical text), `ast` (the typed syntax tree as nested
#'   lists), `resolved` and `diagnostics` (a data frame).
#' @export
parse_query <- function(text, model = NULL) {
  .co_parse(text, "query", model)
}

#' Parse a constraint
#'
#' @param text A constraint string.
#' @param model Optional `co_model`, used to resolve variable names.
#' @return As [parse_query()].
#' @export
parse_constraint <- function(text, model = NULL) {
  .co_parse(text, "constraint", model)
}

#' @keywords internal
.co_parse <- function(text, start, model = NULL) {
  req <- list(op = "parse", text = as.character(text), start = start)
  if (!is.null(model)) {
    .co_check_model(model)
    req$model <- model$json
  }
  out <- .co_call_raw("parse", req[-1])
  out$result$diagnostics <- .co_diagnostics_df(out$result$diagnostics)
  out$result
}

#' Canonical form of a query
#'
#' `print(parse(x))`: the canonical spelling of a query string (`spec/query-language.md` §8).
#'
#' @param text A query string.
#' @return A string.
#' @export
canonical_query <- function(text) {
  out <- parse_query(text)
  if (is.null(out$canonical)) {
    .co_abort(lapply(seq_len(nrow(out$diagnostics)), function(i) as.list(out$diagnostics[i, ])))
  }
  out$canonical
}

#' Expanded form of the query of a model
#'
#' Shorthand expansion plus path completion (parent-normal form); the string the engine stores
#' as `query_expanded`.
#'
#' @param m A `co_model`.
#' @return A string.
#' @export
expand_query <- function(m) {
  .co_check_model(m)
  c <- .co_call("compile", model = m$json, options = list(merge_columns = TRUE))
  c$query_expanded
}

#' Admissibility (`OnlyR`) of the query of a model
#'
#' @param m A `co_model`.
#' @return A data frame with one row per probability: `path`, `term`, `text`, `expanded`,
#'   `holds` (the `OnlyR` decision) and `syntactic` (the paper's syntactic Conditions 5–6).
#' @export
check_query <- function(m) {
  .co_check_model(m)
  c <- .co_call("compile", model = m$json, options = list(merge_columns = TRUE))
  rows <- lapply(c$only_r, function(p) {
    data.frame(
      path = as.character(p$path), term = as.integer(p$term) + 1L,
      text = as.character(p$text), expanded = as.character(p$expanded),
      holds = isTRUE(p$holds), syntactic = isTRUE(p$syntactic),
      stringsAsFactors = FALSE
    )
  })
  if (!length(rows)) {
    return(data.frame(
      path = character(), term = integer(), text = character(), expanded = character(),
      holds = logical(), syntactic = logical()
    ))
  }
  do.call(rbind, rows)
}

#' Intervention paths of the query
#'
#' For each counterfactual event of the query, the entries of the interventional matrix `A`
#' (`spec/query-language.md` §5.2, Lean `Query.hEval`): the variable, the directed path from it
#' to the event's outcome, and the level it is forced to. The path is written from the forced
#' variable to the outcome (`"X -> M -> Y"`).
#'
#' @param m A `co_model`.
#' @return A data frame with `term` (index of the probability in the query), `event` (index of
#'   the event inside the probability), `variable`, `path` and `level`.
#' @export
intervention_paths <- function(m) {
  .co_check_model(m)
  q <- parse_query(m$document$query %||% "", m)
  if (is.null(q$ast)) {
    .co_abort(q$diagnostics)
  }
  ed <- edges(m)
  parents <- split(ed$from, ed$to)
  args_of <- function(term) {
    out <- list()
    for (a in term$args %||% list()) {
      if (identical(a$type, "set")) {
        out[[as.character(a$var$name)]] <- list(kind = "set", level = as.integer(a$level$value))
      } else if (identical(a$type, "nested")) {
        out[[as.character(a$var$name)]] <- list(kind = "nested", term = a)
      }
    }
    out
  }
  # All simple directed paths (ancestor, ..., outcome), top-down.
  all_paths <- function(outcome) {
    acc <- list()
    rec <- function(node, prefix) {
      pa <- parents[[node]] %||% character(0)
      if (!length(pa)) {
        acc[[length(acc) + 1L]] <<- c(node, prefix)
        return(invisible(NULL))
      }
      for (p in pa) rec(p, c(node, prefix))
      invisible(NULL)
    }
    rec(outcome, character(0))
    acc
  }
  entries_for <- function(term) {
    outcome <- as.character(term$var$name)
    acc <- list()
    for (p in all_paths(outcome)) {
      # p = u_m, ..., u_0 (from the candidate forced variable to the outcome)
      m_len <- length(p)
      if (m_len < 2L) next
      ctx <- args_of(term)
      cut <- FALSE
      for (j in seq_len(m_len - 1L)) {
        u <- p[m_len - j + 1L] # u_1 .. u_{m-1} walking up from the outcome
        a <- ctx[[u]]
        if (!is.null(a) && identical(a$kind, "set")) {
          cut <- TRUE
          break
        }
        if (!is.null(a) && identical(a$kind, "nested")) ctx <- args_of(a$term)
      }
      if (cut) next
      l <- p[1]
      a <- ctx[[l]]
      if (is.null(a) || !identical(a$kind, "set")) next
      acc[[length(acc) + 1L]] <- list(
        variable = l, path = paste(p, collapse = " -> "), level = a$level
      )
    }
    acc
  }
  acc <- list()
  ti <- 0L
  for (t in q$ast$expr$terms %||% list()) {
    f <- t$body$factor
    if (is.null(f) || !identical(f$type, "prob")) next
    ti <- ti + 1L
    for (ei in seq_along(f$events)) {
      ev <- f$events[[ei]]
      if (!identical(ev$type, "counterfactual")) next
      for (e in entries_for(ev$term)) {
        acc[[length(acc) + 1L]] <- data.frame(
          term = ti, event = ei, variable = e$variable, path = e$path,
          level = e$level, stringsAsFactors = FALSE
        )
      }
    }
  }
  if (!length(acc)) {
    return(data.frame(
      term = integer(), event = integer(), variable = character(), path = character(),
      level = integer()
    ))
  }
  do.call(rbind, acc)
}

#' Query shorthands
#'
#' The shorthand expansions of `spec/query-language.md` §4.3.
#'
#' @return A data frame with `name`, `arguments`, `expansion` and `options`.
#' @export
shorthands <- function() {
  data.frame(
    name = c("ATE", "CDE", "NDE", "NIE", "PNS"),
    arguments = c(
      "X -> Y",
      "X -> Y | M1 = m1, ..., Mk = mk",
      "X -> Y via M1, ..., Mk",
      "X -> Y via M1, ..., Mk",
      "X -> Y"
    ),
    expansion = c(
      "(p{Y(X = t) = y} - p{Y(X = c) = y})",
      "(p{Y(X = t, M1 = m1, ..., Mk = mk) = y} - p{Y(X = c, M1 = m1, ..., Mk = mk) = y})",
      "(p{Y(X = t, M1(X = r), ..., Mk(X = r)) = y} - p{Y(X = c, M1(X = r), ..., Mk(X = r)) = y})",
      "(p{Y(X = r, M1(X = t), ..., Mk(X = t)) = y} - p{Y(X = r, M1(X = c), ..., Mk(X = c)) = y})",
      "(p{Y(X = t) = y; Y(X = c) = y0})"
    ),
    options = c(
      "treat = 1, control = 0, level = 1",
      "treat = 1, control = 0, level = 1",
      "treat = 1, control = 0, level = 1, ref = control",
      "treat = 1, control = 0, level = 1, ref = treat",
      "treat = 1, control = 0, level = 1, level0 = 0"
    ),
    stringsAsFactors = FALSE
  )
}
