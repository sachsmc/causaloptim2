#' Solve a model: sharp symbolic bounds
#'
#' Runs the whole pipeline (compile, dual construction, exact vertex enumeration with the
#' vendored cddlib or lrslib, term normalisation, observable constraints) and returns a `co_bounds`.
#'
#' `solve` is the base generic, so `base::solve()` on a matrix is unaffected.
#'
#' @param a A `co_model` (the first argument of the base [solve()] generic).
#' @param b Right-hand side for the base matrix solver, not used with a `co_model`.
#' @param backend `"cddlib"`, `"lrslib"`, or `"auto"` to choose between them using the engine's
#'   heuristic. `"native"` is reserved for a future backend.
#' @param prune Remove terms dominated on the feasible observable domain. Skipped for
#'   sensitivity models; canonical term normalization still runs in all cases.
#' @param hyperarc Use the side-specific hyperarc reduction. Not supported for sensitivity
#'   models. This reduction still constructs full response types before grouping them.
#' @param certificates Also compute the validity certificates and sharpness witnesses
#'   (`co_cert`); they are stored in `b$result$certificates`.
#' @param timeout Wall-clock limit in seconds, including startup of the isolated R worker used
#'   for finite limits. The default `Inf` solves in the current process.
#' @param prune_budget Maximum estimated dense rational LP cells across both bounds. Exceeding
#'   it skips pruning of both sides with warning W302. NULL selects the engine default.
#' @param ... Unused.
#' @return A `co_bounds` object: `result` (the parsed bound-result JSON), `json` (the exact JSON
#'   text), `model` and `problem` (the compiled problem, which is cheap to rebuild).
#' @seealso [compile_model()], [evaluate()], [bootstrap()], [certificates()]
#' @examples
#' m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
#' b <- solve(m)
#' b
#' @export
solve <- base::solve

#' @rdname solve
#' @exportS3Method base::solve
solve.co_model <- function(a, b, backend = "auto", prune = TRUE, hyperarc = FALSE,
                           certificates = FALSE, timeout = Inf, prune_budget = NULL, ...) {
  m <- a
  .co_check_model(m)
  backend <- match.arg(backend, c("auto", "cddlib", "lrslib", "native"))
  if (backend == "native") {
    .co_abort(list(list(
      code = "B301", severity = "error",
      message = "the native Rust backend is not available; use cddlib, lrslib or auto"
    )))
  }
  if (!is.numeric(timeout) || length(timeout) != 1L || is.na(timeout) || timeout <= 0) {
    stop("`timeout` must be a positive number of seconds or Inf", call. = FALSE)
  }
  if (!is.null(prune_budget) && (!is.numeric(prune_budget) || length(prune_budget) != 1L ||
      !is.finite(prune_budget) || prune_budget < 0 || prune_budget != floor(prune_budget) ||
      prune_budget > 2^53 - 1)) {
    stop("`prune_budget` must be a non-negative whole number at most 2^53 - 1, or NULL", call. = FALSE)
  }
  options <- list(
    backend = backend,
    merge_columns = TRUE,
    prune = isTRUE(prune),
    hyperarc = isTRUE(hyperarc),
    certificates = isTRUE(certificates),
    observable_constraints = TRUE
  )
  if (!is.null(prune_budget)) options$prune_budget <- prune_budget
  res <- .co_call("solve",
    model = m$json,
    .timeout = timeout,
    options = options
  )
  .new_bounds(res, m)
}

#' @keywords internal
.new_bounds <- function(result, model = NULL) {
  out <- structure(
    list(
      result = result,
      json = .co_json_budget(result, c("provenance", "options")),
      model = model,
      problem = NULL
    ),
    class = "co_bounds"
  )
  if (!is.null(model)) {
    attr(out, "names_1x") <- attr(model, "names_1x")
    attr(out, "query_1x") <- attr(model, "query_1x")
  }
  out
}

#' Solve many models
#'
#' @param models A list of `co_model` objects.
#' @param ... Passed to [solve()].
#' @param parallel Use two workers when forking is supported (Unix-like systems, non-GUI R).
#'   Otherwise the models are solved sequentially.
#' @return A list of `co_bounds` objects; failures are returned as the `co_error` condition
#'   object instead of being raised.
#' @export
solve_many <- function(models, ..., parallel = TRUE) {
  solve_one <- function(m) tryCatch(solve(m, ...), error = identity)
  if (isTRUE(parallel) && length(models) > 1L && .Platform$OS.type == "unix" &&
      !interactive()) {
    return(parallel::mclapply(models, solve_one, mc.cores = 2L))
  }
  lapply(models, solve_one)
}

#' Exact bounds at a distribution, without vertex enumeration
#'
#' Solves the primal LP at `probs` (proposal §3.3 step 4): the exact lower and upper values and
#' an attaining response-type distribution, with no vertex enumeration. This is the fast path
#' for applying bounds to data.
#'
#' @param m A `co_model`.
#' @param probs A named vector of observable probabilities (identifier or display form, or the
#'   1.x names for a `from_causaloptim()` model).
#' @param exact Return `gmp::bigq` values instead of doubles.
#' @param prob_tol Nonnegative tolerance for snapping double probabilities to the simplex;
#'   default `1e-9`, or zero for strict exact checks. Exact inputs are never snapped.
#' @return A list with `lower`, `upper` (the values) and `q` (the attaining distributions).
#' @section Exactness:
#' The LP uses exact rational arithmetic. Double probabilities within `prob_tol` are snapped
#' exactly to the simplex, with warning W402 when changed. Values beyond the tolerance or
#' incompatible with the model are rejected. Rational strings and `bigq` are checked exactly.
#' @export
solve_at <- function(m, probs, exact = FALSE, prob_tol = 1e-9) {
  .co_check_model(m)
  tol <- if (.co_has_double(probs)) .co_prob_tol(prob_tol) else NULL
  res <- .co_call_at("solve_at", m, probs, extra = list(prob_tol = tol))
  out <- list(
    lower = .co_num(list(res$lower$value), exact)[[1]],
    upper = .co_num(list(res$upper$value), exact)[[1]],
    q = list(
      lower = .co_num_map(res$lower$q, exact),
      upper = .co_num_map(res$upper$q, exact)
    )
  )
  out
}

#' Call an engine operation at a distribution, hinting at exactness when it fails
#' @keywords internal
.co_call_at <- function(op, m, probs, extra = list(), names_from = m) {
  args <- c(list(op = op, model = m$json, at = .co_probs_json(probs, names_from)), extra)
  tryCatch(
    do.call(.co_call, args),
    co_error = function(e) {
      df <- e$diagnostics
      if (is.null(df) || !nrow(df)) {
        stop(e)
      }
      if (any(df$code %in% c("C401", "B305"))) {
        df$fix[df$code %in% c("C401", "B305")] <- .co_exact_p_hint(probs)
      }
      .co_abort(df)
    }
  )
}

#' The exactness hint for a distribution given as doubles
#' @keywords internal
.co_exact_p_hint <- function(probs) {
  if (is.character(probs) || inherits(probs, "bigq")) {
    return(NA_character_)
  }
  paste0(
    "the probability point may be incompatible with the exact model; check its cells, ",
    "the tolerance used, and any model-specific constraints. Exact rationals can be obtained ",
    "from `observable_probs(b, counts = d, exact = TRUE)` or `sample_distribution_rational()`."
  )
}

#' @keywords internal
.co_probs_json <- function(probs, x = NULL) {
  if (is.null(names(probs))) {
    stop("`probs` must be named by observable", call. = FALSE)
  }
  nms <- .co_translate_names(x, names(probs))
  if (inherits(x, "co_bounds")) {
    hit <- match(nms, observables(x, display = TRUE))
    nms[!is.na(hit)] <- observables(x)[hit[!is.na(hit)]]
  }
  values <- .co_rat(probs)
  # Also accept user-created bigq vectors with base names padded to their byte length.
  if (inherits(probs, "bigq") && length(nms) > length(values)) nms <- nms[seq_along(values)]
  if (anyNA(nms) || any(!nzchar(nms)) || anyDuplicated(nms)) {
    stop("`probs` must have unique observable names", call. = FALSE)
  }
  as.list(stats::setNames(values, nms))
}

# Allow the original solve_cobound() field lookups without a second object layout.
#' @export
`$.co_bounds` <- function(x, name) {
  raw <- unclass(x)
  if (name %in% names(raw)) raw[[name]] else raw$result[[name]]
}

# ------------------------------------------------------------------ accessors

#' Bound terms
#'
#' @param b A `co_bounds`.
#' @param exact Return `gmp::bigq` coefficients instead of doubles.
#' @return A data frame with one row per term: `term`, `constant`, and `coefficients` (a list
#'   column of named numeric vectors). For sensitivity bounds, `parameter_coefficients`
#'   contains the coefficients of the declared parameters.
#' @export
lower_terms <- function(b, exact = FALSE) .co_terms(b, "lower", exact)

#' @rdname lower_terms
#' @export
upper_terms <- function(b, exact = FALSE) .co_terms(b, "upper", exact)

#' @keywords internal
.co_terms <- function(b, side, exact = FALSE) {
  .co_check_bounds(b)
  bd <- b$result[[side]]
  terms <- bd$terms %||% list()
  if (!length(terms)) {
    return(data.frame(
      term = integer(), constant = numeric(),
      coefficients = I(list()), stringsAsFactors = FALSE
    ))
  }
  out <- data.frame(
    term = seq_along(terms),
    constant = .co_num(lapply(terms, `[[`, "constant"), exact),
    coefficients = I(lapply(terms, function(t) .co_num_map(t$coefficients, exact))),
    stringsAsFactors = FALSE
  )
  if (length(b$result$parameters)) {
    out$parameter_coefficients <- I(lapply(terms, function(t) .co_num_map(t$parameter_coefficients, exact)))
  }
  out
}

#' Observables of a bound result
#'
#' @param x A `co_bounds` (or a `co_problem`, see [observable_constraints()]).
#' @param display Return the display form (`p[X=1,Y=0|Z=1]`) instead of the identifier form
#'   (`p_X_1_Y_0__Z_1`).
#' @return A character vector.
#' @export
observables <- function(x, display = FALSE) {
  .co_check_bounds(x)
  obs <- x$result$observables
  ids <- names(obs)
  if (isTRUE(display)) {
    return(vapply(obs, function(o) as.character(o$display %||% o$symbol), character(1)))
  }
  ids
}

#' Testable implications of a model or a bound result
#'
#' @param x A `co_bounds` or a `co_problem`.
#' @param exact Return `gmp::bigq` coefficients instead of doubles.
#' @return For a `co_bounds`, a data frame with `relation`, `constant` and `coefficients` (a
#'   list column). For a `co_problem`, a list with the constraints and the H-representation of
#'   the observable polytope (see [observable_constraints()]).
#' @export
observable_constraints <- function(x, exact = FALSE) {
  if (inherits(x, "co_problem")) {
    m <- matrices(x)
    return(list(
      constraints = m$bounds$observable_constraints,
      hrep = m$observable_constraints$hrep,
      facets = m$observable_constraints$facets,
      equations = m$observable_constraints$equations
    ))
  }
  .co_check_bounds(x)
  cons <- x$result$observable_constraints %||% list()
  if (!length(cons)) {
    return(data.frame(
      relation = character(), constant = numeric(), coefficients = I(list()),
      stringsAsFactors = FALSE
    ))
  }
  data.frame(
    relation = vapply(cons, function(c) as.character(c$relation), character(1)),
    constant = .co_num(lapply(cons, `[[`, "constant"), exact),
    coefficients = I(lapply(cons, function(c) .co_num_map(c$coefficients, exact))),
    stringsAsFactors = FALSE
  )
}

#' Sharpness label of a bound result
#'
#' @param b A `co_bounds`.
#' @return A list with `label` (for example `"sharp"` or `"valid_not_guaranteed_sharp"`) and `reasons` (a
#'   data frame with `code`, `message`, `theorem`).
#' @export
sharpness <- function(b) {
  .co_check_bounds(b)
  s <- b$result$sharpness %||% list()
  reasons <- s$reasons %||% list()
  list(
    label = as.character(s$label %||% NA_character_),
    reasons = if (length(reasons)) {
      data.frame(
        code = vapply(reasons, function(r) as.character(r$code), character(1)),
        message = vapply(reasons, function(r) as.character(r$message), character(1)),
        theorem = vapply(reasons, function(r) as.character(r$theorem %||% NA_character_), character(1)),
        stringsAsFactors = FALSE
      )
    } else {
      data.frame(code = character(), message = character(), theorem = character())
    }
  )
}

#' Provenance of a bound result
#'
#' @param b A `co_bounds`.
#' @return A list with `engine`, `engine_version`, `model_hash`, `backend`, `options`,
#'   `created` and `note`.
#' @export
provenance <- function(b) {
  .co_check_bounds(b)
  b$result$provenance %||% list()
}

#' Do two bound results have the same terms?
#'
#' Compares the lower and upper term sets after canonical normalisation (the same term written
#' with the coefficients in another order, or with zero entries, is the same term).
#'
#' @param b1,b2 `co_bounds` objects.
#' @param tol Numerical tolerance for the coefficient comparison; `0` (the default) compares
#'   exact rationals.
#' @return `TRUE` or `FALSE`.
#' @export
same_bounds <- function(b1, b2, tol = 0) {
  .co_check_bounds(b1)
  .co_check_bounds(b2)
  key <- function(b, side) {
    terms <- b$result[[side]]$terms %||% list()
    sort(vapply(terms, function(t) .co_term_key(t), character(1)))
  }
  identical(key(b1, "lower"), key(b2, "lower")) &&
    identical(key(b1, "upper"), key(b2, "upper"))
}

#' @keywords internal
.co_term_key <- function(term) {
  key <- function(co) {
    nm <- sort(names(co))
    vals <- vapply(nm, function(n) as.character(co[[n]]), character(1))
    keep <- !.co_is_zero(vals)
    paste(paste0(nm[keep], "=", vals[keep]), collapse = ";")
  }
  paste0(
    as.character(term$constant %||% "0"), "|",
    key(term$coefficients), "|", key(term$parameter_coefficients)
  )
}

#' @keywords internal
.co_check_bounds <- function(b) {
  if (!inherits(b, "co_bounds")) {
    stop("`b` must be a co_bounds object (see solve())", call. = FALSE)
  }
  invisible(b)
}

# ------------------------------------------------------------------ printing

#' Print a bound result
#'
#' @param x A `co_bounds`.
#' @param ... Unused.
#' @return `x`, invisibly.
#' @export
print.co_bounds <- function(x, ...) {
  cat(.co_bounds_text(x$json), "\n", sep = "")
  invisible(x)
}

#' Format a bound result
#'
#' @param x A `co_bounds`.
#' @param notation `"display"` (display-form observables, e.g. `P(X = 1 | Z = 0)`) or
#'   `"symbol"` (identifier form).
#' @param ... Unused.
#' @return A string.
#' @export
format.co_bounds <- function(x, notation = c("display", "symbol"), ...) {
  notation <- match.arg(notation)
  if (identical(notation, "display")) {
    return(.co_bounds_text(x$json))
  }
  paste(vapply(c("lower", "upper"), function(side) {
    bd <- x$result[[side]]
    kw <- if (identical(bd$kind, "max")) "MAX" else "MIN"
    lines <- vapply(bd$terms, function(t) {
      co <- c(t$coefficients, t$parameter_coefficients)
      nm <- names(co)
      parts <- character(0)
      if (!.co_is_zero(t$constant)) parts <- c(parts, as.character(t$constant))
      for (i in seq_along(nm)) {
        v <- as.character(co[[nm[i]]])
        if (.co_is_zero(v)) next
        parts <- c(parts, if (v == "1") nm[i] else if (v == "-1") paste0("-", nm[i]) else paste0(v, "*", nm[i]))
      }
      if (!length(parts)) "0" else paste(parts, collapse = " + ")
    }, character(1))
    paste0(kw, " {\n  ", paste(lines, collapse = ",\n  "), "\n}")
  }, character(1)), collapse = "\n\n")
}

#' @keywords internal
.co_bounds_text <- function(json) {
  co_bounds_text(json)
}
