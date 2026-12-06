#' Certificates of a bound result
#'
#' Computes the exact certificates of every bound term (`co_cert`): a **validity** certificate
#' (a dual feasible vector whose term is the bound term) and a **sharpness** witness (a
#' response-type distribution attaining the term at some point of the model). Both are exact
#' rationals. Constraint rows (equalities and inequalities) are supported.
#'
#' @param x A `co_bounds` with a known model (from [solve()]) or a `co_problem`.
#' @param side Which side(s) to certify: `"lower"`, `"upper"` or both.
#' @param witnesses Also compute the sharpness witnesses (the default).
#' @param exact Return `gmp::bigq` values instead of doubles.
#' @return A `co_certificates` list with `validity` (data frame: `bound`, `term`, `dual` as a
#'   list of named numeric vectors keyed by `"1"`, the observables and `"constraint <i>"`),
#'   `sharpness` (data frame: `bound`, `term`, `method`, `at`, `primal`) and `unattained`
#'   (terms attained nowhere, which are computed but not certified).
#' @seealso [certify_at()], [verify_certificate()]
#' @export
certificates <- function(x, side = c("lower", "upper"), witnesses = TRUE, exact = TRUE) {
  side <- match.arg(side, c("lower", "upper"), several.ok = TRUE)
  m <- .co_model_of(x)
  res <- .co_call("certificates",
    model = m$json,
    side = as.list(side),
    witnesses = isTRUE(witnesses),
    options = list(merge_columns = TRUE)
  )
  val <- res$validity %||% list()
  sha <- res$sharpness %||% list()
  una <- res$unattained %||% list()
  out <- list(
    validity = data.frame(
      bound = vapply(val, function(v) as.character(v$bound), character(1)),
      term = vapply(val, function(v) as.integer(v$term) + 1L, integer(1)),
      dual = I(lapply(val, function(v) .co_num_map(v$dual, exact))),
      stringsAsFactors = FALSE
    ),
    sharpness = data.frame(
      bound = vapply(sha, function(v) as.character(v$bound), character(1)),
      term = vapply(sha, function(v) as.integer(v$term) + 1L, integer(1)),
      method = vapply(sha, function(v) as.character(v$method), character(1)),
      at = I(lapply(sha, function(v) .co_num_map(v$at, exact))),
      primal = I(lapply(sha, function(v) .co_num_map(v$primal, exact))),
      stringsAsFactors = FALSE
    ),
    unattained = if (length(una)) {
      data.frame(
        bound = vapply(una, function(v) as.character(v$bound), character(1)),
        term = vapply(una, function(v) as.integer(v$term) + 1L, integer(1)),
        stringsAsFactors = FALSE
      )
    } else {
      data.frame(bound = character(), term = integer())
    }
  )
  structure(out, class = "co_certificates")
}

#' @export
print.co_certificates <- function(x, ...) {
  cat("<co_certificates>\n")
  if (!is.null(x$witnesses)) {
    cat("  witnesses:", nrow(x$witnesses), "at the given distribution\n", sep = "")
  } else {
    una <- if (!is.null(x$unattained) && nrow(x$unattained) > 0) {
      paste0("; ", nrow(x$unattained), " terms attained nowhere")
    } else {
      ""
    }
    cat("  validity:", nrow(x$validity), "terms; sharpness:", nrow(x$sharpness), "witnesses",
      una, "\n",
      sep = ""
    )
  }
  invisible(x)
}

#' Certificates at the user's data
#'
#' Port of causaloptim 1.x `mint_at` / `cell_certificate_at_p` (the restricted LP): for each
#' side, a witness for the active term of the bound at `probs`. Fails when `probs` is outside
#' the model (no response-type distribution is compatible with it).
#'
#' @param x A `co_bounds` with a known model or a `co_problem`.
#' @param probs A named vector of observable probabilities.
#' @param side `"lower"`, `"upper"` or both.
#' @param exact Return `gmp::bigq` values.
#' @return A `co_certificates`-like list with one row per (side, active term): `side`, `term`,
#'   `at` and `q` (the attaining response-type distribution).
#' @export
certify_at <- function(x, probs, side = c("lower", "upper"), exact = TRUE) {
  side <- match.arg(side, c("lower", "upper"), several.ok = TRUE)
  m <- .co_model_of(x)
  b <- if (inherits(x, "co_bounds")) x else NULL
  res <- .co_call_at("certificates", m, probs, extra = list(side = as.list(side), options = list(merge_columns = TRUE)))
  w <- res$witnesses %||% list()
  out <- list(
    witnesses = data.frame(
      side = vapply(w, function(v) as.character(v$side), character(1)),
      term = vapply(w, function(v) as.integer(v$term) + 1L, integer(1)),
      at = I(lapply(w, function(v) .co_num_map(v$at, exact))),
      q = I(lapply(w, function(v) .co_num_map(v$q, exact))),
      stringsAsFactors = FALSE
    )
  )
  attr(out, "bounds") <- b
  attr(out, "model") <- m
  attr(out, "probs") <- probs
  structure(out, class = "co_certificates")
}

#' Verify certificates exactly
#'
#' Re-checks certificates: for a `co_bounds` with certificates, the engine's `verify` re-checks
#' dual feasibility of every validity certificate and every sharpness witness without solving an
#' LP; for a [certify_at()] result, every witness `q` is re-checked for `q >= 0`, `1'q = 1`,
#' `P q = p` and `alpha'q` equal to the bound value at `p` (computed with [solve_at()]).
#'
#' @param cert A `co_bounds` carrying certificates (`solve(..., certificates = TRUE)`), or the
#'   object returned by [certify_at()].
#' @param probs For a [certify_at()] object: the distribution the witness was computed at (it is
#'   remembered, so this is optional).
#' @return `TRUE` when everything verifies; otherwise a data frame with the failing items
#'   (`code`, `message`).
#' @export
verify_certificate <- function(cert, probs = NULL) {
  if (inherits(cert, "co_bounds")) {
    m <- cert$model
    if (is.null(m)) {
      stop("the bound result does not carry its model: re-solve it, or verify a co_problem", call. = FALSE)
    }
    if (is.null(cert$result$certificates)) {
      stop("the bound result has no certificates: solve(..., certificates = TRUE)", call. = FALSE)
    }
    res <- .co_call_raw("verify", list(bounds = cert$json, model = m$json))
    if (isTRUE(res$result$ok)) {
      return(TRUE)
    }
    return(.co_diagnostics_df(res$result$problems))
  }
  if (inherits(cert, "co_certificates")) {
    b <- attr(cert, "bounds")
    m <- attr(cert, "model") %||% (if (!is.null(b)) b$model else NULL)
    p <- probs %||% attr(cert, "probs")
    if (is.null(m) || is.null(p)) {
      stop("verifying a `certify_at()` result needs the model and the distribution", call. = FALSE)
    }
    at <- solve_at(m, p)
    pr <- compile_model(m)
    P <- p_matrix(pr)
    pv <- .co_rat_to_double(unlist(p[rownames(P)]))
    ob <- objective(pr)
    av <- as.numeric(ob$alpha[colnames(P)])
    av[is.na(av)] <- 0
    w <- cert$witnesses
    bad <- list()
    for (i in seq_len(nrow(w))) {
      side <- w$side[i]
      # the engine omits zero entries, so fill the missing columns with zero
      q <- stats::setNames(rep(0, ncol(P)), colnames(P))
      qi <- w$q[[i]]
      if (length(qi)) {
        hit <- names(qi) %in% colnames(P)
        q[names(qi)[hit]] <- .co_rat_to_double(as.character(qi))[hit]
      }
      val <- as.numeric(if (identical(side, "lower")) at$lower else at$upper)
      problems <- character(0)
      if (any(is.na(q))) problems <- c(problems, "q is missing a column")
      if (any(q < 0, na.rm = TRUE)) problems <- c(problems, "q has a negative entry")
      if (abs(sum(q, na.rm = TRUE) - 1) > 1e-9) problems <- c(problems, "q does not sum to 1")
      if (max(abs(as.vector(P %*% q) - pv)) > 1e-9) problems <- c(problems, "P q is not p")
      if (abs(sum(av * q) + as.numeric(ob$constant) - val) > 1e-9) {
        problems <- c(problems, "alpha'q is not the bound at p")
      }
      if (length(problems)) {
        bad[[length(bad) + 1L]] <- data.frame(
          code = "C401",
          message = paste0(side, " term ", w$term[i], ": ", paste(problems, collapse = "; ")),
          stringsAsFactors = FALSE
        )
      }
    }
    if (length(bad)) {
      return(do.call(rbind, bad))
    }
    return(TRUE)
  }
  stop("`cert` must be a co_bounds or a co_certificates object", call. = FALSE)
}

#' @keywords internal
.co_model_of <- function(x) {
  if (inherits(x, "co_bounds")) {
    if (is.null(x$model)) {
      stop("this bound result does not carry its model (it was read from JSON): re-solve it, or pass a co_problem", call. = FALSE)
    }
    return(x$model)
  }
  if (inherits(x, "co_problem")) {
    return(x$model)
  }
  if (inherits(x, "co_model")) {
    return(x)
  }
  stop("expected a co_model, co_problem or co_bounds", call. = FALSE)
}
