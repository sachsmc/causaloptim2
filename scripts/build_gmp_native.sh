#!/usr/bin/env bash
# Build a static, position-independent GMP 6.3.0 for redistributable native builds
# (the macOS desktop app; usable on Linux too) and print the install prefix.
#
#   scripts/build_gmp_native.sh <install-prefix>
#
# Then build with GMP_PREFIX=<install-prefix>: co-poly's build.rs links
# <prefix>/lib/libgmp.a statically and compiles cddlib against <prefix>/include, so the
# binary has no runtime GMP dependency (D1). Recipe: spec/decisions/wasm.md, "Native app
# (Tauri) and Python wheels (B5): static GMP".
#
# * x86_64 builds use --enable-fat: GMP otherwise tunes its assembly to the build
#   machine's CPU and can die with SIGILL on users' older CPUs. Fat binaries are an
#   x86 feature; arm64 builds use GMP's generic arm64 code, which runs on every Apple
#   Silicon Mac.
# * macOS: MACOSX_DEPLOYMENT_TARGET defaults to 11.0 (rustc's default for
#   aarch64-apple-darwin), so the archive does not target a newer macOS than the app.
# * GMP_CHECK=1 runs GMP's own test suite (`make check`) before installing.
#
# The tarball is the one build_wasm.sh pins (same sha256). Needs curl, a C compiler,
# make and m4. Portable bash: runs on macOS (bash 3.2) and Linux.
set -euo pipefail
[[ $# -eq 1 ]] || { echo "usage: $0 <install-prefix>" >&2; exit 2; }
mkdir -p "$1"
prefix=$(cd "$1" && pwd)
if [[ -f $prefix/lib/libgmp.a && -f $prefix/include/gmp.h ]]; then
  echo "GMP (native, static) already built: $prefix"
  exit 0
fi

VERSION=6.3.0
SHA256=a3c2b80201b89e68616f4ad30bc66aee4927c3ce50e33929ca819d5c43538898
work=${GMP_BUILD_DIR:-$(dirname "$prefix")/gmp-native-build}
mkdir -p "$work"
tarball=$work/gmp-$VERSION.tar.xz

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}
if [[ ! -f $tarball ]] || [[ $(sha256 "$tarball") != "$SHA256" ]]; then
  echo "fetching GMP $VERSION (pinned)"
  # gmplib.org is sometimes unreachable from CI runners; the GNU mirror serves the same
  # tarball, and the checksum below pins it either way.
  curl -sSL --connect-timeout 20 --retry 2 -o "$tarball" \
    "https://gmplib.org/download/gmp/gmp-$VERSION.tar.xz" ||
    curl -sSL --connect-timeout 20 --retry 2 -o "$tarball" \
      "https://ftpmirror.gnu.org/gnu/gmp/gmp-$VERSION.tar.xz"
fi
got=$(sha256 "$tarball")
[[ $got == "$SHA256" ]] || { echo "GMP tarball checksum mismatch: $got" >&2; exit 1; }

rm -rf "$work/src" "$work/build"
mkdir -p "$work/src" "$work/build"
tar -C "$work/src" -xJf "$tarball"
src=$work/src/gmp-$VERSION

opts=(--prefix="$prefix" --enable-static --disable-shared --with-pic --disable-cxx)
case "$(uname -m)" in
  x86_64 | amd64 | i?86) opts+=(--enable-fat) ;;
esac
if [[ $(uname -s) == Darwin ]]; then
  export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-11.0}
fi
jobs=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 2)

cd "$work/build"
echo "configure ${opts[*]}"
"$src/configure" "${opts[@]}" > configure.log 2>&1 || { tail -40 configure.log; exit 1; }
make -j"$jobs" > make.log 2>&1 || { tail -40 make.log; exit 1; }
if [[ ${GMP_CHECK:-0} == 1 ]]; then
  make -j"$jobs" check > check.log 2>&1 || { grep -E "^(FAIL|ERROR)" -r tests/*.log tests/*/*.log | head -40; tail -40 check.log; exit 1; }
  echo "GMP make check: passed"
fi
make install > install.log 2>&1
echo "GMP (native, static) installed: $prefix"
