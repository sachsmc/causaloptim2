# bindings/python — the `causaloptim2` Python package

The Python package (decision D3): the same API as the R package (the Python
column of `spec/api.md`), built with PyO3 + maturin over the Rust engine.

## Layout

- `src/lib.rs` — the PyO3 core: one JSON-in/JSON-out dispatch (`co_api`) with
  the same operations as the R binding's Rust glue
  (`bindings/r/causaloptim2/src/rust/src/lib.rs`, generated from it by
  `tools/adapt_r_dispatch.py`); the covariate operations (`condition_bounds`,
  `average_bounds`, `covariates`) are in the R source too, so both bindings share them.
- `python/causaloptim2/` — the API layer: `Model`, `Bounds`, `Problem`,
  `Evaluation`, `Certificates`, `BootstrapResult`, evaluation/bootstrap with
  numpy/pandas, networkx conversion, IO, and the `.pyi` type stubs.
- `tests/` — the pytest suite mirroring the R testthat suite
  (`bindings/r/causaloptim2/tests/testthat/`): the API sections of
  `spec/api.md`, the corpus, and the sensitivity-parameter grid.
- `examples/` — `covariates_and_bounds.py` (the settings a–f table, discrete and continuous
  covariate averages with bootstrap; the counterpart of the R vignette "Covariates and
  bounds") and `covariate_coverage.py` (the bootstrap coverage simulation).
- `scripts/cross_check.py` (+ `cross_check.R`) — solves every corpus case with
  both this package and the R package and asserts the bound-result JSON is
  identical.
- `tools/adapt_r_dispatch.py` — regenerates `src/lib.rs` from the R binding's
  dispatch (provenance; not needed for normal builds).

## Build and test

```sh
cd bindings/python
uv venv .venv && uv pip install --python .venv/bin/python maturin numpy pandas networkx pytest
.venv/bin/maturin develop
.venv/bin/python -m pytest tests/ -q
.venv/bin/python scripts/cross_check.py
```

Wheels: `.venv/bin/maturin build --release`. CI
(`.github/workflows/python-wheels.yml`) builds wheels for Linux, macOS
(x86_64 + arm64) and Windows, an sdist, and runs `maturin develop` + `pytest`.
Wheels use the stable ABI (`abi3-py310`), so one wheel per platform covers
`requires-python >=3.10`.

## Licensing and portability (decision D2)

The wheels are **GPL-2.0-or-later** because they bundle cddlib and lrslib
(vendored in `crates/co-poly`). Exact arithmetic uses the vendored mini-gmp
(`co-poly`'s `mini-gmp` feature, enabled in `Cargo.toml`), so the wheels need
**no system libraries** on any platform — no GMP to install on Linux, macOS or
Windows. Trade-off: exact arithmetic is ~8× slower than full GMP; the corpus
cross-check stays exact either way (of the 294 corpus cases, 292 give Python
and R the identical bound-result JSON, and 2 refuse on both sides with the
same diagnostic codes).

lrslib is POSIX-only (`<unistd.h>`/`<libgen.h>`/`<sys/time.h>`), so it is not
compiled for Windows MSVC (`Cargo.toml` gates the `lrs` feature off on msvc):
the Windows wheel is cddlib-only, `backend="lrslib"` fails with a clear error
there, and the engine `version` op does not list lrslib on MSVC. Linux/macOS
wheels ship both backends. The wheel ships the GPL licence texts (`LICENSE`,
`LICENSING.md`, `crates/co-poly/COPYING`) via `license-files` (PEP 639).

`scripts/cross_check.py` prints the R build used (`packageVersion` and
install path): point `R_LIBS` at a fresh `R CMD INSTALL` build, because the
user library's causaloptim2 may be stale. Both-error cases compare the engine
diagnostic codes, not just "both errored".
