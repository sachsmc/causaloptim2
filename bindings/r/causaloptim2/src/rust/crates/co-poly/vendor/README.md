# Vendored C sources

Everything here is compiled by `../build.rs` with the `cc` crate; nothing is downloaded at build time.

## cddlib (`cddlib/`)

* Upstream: <https://github.com/cddlib/cddlib>, commit `a6fd62f111a79c7de4621777958a987885c5aadb`
  (2025-01-27, "Merge pull request #79"). This is the commit the F4 spike tested
  (`spec/decisions/wasm.md`).
* Licence: GPL-2.0-or-later (`cddlib/COPYING`); authors in `cddlib/AUTHORS`.
* Contents: `lib-src/` without the autotools files and without the generated `*_f.c`/`*_f.h`, plus `COPYING`,
  `AUTHORS`, `README.md` and `ChangeLog`. The files are unmodified (`git show a6fd62f:<path>`).
* `build.rs` generates the floating-point twins `*_f.c`/`*_f.h` (the `ddf_*` functions cddlib's GMP build uses to
  warm-start its LPs) with a port of the `SED_GMP` rule in upstream `lib-src/Makefile.gmp.am`. The port reproduces
  sed's per-line semantics (`g` vs first-match expressions); its output was checked to be byte-identical to the files
  upstream's `make` generates at this commit.
* Compiled with `-DGMPRATIONAL`: exact rational arithmetic (`mpq_t`), as in rcdd and in cddlib's `libcddgmp`.

## mini-gmp (`mini-gmp/`)

* Upstream: GMP 6.3.0 (`gmp-6.3.0.tar.xz`, sha256
  `a3c2b80201b89e68616f4ad30bc66aee4927c3ce50e33929ca819d5c43538898`), files `mini-gmp/mini-gmp.{c,h}` and
  `mini-gmp/mini-mpq.{c,h}`, unmodified.
* Licence: LGPL-3.0-or-later or GPL-2.0-or-later, at your option (`COPYING.LESSERv3`, `COPYINGv2`; the GPL-3 text
  that LGPL-3 builds on is at <https://www.gnu.org/licenses/gpl-3.0.txt>).
* Only compiled with the `mini-gmp` feature, a fallback for targets without GMP: exact, about 8× slower than GMP.
  `../csrc/mini/gmp.h` lets the unmodified cddlib sources include it as `<gmp.h>`.

To update cddlib: replace the files from the new commit, update the commit above and the one in `src/lib.rs`, and
re-run `cargo test -p co-poly` (the corpus and rcdd-parity tests pin the expected output).
