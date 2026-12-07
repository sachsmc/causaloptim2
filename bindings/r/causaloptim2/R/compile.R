#' Compile a model into the LP problem
#'
#' Constructs response types, the `P` matrix, the objective `alpha`, and the LP, without
#' enumerating vertices. For graph diagnostics and size estimates use [check_model()] and
#' [model_size()].
#'
#' @param m A `co_model`.
#' @param hyperarc Include the number of distinct hyperarcs and LP fibers in
#'   `problem$compile$sizes`. The ordinary response types and matrices remain
#'   available; [explain()] also reports the side-specific problems.
#' @param merge_columns Merge identical columns of `[P; B; alpha]` (the merged problem is the one
#'   solved by default).
#' @return A `co_problem`.
#' @seealso [response_types()], [p_matrix()], [objective()], [lp()], [solve()]
#' @export
compile_model <- function(m, hyperarc = FALSE, merge_columns = TRUE) {
  .co_check_model(m)
  options <- list(hyperarc = isTRUE(hyperarc), merge_columns = isTRUE(merge_columns))
  res <- .co_call("compile", model = m$json, options = options)
  structure(
    list(model = m, compile = res, options = options),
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
  if (!is.null(c$sizes$n_hyperarcs)) {
    cat("  hyperarcs: ", c$sizes$n_hyperarcs, " | LP fibers: ", c$sizes$n_hyperarc_fibers, "\n", sep = "")
  }
  cat("  sharpness:", paste(unlist(c$sharpness_reasons), collapse = ", "), "\n")
  invisible(x)
}

#' Check a model
#'
#' Runs the graph and Condition checks (Conditions 1–4 for the chosen partition, `OnlyR` for
#' each probability, latent sets that span the sides) even on graphs with no query. This does
#' not solve the LP. It uses structural checks first and asks the compiler for exact query
#' checks only when needed. Model and query diagnostics are returned, not thrown.
#'
#' @param m A `co_model`.
#' @param merge_columns Retained for compatibility; does not affect diagnostics.
#' @return A list with `ok`, `diagnostics` (data frame), `sides`, `size` and `only_r`.
#' @export
check_model <- function(m, merge_columns = TRUE) {
  .co_check_model(m)
  result <- tryCatch(.co_call("check", model = m$json, exact = TRUE), co_error = function(e) {
    list(diagnostics = e$diagnostics)
  })
  df <- .co_diagnostics_df(result$diagnostics)
  list(
    ok = !any(df$severity == "error"),
    diagnostics = df,
    sides = list(left = as.character(unlist(result$sides$left)), right = as.character(unlist(result$sides$right))),
    size = result$size,
    only_r = result$only_r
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
#' @param alternatives Check up to 64 candidate partitions and list the admissible ones,
#'   ordered by estimated response-type count. See the `diagnostics` attribute if a
#'   candidate cannot be checked within the construction limits.
#' @return A list with `left`, `right` and `origin`; with `alternatives = TRUE`, also
#'   `alternatives`, a data frame of partitions and their estimated `n_response_types`,
#'   `log10_response_types` and `n_observables`.
#' @export
sides <- function(m, alternatives = FALSE) {
  .co_check_model(m)
  c <- .co_call("check", model = m$json, exact = TRUE, alternatives = isTRUE(alternatives))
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
      n_response_types = vapply(alts, function(a) as.numeric(a$size$n_response_types %||% NA_real_), numeric(1)),
      log10_response_types = vapply(alts, function(a) as.numeric(a$size$log10_response_types %||% Inf), numeric(1)),
      n_observables = vapply(alts, function(a) as.numeric(a$size$n_observables %||% NA_real_), numeric(1)),
      stringsAsFactors = FALSE
    )
  }
  attr(out, "diagnostics") <- .co_diagnostics_df(c$diagnostics)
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
#' `|q|` (right-side response types) and `|p|` (observable probabilities) for the initial
#' partition, before enumeration, pruning, merging or query-driven side enlargement.
#'
#' @param m A `co_model`.
#' @return A list with `n_response_types`, `log10_response_types`, `n_observables`,
#'   `per_variable` and `complexity`.
#' @export
model_size <- function(m) {
  .co_check_model(m)
  .co_call("check", model = m$json)$size
}

# ------------------------------------------------------------------ intermediates

#' Response types of a compiled problem
#'
#' By default there is one row per LP column, with the same name and order as in `P`.
#' Each row lists its full response types in `members`. A label, 1.x `q` name or response
#' function index is given only when it is shared by all members of that column. The response
#' function tables themselves (one per variable) are attached as the `functions` attribute.
#'
#' @param problem A `co_problem` from [compile_model()].
#' @param full Show one row per unmerged response type instead (with its destination LP column).
#' @return A data frame. The `functions` attribute is a list with
#'   one entry per right-side variable: its name, its parents and the table of its response
#'   functions.
#' @export
response_types <- function(problem, full = FALSE) {
  .co_check_problem(problem)
  rt <- problem$compile$response_types
  types <- rt$types %||% list()
  vars <- vapply(rt$variables %||% list(), function(v) as.character(v$variable), character(1))
  out <- data.frame(
    name = vapply(types, function(t) as.character(t$name), character(1)),
    label = vapply(types, function(t) as.character(t$name), character(1)),
    name_1x = vapply(types, function(t) as.character(t$name_1x %||% NA_character_), character(1)),
    merged_column = vapply(seq_along(types), function(i) {
      as.integer(types[[i]]$merged_column %||% (i - 1L)) + 1L
    }, integer(1)),
    stringsAsFactors = FALSE
  )
  vars <- make.unique(c(names(out), "members", vars))[-seq_len(ncol(out) + 1L)]
  for (i in seq_along(vars)) {
    out[[vars[i]]] <- vapply(types, function(t) as.integer(t$functions[[i]]) + 1L, integer(1))
  }
  if (!isTRUE(full)) {
    cols <- as.character(unlist(problem$compile$column_names))
    groups <- split(seq_len(nrow(out)), factor(out$merged_column, levels = seq_along(cols)))
    members <- unname(lapply(groups, function(idx) out[idx, , drop = FALSE]))
    shared <- function(col) if (length(unique(col)) == 1L) col[[1L]] else col[NA_integer_]
    out <- lapply(out, function(col) unname(vapply(groups, function(idx) shared(col[idx]), col[NA_integer_])))
    out <- data.frame(out, check.names = FALSE, stringsAsFactors = FALSE)
    out$name <- cols
    out$members <- I(members)
  }
  attr(out, "functions") <- rt$variables
  out
}

#' The `P` matrix of a compiled problem
#'
#' `p = P q` (Prop. 2 of Sachs et al. 2023). `type = "P"` is the 0/1 matrix over the merged
#' columns; `"Pstar"` is `LambdaP` with the conditioning-side marginals as entries (symbolic); and
#' `"Lambda"` is the diagonal `Lambda`. Unconditioned rows, including experimental-arm rows,
#' have weight `1`.
#'
#' @param problem A `co_problem`.
#' @param type `"P"`, `"Pstar"` or `"Lambda"`.
#' @param exact Return a `gmp::bigq` matrix instead of doubles (`"Pstar"` and `"Lambda"` are
#'   symbolic and always character). Exact matrices retain their labels via `dimnames()`;
#'   use `match()` on these labels for positional indexing into the GMP matrix.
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
    return(if (isTRUE(exact)) .co_bigq_matrix(m) else m)
  }
  lam <- c$Lambda
  blocks <- lam$row_block
  marg <- as.character(unlist(lam$left_marginals))
  weights <- vapply(blocks, function(b) if (is.null(b)) "1" else marg[b + 1L], character(1))
  if (type == "Lambda") {
    out <- matrix("0", nr, nr, dimnames = list(rows, rows))
    diag(out) <- weights
    return(out)
  }
  out <- matrix("0", nr, nc, dimnames = list(rows, cols))
  for (j in seq_len(nc)) {
    i <- which(m[, j] != 0)
    out[i, j] <- weights[i]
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
#' Exact matrices retain their labels via `dimnames()`, as in [p_matrix()]. Empty exact matrices
#' remain character matrices to preserve their zero-row dimensions (gmp cannot represent a 0-by-n matrix).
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
  row_names <- as.character(unlist(out$row_names))
  out$A_eq <- .co_char_matrix(out$A_eq, var_names)
  out$A_ineq <- .co_char_matrix(out$A_ineq, var_names)
  rownames(out$A_eq) <- row_names[seq_len(nrow(out$A_eq))]
  rownames(out$A_ineq) <- row_names[nrow(out$A_eq) + seq_len(nrow(out$A_ineq))]
  if (isTRUE(exact)) {
    out$A_eq <- .co_bigq_matrix(out$A_eq)
    out$A_ineq <- .co_bigq_matrix(out$A_ineq)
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
  out$row_names <- row_names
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
#' @param exact Return a `gmp::bigq` matrix instead of doubles. Column names are accessible
#'   via `colnames()` in both cases (see [p_matrix()] for exact indexing).
#' @return A list with `coordinates` (the dual coordinate names: `"1"`, the observables and
#'   `"constraint <i>"`), `vertices` (a matrix, one row per vertex), `term_of_vertex`
#'   (one-based IDs indexing [lower_terms()] or [upper_terms()] for the same problem), and
#'   `hrep` (the H-representation in rcdd layout). A vertex whose term was pruned has an `NA` ID.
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
    mat <- .co_bigq_matrix(mat)
  } else {
    mat <- matrix(.co_rat_to_double(mat), nrow = nrow(mat), ncol = ncol(mat), dimnames = dimnames(mat))
  }
  list(
    coordinates = coords,
    vertices = mat,
    term_of_vertex = vapply(d$term_of_vertex, function(i) if (is.null(i)) NA_integer_ else as.integer(i) + 1L, integer(1)),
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
  .co_call("matrices", model = problem$model$json, options = problem$options)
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
  .co_call("query_paths", model = m$json)$expanded
}

#' Admissibility (`OnlyR`) of the query of a model
#'
#' @param m A `co_model`.
#' @return A data frame with one row per probability in the query and probability constraints:
#'   `path`, `term`, `text`, `expanded`, `holds` (the `OnlyR` decision, or `NA` if it could
#'   not be decided) and `syntactic` (the paper's syntactic Conditions 5–6).
#'   Details including Q120 failures are in the `diagnostics` attribute.
#' @export
check_query <- function(m) {
  .co_check_model(m)
  c <- check_model(m)
  terms <- Filter(function(t) !startsWith(t$path, "/observation/"), c$only_r)
  rows <- lapply(terms, function(p) {
    data.frame(
      path = as.character(p$path), term = as.integer(p$term) + 1L,
      text = as.character(p$text), expanded = as.character(p$expanded),
      holds = p$holds %||% NA, syntactic = isTRUE(p$syntactic),
      stringsAsFactors = FALSE
    )
  })
  out <- if (!length(rows)) {
    data.frame(
      path = character(), term = integer(), text = character(), expanded = character(),
      holds = logical(), syntactic = logical()
    )
  } else {
    do.call(rbind, rows)
  }
  attr(out, "diagnostics") <- c$diagnostics
  out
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
  rows <- .co_call("query_paths", model = m$json, paths = TRUE)$paths
  data.frame(
    term = vapply(rows, `[[`, integer(1), "term"),
    event = vapply(rows, `[[`, integer(1), "event"),
    variable = vapply(rows, `[[`, character(1), "variable"),
    path = vapply(rows, `[[`, character(1), "path"),
    level = vapply(rows, `[[`, integer(1), "level")
  )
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
