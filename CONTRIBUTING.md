# Contributing

The design is in [`spec/proposal.md`](spec/proposal.md); decisions D1-D14 at the top are binding. Licensing rules are in
[`LICENSING.md`](LICENSING.md): new core crates are MIT; anything that vendors cddlib or lrslib is GPL-2.0-or-later.

## Dev setup

* **Rust.** The toolchain is pinned to `1.90.0` (with `rustfmt` and `clippy`) by `rust-toolchain.toml`; `rustup` picks it
  up automatically. The workspace MSRV is `rust-version = "1.90"`. On the dev machine, `cargo`, `rustc` and `rustup`
  live in `~/bin`.
* **wasm.** The `wasm32-unknown-unknown` target is not installed by default: `rustup target add wasm32-unknown-unknown`.
  Only needed for the WASM cards (F4, A1).
* **Node / TypeScript.** The system node is v12, which is too old. Prepend
  `/home/micsac/.nvm/versions/node/v24.13.0/bin` to `PATH` for any JS work.
* **Python.** Python 3.14 without numpy. Use a virtualenv inside the worktree (`python3 -m venv .venv`); `.venv/` is
  gitignored.
* **R.** R 4.5.3 with causaloptim 1.1.0 (the reference implementation) and rcdd installed. Also available: quarto,
  pdflatex, julia. Not available: Stan, emscripten.
* Never use `sudo`. If a system package is missing, ask the maintainer rather than working around it.

## Layout

See the README. Rust crates live in `crates/`; the binary of `co-cli` is `causaloptim2`.

## Worktree and branch conventions

* `master` is always green. Work happens on a branch named `wt/<task_id>`, in a git worktree at
  `.worktrees/<task_id>` created from `master`:

  ```sh
  git worktree add .worktrees/<task_id> -b wt/<task_id> master
  ```

* `.worktrees/` is gitignored. One card, one branch, one worktree.
* Commit on your branch. Do not push. A reviewer verifies the card's acceptance criteria and merges with
  `git merge --no-ff wt/<task_id> -m "Merge <ID>: <title>"`.
* If a parent card's work is missing from your tree, say so on the card instead of re-implementing it. If the branch
  conflicts with `master` (other than lockfiles, which are regenerated), merge `master` into your branch.
* Lean work happens in worktrees of `~/Code/causaloptim-lean`.

## Running tests and checks

CI (`.github/workflows/rust.yml`) runs these three commands, and the clippy and test commands again
with the `lrs` feature; run them before requesting review:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Run the CLI with `cargo run -p co-cli -- --version`, which prints `causaloptim2 0.1.0`.

Run a single crate's tests with `cargo test -p co-model`. Run probes and scripts as script files, not as inline
`python3 -c` / `Rscript -e` one-liners.
