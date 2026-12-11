#!/usr/bin/env bash
# Verify co-tauri-cmds independently: unit + integration tests, then formatting.
# Run from anywhere; paths are resolved relative to this script.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo test -p co-tauri-cmds
cargo fmt --check -p co-tauri-cmds
echo "co-tauri-cmds: OK"
