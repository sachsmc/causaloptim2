# Licensing

causaloptim2 is dual-tracked by design (decision **D2** in `spec/proposal.md`): the core is MIT, and anything that
bundles a GPL vertex-enumeration library is GPL-2.0-or-later.

## MIT: the core

Licensed under the MIT license in [`LICENSE`](LICENSE) (Copyright (c) 2026 Michael C Sachs):

| Component | License |
|---|---|
| `crates/co-model`, `co-query`, `co-lp`, `co-bounds`, `co-cert`, `co-cov` | MIT |
| `crates/co-cli` (binary `causaloptim2`), `crates/co-wasm` | MIT (see the caveat below) |
| `spec/`, `corpus/`, `docs/`, `bench/` | MIT unless a file says otherwise |

## GPL-2.0-or-later: anything with cddlib or lrslib

cddlib and lrslib are GPL-2.0-or-later. Linking or bundling either one makes the combined work GPL-2.0-or-later:

| Component | License | Why |
|---|---|---|
| `crates/co-poly` | **GPL-2.0-or-later** | Will vendor cddlib (card E3); lrslib is a candidate backend |
| The desktop and web app bundle (`app/`) | GPL-2.0-or-later | Ships a binary that contains `co-poly` |
| The R package (`bindings/r/`) | GPL-2.0-or-later | Bundles `co-poly` |
| The Python wheels (`bindings/python/`) | GPL-2.0-or-later | Bundle `co-poly` |

## What this means in practice

* The MIT crates do not depend on `co-poly` unless a card says so. A crate that does depend on `co-poly` (for example
  an engine crate that calls vertex enumeration) is, as a distributed binary, GPL-2.0-or-later. When such a dependency
  is added, the card that adds it must update this file and the crate's `license` field, or put the dependency behind
  a Cargo feature so the default build stays MIT.
* `co-cli` and `co-wasm` are MIT as source. A build of either that links `co-poly` with a vendored cddlib is
  GPL-2.0-or-later as a binary.
* A permissive build needs a native Rust vertex enumerator instead of cddlib/lrslib (proposal §3.4); this is optional
  and later.
* The full GPL-2.0 text (`crates/co-poly/COPYING`) and cddlib's own notices are added when cddlib is vendored (card E3).
* Each crate's `Cargo.toml` carries an SPDX `license` field matching the tables above.
