# Licensing

causaloptim2 is dual-tracked by design (decision **D2** in `spec/proposal.md`): the core is MIT, and anything that
bundles a GPL vertex-enumeration library is GPL-2.0-or-later.

## MIT: the core

Licensed under the MIT license in [`LICENSE`](LICENSE) (Copyright (c) 2026 Michael C Sachs):

| Component | License |
|---|---|
| `crates/co-model`, `co-query`, `co-lp`, `co-bounds`, `co-cert`, `co-cov`, `co-gen` | MIT |
| `crates/co-cli` (binary `causaloptim2`) | MIT (see the caveat below) |
| `crates/co-bench` (benchmarks and `bench/compare`; `publish = false`, not distributed) | MIT as source; the benchmark executable links `co-poly`, the `compare` binary does not |
| `spec/`, `corpus/`, `docs/`, `bench/` | MIT unless a file says otherwise |

## GPL-2.0-or-later: anything with cddlib or lrslib

cddlib and lrslib are GPL-2.0-or-later. Linking or bundling either one makes the combined work GPL-2.0-or-later:

| Component | License | Why |
|---|---|---|
| `crates/co-poly` | **GPL-2.0-or-later** | Vendors cddlib (card E3) and, behind the `lrs` feature, lrslib 7.3a (card P2); `crates/co-poly/vendor/`, full GPL-2.0 text in `crates/co-poly/COPYING` |
| `crates/co-engine`, `co-wasm`, `co-tauri-cmds`, `app/packages/engine` | **GPL-2.0-or-later** | Engine and transports link or distribute the cddlib-backed engine |
| The desktop and web app bundle (`app/`) | GPL-2.0-or-later | Ships a binary that contains `co-poly` |
| The R package (`bindings/r/`) | GPL-2.0-or-later | Bundles `co-poly` |
| The Python wheels (`bindings/python/`) | GPL-2.0-or-later | Bundle `co-poly` |

## What this means in practice

* The MIT crates do not depend on `co-poly` unless a card says so. A crate that does depend on `co-poly` (for example
  an engine crate that calls vertex enumeration) is, as a distributed binary, GPL-2.0-or-later. When such a dependency
  is added, the card that adds it must update this file and the crate's `license` field, or put the dependency behind
  a Cargo feature so the default build stays MIT.
* `co-bounds` (card E5) does the latter: its default build has no `co-poly` dependency (the vertex enumeration goes
  through the `co_bounds::PolyBackend` trait), and the optional, non-default `cdd` feature adds `co-poly` and the
  `CddBackend`. A binary built with `co-bounds/cdd` is GPL-2.0-or-later. The `causaloptim2` binary (`co-cli`) enables it.
  The non-default `lrs` feature of `co-bounds`, `co-cli`, `co-cert` and `co-bench` (card P2) adds the vendored lrslib
  (`LrsBackend`, and lrslib in `AutoBackend`'s per-problem selection); it is GPL-2.0-or-later in the same way.
* `co-cli` is MIT as source, but a build linking `co-poly` with vendored cddlib is GPL-2.0-or-later as a binary.
* A permissive build needs a native Rust vertex enumerator instead of cddlib/lrslib (proposal §3.4); this is optional
  and later.
* The full GPL-2.0 text is in `crates/co-poly/COPYING`. cddlib's own notices (`COPYING`, `AUTHORS`) are in
  `crates/co-poly/vendor/cddlib/`, and the vendored GMP 6.3.0 mini-gmp files (LGPL-3.0-or-later or GPL-2.0-or-later;
  used only by co-poly's optional `mini-gmp` feature) are in `crates/co-poly/vendor/mini-gmp/` with their licence
  texts. The default build links the system GMP (LGPL-3.0-or-later or GPL-2.0-or-later); binaries that link GMP
  statically must ship its licence texts.
* Each crate's `Cargo.toml` carries an SPDX `license` field matching the tables above.
