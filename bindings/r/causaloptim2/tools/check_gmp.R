# Check for the system GMP library required by co-poly (vendored cddlib).
# Decision D2 / spec/decisions/wasm.md (R package B3): system GMP, as rcdd
# does. Fails fast with install guidance instead of a cryptic link error.
# Override locations: GMP_PREFIX (co-poly links <prefix>/lib/libgmp.a
# statically and uses <prefix>/include/gmp.h).

.gmp_prefix <- Sys.getenv("GMP_PREFIX", unset = "")
.gmp_from_pkgconfig <- function() {
  if (!nzchar(Sys.which("pkg-config"))) return(FALSE)
  suppressWarnings(system2("pkg-config", c("--exists", "gmp")) == 0)
}
.gmp_header_found <- any(vapply(
  c("/usr/include/gmp.h", "/usr/include/x86_64-linux-gnu/gmp.h",
    "/usr/local/include/gmp.h", "/opt/homebrew/include/gmp.h",
    "C:/rtools44/x86_64-w64-mingw32/include/gmp.h",
    "C:/rtools43/x86_64-w64-mingw32/include/gmp.h"),
  file.exists, logical(1)
))

if (nzchar(.gmp_prefix)) {
  if (!file.exists(file.path(.gmp_prefix, "include", "gmp.h"))) {
    stop("GMP_PREFIX is set to '", .gmp_prefix,
         "' but ", file.path(.gmp_prefix, "include", "gmp.h"),
         " does not exist. Point GMP_PREFIX at a GMP prefix (include/gmp.h + lib/libgmp.a).",
         call. = FALSE)
  }
  message("Using GMP_PREFIX=", .gmp_prefix)
} else if (!.gmp_from_pkgconfig() && !.gmp_header_found) {
  stop("GMP (https://gmplib.org/) was not found on this system.\n",
       "The causaloptim2 R package needs the system GMP library (as rcdd does).\n",
       "Install it, e.g.:\n",
       "  Debian/Ubuntu: sudo apt-get install libgmp-dev\n",
       "  Fedora:          sudo dnf install gmp-devel\n",
       "  macOS:           brew install gmp\n",
       "  Windows (Rtools): GMP is provided by Rtools for your R version.\n",
       "Alternative: set GMP_PREFIX to a GMP prefix ",
       "(include/gmp.h + lib/libgmp.a).",
       call. = FALSE)
}
