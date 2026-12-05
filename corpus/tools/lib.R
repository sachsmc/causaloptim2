# Shared helpers for the golden-corpus tools (card F3).
#
#  * a small deterministic JSON writer (so that re-running the extractor gives
#    byte-identical files; jsonlite's pretty printer puts every scalar on its
#    own line and would make the rational matrices unreadable),
#  * observable naming (spec/observable-naming.md),
#  * exact-rational helpers on top of rcdd.

# ---------------------------------------------------------------- JSON writer
# Conventions for the R values handed to to_json():
#   NULL                       -> null
#   named list                 -> object (key order preserved)
#   unnamed list               -> array
#   atomic vector of length 1  -> scalar; use arr() to force an array
#   atomic vector, length != 1 -> array
#   empty object               -> jobj()
# Arrays whose elements are all scalars are written on one line; every other
# array element / object member gets its own line.

jobj <- function() setNames(list(), character(0))
inline <- function(x) structure(x, class = "inline")
arr <- function(x) as.list(x)

.json_str <- function(s) {
  s <- gsub("\\", "\\\\", s, fixed = TRUE)
  s <- gsub("\"", "\\\"", s, fixed = TRUE)
  s <- gsub("\n", "\\n", s, fixed = TRUE)
  s <- gsub("\r", "\\r", s, fixed = TRUE)
  s <- gsub("\t", "\\t", s, fixed = TRUE)
  paste0("\"", s, "\"")
}

.json_scalar <- function(x) {
  if (is.null(x)) return("null")
  if (length(x) != 1L) stop("not a scalar")
  if (is.na(x)) return("null")
  if (is.logical(x)) return(if (x) "true" else "false")
  if (is.character(x)) return(.json_str(x))
  if (is.numeric(x)) {
    if (x == round(x) && abs(x) < 1e15) return(format(x, scientific = FALSE, trim = TRUE))
    return(as.character(x))
  }
  stop("cannot serialise scalar of class ", class(x)[1])
}

.is_flat <- function(x) {
  if (is.null(x)) return(TRUE)
  if (is.list(x)) {
    if (!is.null(names(x))) return(FALSE)
    return(all(vapply(x, function(e) is.null(e) || (is.atomic(e) && length(e) == 1L), TRUE)))
  }
  is.atomic(x)
}

to_json <- function(x, indent = 0L) {
  pad <- strrep("  ", indent)
  pad1 <- strrep("  ", indent + 1L)
  if (is.null(x)) return("null")
  if (inherits(x, "inline") && is.list(x) && !is.null(names(x)) && length(x) > 0L) {
    x <- unclass(x)
    items <- vapply(seq_along(x), function(i) paste0(.json_str(names(x)[i]), ": ", to_json(x[[i]], indent)), "")
    return(paste0("{", paste(items, collapse = ", "), "}"))
  }
  if (is.atomic(x)) {
    if (length(x) == 1L) return(.json_scalar(x))
    return(paste0("[", paste(vapply(x, .json_scalar, ""), collapse = ", "), "]"))
  }
  if (!is.list(x)) stop("cannot serialise ", class(x)[1])
  if (!is.null(names(x))) {                       # object
    if (length(x) == 0L) return("{}")
    items <- vapply(seq_along(x), function(i) {
      paste0(pad1, .json_str(names(x)[i]), ": ", to_json(x[[i]], indent + 1L))
    }, "")
    return(paste0("{\n", paste(items, collapse = ",\n"), "\n", pad, "}"))
  }
  if (length(x) == 0L) return("[]")               # array
  if (.is_flat(x)) {
    return(paste0("[", paste(vapply(x, function(e) .json_scalar(e), ""), collapse = ", "), "]"))
  }
  items <- vapply(x, function(e) paste0(pad1, to_json(e, indent + 1L)), "")
  paste0("[\n", paste(items, collapse = ",\n"), "\n", pad, "]")
}

write_json_file <- function(x, path) {
  txt <- paste0(to_json(x), "\n")
  con <- file(path, open = "wb")
  on.exit(close(con))
  writeBin(charToRaw(enc2utf8(txt)), con)
  invisible(path)
}

# Rows of a character/numeric matrix as an array of flat arrays.
mat_rows <- function(m) {
  m <- as.matrix(m)
  lapply(seq_len(nrow(m)), function(i) as.list(unname(as.character(m[i, ]))))
}

# ----------------------------------------------------------------- rationals
# Exact conversion of a numeric (integer valued) to a rational string.
num_to_q <- function(x) {
  x <- as.numeric(x)
  if (any(!is.finite(x))) stop("non-finite value")
  out <- rcdd::d2q(x)
  as.character(out)
}

# Sort strings in C locale (byte order) regardless of the session locale.
csort <- function(x) x[order(x, method = "radix")]

# ------------------------------------------------------------- observables
# spec/observable-naming.md: variables sorted by ASCII byte order in the event
# and in the given part; given part omitted when empty.
observable_symbol <- function(event, given) {
  # event, given: named vectors (names = variables, values = levels)
  ev <- event[csort(names(event))]
  gv <- if (length(given)) given[csort(names(given))] else given
  item <- function(v) paste0(names(v), "_", v, collapse = "_")
  sym <- paste0("p_", item(ev))
  disp <- paste0("p[", paste0(names(ev), "=", ev, collapse = ","))
  if (length(gv) > 0) {
    sym <- paste0(sym, "__", item(gv))
    disp <- paste0(disp, "|", paste0(names(gv), "=", gv, collapse = ","))
  }
  list(symbol = sym, display = paste0(disp, "]"), event = ev, given = gv)
}

# Exact value of the affine functions  y %*% c(1, p)  for each row y of Ymat
# (character rational matrix, rows = terms; column 1 = constant).
exact_term_values <- function(Ymat, p) {
  pfull <- matrix(c("1", as.character(p)), ncol = 1)
  as.character(rcdd::qmatmult(Ymat, pfull))
}

# Index set (0-based) of entries equal to the extremum value.
active_set <- function(values, extremum) which(values == extremum) - 1L
