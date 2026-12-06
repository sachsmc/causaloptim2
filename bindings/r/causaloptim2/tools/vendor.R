# Vendor Rust dependencies for CRAN offline builds.
# Run from the package root after any Cargo.toml change:
#   Rscript tools/vendor.R
options(rextendr.extendr_deps = list(`extendr-api` = "0.9.0"))
library(rextendr)
rextendr::vendor_pkgs()
rextendr::write_license_note()
