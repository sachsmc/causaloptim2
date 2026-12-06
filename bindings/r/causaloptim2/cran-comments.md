# cran-comments.md

## Test environments

* Linux (Ubuntu 22.04), R 4.5.3, rustc 1.90.0, cargo 1.90.0, system GMP 6.2.1
  (libgmp-dev). `R CMD build` followed by `R CMD check --as-cran` passes with
  **0 errors, 0 warnings, 1 NOTE** (verified 2026-12-06, see below). testthat:
  251 expectations in 3 files, 0 failures, 0 skips.

## NOTE (expected, pre-publication)

`R CMD check --as-cran` reports one NOTE under "CRAN incoming feasibility":
the URL `https://github.com/sachsmc/causaloptim2` returns 404 because the
repository is private/not yet published. It will resolve once the repository
is made public. "New submission" is expected for a first CRAN submission.

Tarball: `causaloptim2_0.1.0.tar.gz`, 6,471,869 bytes (~6.17 MiB), of which
`src/rust/vendor.tar.xz` is ~5.9 MB (78 vendored crates, xz-compressed) and
the vendored C sources (cddlib, mini-gmp, lrslib) are ~0.5 MB. The larger
CRAN size guidance only gives a NOTE above 5 MB; the vendored crates are
required by the CRAN Rust policy.

## Offline build

Rust dependencies are vendored (CRAN Rust policy): `src/rust/vendor.tar.xz`
plus `src/rust/vendor-config.toml` and `src/rust/Cargo.lock`. The local
crates `co-model`, `co-query`, `co-lp`, `co-bounds`, `co-cert` and `co-poly`
(with its vendored cddlib under `src/rust/crates/co-poly/vendor/`) ship as
plain source under `src/rust/crates/`; their `tests/`, `examples/`, `tools/`
and `benches/` directories are excluded from the CRAN tarball via
`.Rbuildignore` (build-time source only), and `tools/sync_crates.py` drops the
matching `[[example]]` / `[[bench]]` / `[[test]]` manifest tables so that the
bundled manifests still parse. The build works offline:

    CARGO_NET_OFFLINE=true R CMD build .
    CARGO_NET_OFFLINE=true R CMD check --as-cran causaloptim2_0.1.0.tar.gz

`src/Makevars` unzips `vendor.tar.xz`, writes the cargo vendor config, and
exports `CARGO_NET_OFFLINE=true`, so no network is needed at build time.
`configure` checks for `cargo`, `rustc >= 1.90` and the system GMP library
(`pkg-config` or `gmp.h`; see `tools/check_gmp.R`), and `Makevars` exports
R's `CC`/`CFLAGS` to cargo so `cc` (co-poly `build.rs`) compiles cddlib with
R's compiler. `SystemRequirements` in DESCRIPTION declares Cargo,
rustc >= 1.90, GMP and xz.

## Vendoring script

    Rscript tools/vendor.R

runs `rextendr::vendor_pkgs()` (`cargo vendor --locked` -> `vendor.tar.xz`
+ `vendor-config.toml`) and `rextendr::write_license_note()`. When the core
crates change, first refresh them with `python3 tools/sync_crates.py`
(from the monorepo root), then re-run `tools/vendor.R`.

## License

GPL-2.0-or-later (decision D2): the package bundles `co-poly`, which vendors
cddlib (GPL-2.0-or-later). DESCRIPTION declares `License: GPL (>= 2)` and
`Copyright: See file inst/COPYRIGHTS`; `inst/COPYRIGHTS` holds the bundling
and copyright note (the full GPL-2 text is in `crates/co-poly/COPYING` of
the repository). Copyright holders of the shipped C sources are declared
with the `cph` role in `Authors@R` (Komei Fukuda for cddlib; David Avis for
lrslib 7.3a, which ships with the bundled `co-poly` crate but is not compiled
because the engine is built with the cddlib feature only; Free Software
Foundation, Inc. for mini-gmp / the GPL). `LICENSE.note` (package root)
lists every vendored Rust crate.
