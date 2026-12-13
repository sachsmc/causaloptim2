#!/usr/bin/env bash
# Build the production co-wasm module for wasm32-unknown-unknown + wasm-bindgen.
#
#   scripts/build_wasm.sh [out-dir]
#
# Env knobs:
#   WASI_SDK_PATH  wasi-sdk 34 dir (default ~/.local/opt/wasi-sdk-34.0-x86_64-linux)
#   GMP_SRC        extracted gmp-6.3.0 source dir (default: fetched into .cache/)
#   GMP_WASM       wasm GMP install prefix (default: .cache/gmp-wasm)
#   OUT_DIR        wasm-bindgen output pkg dir (default: target/wasm-bindgen/co-wasm)
#   CARGO_TARGET_DIR override (default: target/)
#
# Needs: cargo/rustup (wasm32-unknown-unknown target), Node 24 on PATH,
# wasm-bindgen CLI 0.2.130 (~/.local/bin), wasi-sdk 34, curl, gcc, make.
# co-engine must exist at crates/co-engine with `pub mod api` providing
#   compile, solve, evaluate, export, explain_data, certificates, check,
#   parse, version   each (&str) -> String.
#
# The module has no imports other than wasm-bindgen's (co-wasm supplies the
# C allocator and the WASI stubs; see crates/co-wasm/src/lib.rs), so the
# --target nodejs bindings run in Node; --target web bindings are emitted
# separately for the Vite/Web Worker bundle. Neither needs a WASI shim.
# Bundle sizes are printed at the end (raw + gzip).
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
export PATH="$HOME/.local/bin:$PATH"
WASI_SDK=${WASI_SDK_PATH:-$HOME/.local/opt/wasi-sdk-34.0-x86_64-linux}
export WASI_SYSROOT=$WASI_SDK/share/wasi-sysroot
CACHE=$ROOT/target/wasm-cache
GMP_WASM=${GMP_WASM:-$CACHE/gmp-wasm}
GMP_SRC=${GMP_SRC:-$CACHE/src/gmp-6.3.0}
OUT_DIR=${OUT_DIR:-$ROOT/target/wasm-bindgen/co-wasm}
WASM_BINDGEN=${WASM_BINDGEN:-$(command -v wasm-bindgen || echo "$HOME/.local/bin/wasm-bindgen")}

# cc-rs: C compiler/archiver per wasm target
export CC_wasm32_unknown_unknown=$WASI_SDK/bin/clang
export AR_wasm32_unknown_unknown=$WASI_SDK/bin/llvm-ar

# GMP 6.3.0 wasm build (cached; ~35s on first run)
if [[ ! -f $GMP_SRC/configure ]]; then
  mkdir -p "$(dirname "$GMP_SRC")"
  echo "fetching GMP 6.3.0 (pinned)"
  # gmplib.org is sometimes unreachable from CI runners; the GNU mirror serves the same
  # tarball, and the checksum below pins it either way.
  curl -sSL --connect-timeout 20 --retry 2 -o "$CACHE/src/gmp-6.3.0.tar.xz" \
    https://gmplib.org/download/gmp/gmp-6.3.0.tar.xz ||
    curl -sSL --connect-timeout 20 --retry 2 -o "$CACHE/src/gmp-6.3.0.tar.xz" \
      https://ftpmirror.gnu.org/gnu/gmp/gmp-6.3.0.tar.xz
  echo "a3c2b80201b89e68616f4ad30bc66aee4927c3ce50e33929ca819d5c43538898  $CACHE/src/gmp-6.3.0.tar.xz" \
    | sha256sum -c --quiet -
  tar -C "$(dirname "$GMP_SRC")" -xJf "$CACHE/src/gmp-6.3.0.tar.xz"
fi
bash scripts/build_gmp_wasm.sh "$GMP_SRC" "$GMP_WASM" "$WASI_SDK"

rustup target add wasm32-unknown-unknown >/dev/null 2>&1 || true
echo "cargo build --release -p co-wasm --target wasm32-unknown-unknown"
GMP_PREFIX=$GMP_WASM cargo build --release -p co-wasm --target wasm32-unknown-unknown

WASM=$ROOT/target/wasm32-unknown-unknown/release/co_wasm.wasm
[[ -f $WASM ]] || { echo "ERROR: expected $WASM (crate must be named co-wasm)"; exit 1; }

echo "wasm-bindgen --target nodejs --out-dir $OUT_DIR $WASM"
rm -rf "$OUT_DIR" && mkdir -p "$OUT_DIR"
"$WASM_BINDGEN" --target nodejs --out-dir "$OUT_DIR" "$WASM"
# Browser worker package; separate bindings are required for the web target.
"$WASM_BINDGEN" --target web --out-dir "$ROOT/app/packages/engine/pkg" "$WASM"

{
  echo "node: $(node --version)"
  echo "wasm-bindgen: $("$WASM_BINDGEN" --version)"
  echo "wasi-sdk clang: $($WASI_SDK/bin/clang --version | head -1)"
  echo "rustc: $(rustc --version)"
  echo "GMP: 6.3.0 (wasm, --host=none --disable-assembly)"
} > "$OUT_DIR/build-env.txt"
cat "$OUT_DIR/build-env.txt"

echo "--- bundle size ---"
ls -lh "$OUT_DIR/co_wasm_bg.wasm"
echo "raw bytes: $(stat -c%s "$OUT_DIR/co_wasm_bg.wasm")"
echo "gzip bytes: $(gzip -c "$OUT_DIR/co_wasm_bg.wasm" | wc -c)"
echo "imports (must be only wasm-bindgen's):"
node scripts/inspect_wasm_imports.mjs "$OUT_DIR/co_wasm_bg.wasm"
echo "done: $OUT_DIR"
