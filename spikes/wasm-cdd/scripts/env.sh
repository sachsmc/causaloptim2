#!/usr/bin/env bash
# Shared environment for the F4 spike scripts (sourced by run.sh).
SPIKE_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
export PATH="$HOME/bin:/home/micsac/.nvm/versions/node/v24.13.0/bin:$PATH"
CACHE=${SPIKE_CACHE:-$SPIKE_DIR/.cache}
WASI_SDK=${WASI_SDK_PATH:-$HOME/.local/opt/wasi-sdk-34.0-x86_64-linux}
export WASI_SYSROOT=$WASI_SDK/share/wasi-sysroot
export CDDLIB_DIR=$CACHE/src/cddlib
export LRSLIB_DIR=$CACHE/src/lrslib-073a
export MINI_GMP_DIR=$CACHE/src/gmp-6.3.0/mini-gmp
GMP_SRC=$CACHE/src/gmp-6.3.0
GMP_WASM=$CACHE/gmp-wasm
# cc-rs: C compiler/archiver per wasm target
for t in wasm32_wasip1 wasm32_unknown_unknown; do
  export CC_$t="$WASI_SDK/bin/clang"
  export AR_$t="$WASI_SDK/bin/llvm-ar"
done
export CFLAGS_wasm32_wasip1="--sysroot=$WASI_SYSROOT"
