#!/usr/bin/env bash
# Build full GMP 6.3.0 for wasm32-wasip1 with wasi-sdk (generic C, no assembly).
# Production wasm builds use full GMP (never mini-gmp): spec/decisions/wasm.md.
#
# usage: build_gmp_wasm.sh <gmp-src-dir> <install-prefix> <wasi-sdk-dir>
#
# The GMP tarball is pinned in spikes/wasm-cdd/run.sh:
#   https://gmplib.org/download/gmp/gmp-6.3.0.tar.xz
#   sha256 a3c2b80201b89e68616f4ad30bc66aee4927c3ce50e33929ca819d5c43538898
# This script is the production copy promoted from the F4 spike; CI caches its
# output keyed on (GMP version, wasi-sdk version).
set -euo pipefail
src=$(realpath "$1") prefix=$(realpath -m "$2") sdk=$(realpath "$3")
build=$(dirname "$prefix")/gmp-wasm-build
if [[ -f $prefix/lib/libgmp.a ]]; then echo "GMP (wasm) already built: $prefix"; exit 0; fi
rm -rf "$build" && mkdir -p "$build" && cd "$build"
# --host=none selects GMP's portable C implementation; ABI=longlong is irrelevant there.
# CC_FOR_BUILD builds GMP's table generators natively. C++ off; static only.
CC="$sdk/bin/clang --target=wasm32-wasip1 --sysroot=$sdk/share/wasi-sysroot" \
CFLAGS="-O2 -D_WASI_EMULATED_SIGNAL -D_WASI_EMULATED_GETPID" \
LIBS="-lwasi-emulated-signal -lwasi-emulated-getpid" \
AR="$sdk/bin/llvm-ar" RANLIB="$sdk/bin/llvm-ranlib" NM="$sdk/bin/llvm-nm" \
CC_FOR_BUILD=gcc \
  "$src/configure" --host=none --build="$("$src/config.guess")" --prefix="$prefix" \
  --disable-assembly --disable-shared --enable-static --disable-cxx > configure.log 2>&1 \
  || { tail -30 configure.log; exit 1; }
make -j"$(nproc)" > make.log 2>&1 || { tail -40 make.log; exit 1; }
make install > install.log 2>&1
echo "GMP (wasm) installed: $prefix"
