# Emit a version-skew warning without suppressing exact verification.
.co_certificate_version_warning <- function(b) {
  if (!inherits(b, "co_bounds")) return(invisible(NULL))
  produced <- b$result$provenance$engine_version
  running <- .co_call("version")$engine_version
  if (!is.null(produced) && !identical(produced, running)) {
    warning(sprintf("W401: result engine version %s differs from running version %s; verifying anyway", produced, running), call. = FALSE)
  }
  invisible(NULL)
}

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
  .co_certificate_version_warning(x)
  side <- match.arg(side, c("lower", "upper"), several.ok = TRUE)
  m <- .co_model_of(x)
  res <- .co_call("certificates",
    model = m$json,
    bounds = if (inherits(x, "co_bounds")) x$result,
    side = as.list(side),
    witnesses = isTRUE(witnesses),
    options = if (inherits(x, "co_problem")) x$options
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
  structure(out, class = "co_certificates", bounds = .new_bounds(res$bounds, m))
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
#' @param x A `co_model`, a `co_bounds` with a known model or a `co_problem`.
#' @param probs A named vector of observable probabilities.
#' @param side `"lower"`, `"upper"` or both.
#' @param exact Return `gmp::bigq` values.
#' @return A `co_certificates`-like list with one row per (side, active term): `side`, `term`,
#'   `at` and `q` (the attaining response-type distribution).
#' @export
certify_at <- function(x, probs, side = c("lower", "upper"), exact = TRUE) {
  .co_certificate_version_warning(x)
  side <- match.arg(side, c("lower", "upper"), several.ok = TRUE)
  m <- .co_model_of(x)
  b <- if (inherits(x, "co_bounds")) x else NULL
  res <- .co_call_at("certificates", m, probs, names_from = b %||% m, extra = list(
    side = as.list(side), bounds = if (!is.null(b)) b$result,
    options = if (inherits(x, "co_problem")) x$options
  ))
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
  attr(out, "bounds") <- b %||% .new_bounds(res$bounds, m)
  attr(out, "probs") <- probs
  structure(out, class = "co_certificates")
}

#' Verify certificates exactly
#'
#' Re-checks certificates: for a `co_bounds` with certificates, the engine's `verify` re-checks
#' dual feasibility of every validity certificate and every sharpness witness without solving an
#' LP. With a [certificates()] or [certify_at()] result, verifies the supplied rows in exact
#' arithmetic, including all LP constraints. Use `exact = TRUE` (the default) to avoid rounding
#' certificate entries before verification.
#'
#' @param cert A `co_bounds` carrying certificates (`solve(..., certificates = TRUE)`), or the
#'   object returned by [certificates()] or [certify_at()].
#' @param probs For a [certify_at()] object: the distribution the witness was computed at (it is
#'   remembered, so this is optional).
#' @return `TRUE` when everything verifies; otherwise a data frame with the failing items
#'   (`code`, `message`).
#' @export
verify_certificate <- function(cert, probs = NULL) {
  if (inherits(cert, "co_bounds")) {
    .co_certificate_version_warning(cert)
    m <- cert$model
    if (is.null(m)) {
      stop("the bound result does not carry its model: re-solve it, or verify a co_problem", call. = FALSE)
    }
    if (is.null(cert$result$certificates)) {
      stop("the bound result has no certificates: solve(..., certificates = TRUE)", call. = FALSE)
    }
    res <- .co_call_raw("verify", list(bounds = cert$result, model = m$json))
    if (isTRUE(res$result$ok)) {
      return(TRUE)
    }
    return(.co_diagnostics_df(res$result$problems))
  }
  if (inherits(cert, "co_certificates")) {
    b <- attr(cert, "bounds")
    .co_certificate_version_warning(b)
    if (is.null(b$model)) stop("certificate has no model", call. = FALSE)
    rat_map <- function(x) {
      if (!length(x)) return(structure(list(), names = character()))
      .co_probs_json(x)
    }
    point <- !is.null(cert$witnesses)
    sh <- if (point) cert$witnesses else cert$sharpness
    val <- cert$validity
    witnesses <- lapply(seq_len(NROW(sh)), function(i) {
      list(bound = if (point) sh$side[i] else sh$bound[i], term = sh$term[i] - 1L,
        method = "restricted_lp", at = if (point && !is.null(probs)) .co_probs_json(probs, b)
          else rat_map(sh$at[[i]]),
        primal = rat_map(if (point) sh$q[[i]] else sh$primal[[i]]))
    })
    validity <- lapply(seq_len(NROW(val)), function(i) {
      list(bound = val$bound[i], term = val$term[i] - 1L, dual = rat_map(val$dual[[i]]))
    })
    if (!length(witnesses) && !length(validity)) {
      return(data.frame(code = "C401", message = "no certificate rows"))
    }
    res <- .co_call("verify", model = b$model$json, bounds = b$result, point = point,
      selected = list(validity = validity, sharpness = witnesses))
    return(if (isTRUE(res$ok)) TRUE else .co_diagnostics_df(res$problems))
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
