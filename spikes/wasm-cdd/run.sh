#!/usr/bin/env bash
# F4 WASM spike: reproduce every measurement in spec/decisions/wasm.md.
#
#   spikes/wasm-cdd/run.sh            # fetch, build, run, write results/
#
# Env knobs: REPS (cddlib repetitions, default 3), LRS_REPS (default 1), SKIP_LRS=1,
#            ASSETS=1 (regenerate assets/ from causaloptim+rcdd first; needs R),
#            WASI_SDK_PATH (default ~/.local/opt/wasi-sdk-34.0-x86_64-linux).
# Needs: cargo/rustup (toolchain from rust-toolchain.toml), gcc+make (native GMP is the
# system libgmp), python3 (stdlib), Node 24, curl, git. Everything else is fetched into
# .cache/ (gitignored) or ~/.local/opt (wasi-sdk), never system-wide.
set -euo pipefail
cd "$(dirname "$0")"
source scripts/env.sh
REPS=${REPS:-3}
LRS_REPS=${LRS_REPS:-1}
RES=results
OUT=$CACHE/out
mkdir -p "$CACHE/src" "$OUT" "$RES"
log() { printf '\n== %s\n' "$*" >&2; }

# ---------------------------------------------------------------- 0. inputs
if [[ ${ASSETS:-0} == 1 ]]; then
  log "regenerating assets/ with causaloptim + rcdd"
  Rscript assets/dump.R
fi

# ---------------------------------------------------------------- 1. sources (pinned)
fetch() { # url sha256 dest
  if [[ ! -f $3 ]]; then curl -sSL -o "$3.part" "$1" && mv "$3.part" "$3"; fi
  echo "$2  $3" | sha256sum -c --quiet -
}
log "fetching pinned sources"
fetch https://gmplib.org/download/gmp/gmp-6.3.0.tar.xz \
  a3c2b80201b89e68616f4ad30bc66aee4927c3ce50e33929ca819d5c43538898 "$CACHE/src/gmp-6.3.0.tar.xz"
fetch https://cgm.cs.mcgill.ca/~avis/C/lrslib/archive/lrslib-073a.tar.gz \
  7fb16ad5c2b7380ef8deaecbfaf53599eef074fd225012aa431b76ee0bded6a6 "$CACHE/src/lrslib-073a.tar.gz"
[[ -d $GMP_SRC ]] || tar -C "$CACHE/src" -xJf "$CACHE/src/gmp-6.3.0.tar.xz"
[[ -d $LRSLIB_DIR ]] || tar -C "$CACHE/src" -xzf "$CACHE/src/lrslib-073a.tar.gz"
CDD_COMMIT=a6fd62f
if [[ ! -d $CDDLIB_DIR ]]; then
  git clone -q https://github.com/cddlib/cddlib.git "$CDDLIB_DIR"
fi
git -C "$CDDLIB_DIR" checkout -q "$CDD_COMMIT"

# ---------------------------------------------------------------- 2. toolchains
if [[ ! -x $WASI_SDK/bin/clang ]]; then
  log "installing wasi-sdk 34 into $(dirname "$WASI_SDK")"
  mkdir -p "$(dirname "$WASI_SDK")"
  curl -sSL https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-34/wasi-sdk-34.0-x86_64-linux.tar.gz \
    | tar -C "$(dirname "$WASI_SDK")" -xz
fi
rustup target add wasm32-wasip1 wasm32-unknown-unknown >/dev/null 2>&1
WASM_BINDGEN=${WASM_BINDGEN:-$(command -v wasm-bindgen || echo "$HOME/.local/bin/wasm-bindgen")}
if [[ ! -x $WASM_BINDGEN ]] || [[ $("$WASM_BINDGEN" --version) != "wasm-bindgen 0.2.130" ]]; then
  log "installing wasm-bindgen-cli 0.2.130 into ~/.local"
  cargo install wasm-bindgen-cli --version 0.2.130 --locked --root "$HOME/.local"
  WASM_BINDGEN=$HOME/.local/bin/wasm-bindgen
fi
log "building GMP 6.3.0 for wasm32-wasip1"
bash scripts/build_gmp_wasm.sh "$GMP_SRC" "$GMP_WASM" "$WASI_SDK"

{
  echo "date: $(date -Iseconds)"
  echo "cpu: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | xargs)"
  echo "rustc: $(rustc --version)"
  echo "gcc: $(gcc --version | head -1)"
  echo "wasi-sdk clang: $("$WASI_SDK/bin/clang" --version | head -1)"
  echo "node: $(node --version)"
  echo "wasm-bindgen: $("$WASM_BINDGEN" --version)"
  echo "system libgmp: $(dpkg-query -W -f='${Version}' libgmp10 2>/dev/null || ls /usr/lib/x86_64-linux-gnu/libgmp.so.* 2>/dev/null | head -1)"
  echo "cddlib: $(git -C "$CDDLIB_DIR" log --oneline -1)"
  echo "lrslib: 073a; GMP: 6.3.0 (wasm build: --host=none --disable-assembly, -O2)"
  echo "REPS=$REPS LRS_REPS=$LRS_REPS"
} > "$RES/env.txt"

# ---------------------------------------------------------------- 3. build + measure
M=$RES/measurements.jsonl
: > "$M"
gmp_for() { [[ $1 == *-gmp ]] && echo "$GMP_WASM" || true; }
build() { # feature target [extra-features] -> builds into .cache/target/<feature>[-bg]
  local f=$1 t=$2 extra=${3:-} dir=$CACHE/target/$1${3:+-bg} what="--bin spike"
  [[ $t == wasm32-unknown-unknown ]] && what="--lib"
  local gp=""; [[ $t == wasm32* ]] && gp=$(gmp_for "$f")
  GMP_PREFIX=$gp CARGO_TARGET_DIR=$dir cargo build -q --release --target "$t" \
    --features "$f${extra:+,$extra}" $what
}
measure() { # option target case outfile timing-json [wasm]
  local cmp
  cmp=$(python3 scripts/compare.py "assets/ivtern_$3.rcdd.ext" "$4" || true)
  python3 scripts/record.py "$M" "$1" "$2" "$3" "$5" "$cmp" ${6:-}
}
last_json() { grep -o '{"backend".*}' | tail -1; }

HOST=$(rustc -vV | sed -n 's/^host: //p')
OPTIONS="cdd-gmp cdd-mini"
[[ ${SKIP_LRS:-0} == 1 ]] || OPTIONS="$OPTIONS lrs-gmp lrs-mini"
for f in $OPTIONS; do
  reps=$REPS; [[ $f == lrs-* ]] && reps=$LRS_REPS
  log "$f: native ($HOST)"
  build "$f" "$HOST"
  for c in min max; do
    o=$OUT/native-$f-$c.ext
    j=$("$CACHE/target/$f/$HOST/release/spike" "assets/ivtern_$c.ine" "$o" "$reps" 2>/dev/null | last_json)
    measure "$f" native "$c" "$o" "$j"
  done

  log "$f: wasm32-wasip1 (Node $(node --version) WASI)"
  build "$f" wasm32-wasip1
  w=$CACHE/target/$f/wasm32-wasip1/release/spike.wasm
  for c in min max; do
    o=$OUT/wasip1-$f-$c.ext
    j=$(node --no-warnings scripts/run_wasi.mjs "$w" "assets/ivtern_$c.ine" "$o" "$reps" 2>/dev/null | last_json)
    measure "$f" wasip1 "$c" "$o" "$j" "$w"
  done

  if [[ $f == cdd-* ]]; then
    log "$f: wasm32-unknown-unknown + wasm-bindgen (browser ABI)"
    build "$f" wasm32-unknown-unknown bindgen
    pkg=$CACHE/bindgen-$f
    "$WASM_BINDGEN" --target nodejs --out-dir "$pkg" \
      "$CACHE/target/$f-bg/wasm32-unknown-unknown/release/wasm_cdd_spike.wasm"
    node scripts/wasm_info.mjs "$pkg/wasm_cdd_spike_bg.wasm" > "$RES/imports-bindgen-$f.txt"
    for c in min max; do
      o=$OUT/bindgen-$f-$c.ext
      j=$(node scripts/run_bindgen.mjs "$pkg" "assets/ivtern_$c.ine" "$o" "$reps" \
            | sed 's/"backend":"wasm-bindgen[^"]*"/"backend":"bindgen"/')
      measure "$f" bindgen "$c" "$o" "$j" "$pkg/wasm_cdd_spike_bg.wasm"
    done
  fi
done

# ---------------------------------------------------------------- 4. table
log "summary (also in $RES/table.md)"
python3 scripts/summarize.py "$M" assets/rcdd_timing.txt "$RES/table.md"
if grep -q '"exact": false' "$M"; then
  echo "WARNING: some outputs differ from rcdd (see $M)" >&2
fi
