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

## lrslib (`lrslib/`, feature `lrs`)

* Upstream: lrslib 7.3a by David Avis, `lrslib-073a.tar.gz` from
  <http://cgm.cs.mcgill.ca/~avis/C/lrslib/archive/> (sha256
  `7fb16ad5c2b7380ef8deaecbfaf53599eef074fd225012aa431b76ee0bded6a6`; 7.3 plus the 2025-10-10 gcc 15 patch).
* Licence: GPL-2.0-or-later (`lrslib/COPYING`).
* Contents: `lrslib.c`, `lrslib.h`, `lrsdriver.c`, `lrsdriver.h`, `lrsrestart.h`, `README`, `COPYING`, and from
  `lrsarith-011/` the files `lrslong.{c,h}`, `lrsgmp.{c,h}`, `README`, `COPYING`. All are unmodified except
  `lrslib.c`: an overflow check after the backtracking pivot exits `lrs_getnextbasis` before updating a damaged
  dictionary, so the shim can restart in wider arithmetic; a second patch nulls the linearity-matrix pointer after
  upstream frees it, allowing the shim to clean up that matrix on other failure paths without a double free.
  Reapply and test both patches when updating.
* Only compiled with the `lrs` feature (native targets only). `build.rs` compiles `../csrc/shim_lrs.c`, which
  `#include`s `lrslib.c`, three times as upstream's hybrid `lrs` binary does: 64-bit and 128-bit integers with
  overflow checks (`-DMA -DSAFE -DLRSLONG [-DB128]`) and GMP (`-DGMP`, the same GMP as cddlib, or mini-gmp with
  the `mini-gmp` feature). No OpenMP, no signal handlers, no timing.

To update lrslib: replace the files above from the new tarball, update the version and checksum here and in
`src/lrs.rs`, and re-run `cargo test -p co-poly --features lrs` (`tests/lrs.rs` checks lrslib against cddlib on the
whole corpus).

To update cddlib: replace the files from the new commit, update the commit above and the one in `src/lib.rs`, and
re-run `cargo test -p co-poly` (the corpus and rcdd-parity tests pin the expected output).
