#' Exact rationals
#'
#' The engine is exact. At the R boundary, `exact = FALSE` (the default) returns doubles and
#' `exact = TRUE` returns `gmp::bigq` values (package `gmp`, in `Suggests`). Rationals are
#' accepted as input wherever a number is: character strings `"1/3"`, integers and doubles
#' (doubles are read as the exact decimal they print as, so `0.1` is `1/10`).
#'
#' @name rationals
#' @keywords internal
NULL

#' @keywords internal
.co_need_gmp <- function() {
  if (!requireNamespace("gmp", quietly = TRUE)) {
    stop("`exact = TRUE` needs the gmp package: install.packages(\"gmp\")", call. = FALSE)
  }
  invisible(TRUE)
}

# GMP represents matrices using an nrow attribute on a packed vector, not
# base R dim/dimnames. Keep the labels without changing the GMP storage.
.co_bigq_matrix <- function(x) {
  if (!length(x)) return(x)
  .co_need_gmp()
  out <- gmp::as.bigq(x)
  structure(out, class = c("co_bigq_matrix", "bigq"), co_dimnames = dimnames(x))
}

#' @export
dimnames.co_bigq_matrix <- function(x) attr(x, "co_dimnames", exact = TRUE)

#' Convert to an exact rational string
#'
#' @param x A numeric, integer, or character vector of rationals.
#' @return A character vector of canonical `"p/q"` strings.
#' @keywords internal
.co_rat <- function(x) {
  if (is.character(x)) {
    return(x)
  }
  if (inherits(x, "bigq")) {
    return(as.character(x))
  }
  vapply(x, function(v) {
    if (is.na(v)) {
      return(NA_character_)
    }
    if (is.numeric(v) && v == trunc(v) && abs(v) < 1e15) {
      return(format(v, scientific = FALSE, trim = TRUE))
    }
    format(v, digits = 17, scientific = FALSE, trim = TRUE)
  }, character(1), USE.NAMES = FALSE)
}

#' Exact rational string to double
#'
#' @param x Character `"p/q"` (or an integer string).
#' @return A double.
#' @keywords internal
.co_rat_to_double <- function(x) {
  vapply(x, function(s) {
    if (is.na(s)) {
      return(NA_real_)
    }
    if (is.numeric(s)) {
      return(as.numeric(s))
    }
    parts <- strsplit(as.character(s), "/", fixed = TRUE)[[1]]
    if (length(parts) == 1L) {
      return(as.numeric(parts[1]))
    }
    as.numeric(parts[1]) / as.numeric(parts[2])
  }, numeric(1), USE.NAMES = FALSE)
}

#' Convert engine rationals to the requested representation
#'
#' @param x A character vector of exact rationals.
#' @param exact Return `gmp::bigq` (TRUE) or doubles (FALSE).
#' @return A numeric or `bigq` vector.
#' @keywords internal
.co_num <- function(x, exact = FALSE) {
  if (is.null(x)) {
    return(NULL)
  }
  x <- unlist(x, use.names = TRUE)
  if (isTRUE(exact)) {
    .co_need_gmp()
    return(gmp::as.bigq(unname(x)))
  }
  stats::setNames(.co_rat_to_double(x), names(x))
}

#' Convert a named list of engine rationals to a numeric vector
#'
#' @param x A named list of `"p/q"` strings (as parsed from JSON).
#' @param exact Return `gmp::bigq` (TRUE) or doubles (FALSE).
#' @return A named vector.
#' @keywords internal
.co_num_map <- function(x, exact = FALSE) {
  if (is.null(x) || !length(x)) {
    return(stats::setNames(numeric(0), character(0)))
  }
  nm <- names(x)
  v <- unlist(x, use.names = FALSE)
  if (isTRUE(exact)) {
    .co_need_gmp()
    out <- gmp::as.bigq(v)
  } else {
    out <- .co_rat_to_double(v)
  }
  stats::setNames(out, nm)
}

#' @keywords internal
.co_is_zero <- function(s) {
  !is.na(s) & (s == "0" | s == "0/1")
}
