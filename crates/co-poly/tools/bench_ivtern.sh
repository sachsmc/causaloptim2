#!/usr/bin/env bash
# Interleaved IV-ternary H->V benchmark: co-poly (dynamic GMP, static GMP) vs rcdd scdd.
# Usage: bash crates/co-poly/tools/bench_ivtern.sh [ROUNDS] [REPS]
# Static GMP uses the system libgmp.a via a GMP_PREFIX of symlinks (Debian/Ubuntu layout).
set -euo pipefail
cd "$(dirname "$0")/../../.."
export PATH="$HOME/bin:$PATH"
ROUNDS=${1:-3}
REPS=${2:-7}
S=${TMPDIR:-/tmp}/co-poly-gmpstatic
mkdir -p "$S/include" "$S/lib"
ln -sf /usr/include/x86_64-linux-gnu/gmp.h "$S/include/gmp.h"
ln -sf /usr/lib/x86_64-linux-gnu/libgmp.a "$S/lib/libgmp.a"
cargo build -q --release -p co-poly --example bench_ivtern
GMP_PREFIX=$S CARGO_TARGET_DIR=target/gmp-static cargo build -q --release -p co-poly --example bench_ivtern
echo "machine: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | xargs); $(rustc --version); $(gcc --version | head -1)"
for r in $(seq "$ROUNDS"); do
  echo "== round $r: co-poly, system libgmp.so"
  target/release/examples/bench_ivtern "$REPS"
  echo "== round $r: co-poly, static libgmp.a"
  target/gmp-static/release/examples/bench_ivtern "$REPS"
  echo "== round $r: rcdd"
  Rscript crates/co-poly/tools/rcdd_bench_ivtern.R "$REPS"
done
