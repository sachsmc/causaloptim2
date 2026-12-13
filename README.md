# causaloptim2

Tight symbolic bounds on causal effects: a ground-up rewrite of
[causaloptim](https://github.com/sachsmc/causaloptim) with an exact-arithmetic Rust engine, a desktop and web app,
a CLI, and R and Python packages.

**Status:** pre-release. The design is in [`spec/proposal.md`](spec/proposal.md). Work is tracked on the Hermes Kanban
board `causaloptim2` (proposal §11).

## Layout (planned; created by card F1)

```
crates/        Rust engine (co-model, co-query, co-lp, co-poly, co-bounds, co-cert, co-cov, co-engine, co-wasm, co-tauri-cmds, co-gen, co-cli; co-bench: benchmarks)
app/           TypeScript UI (React) + Tauri 2 desktop shell; WASM web build
bindings/r/    causaloptim2 R package (extendr)
bindings/python/  causaloptim2 Python package (PyO3/maturin)
corpus/        golden test corpus extracted from causaloptim 1.1.0
bench/         1.1.0 timing baseline, performance gate (bench/compare) and results (bench/README.md)
docs/          Quarto book
spec/          proposal, schemas, grammar, decisions, reports
refs/          papers (gitignored)
```

## Related

* Theory and formal proofs: `~/Code/causaloptim-lean` (Lean 4 / Mathlib, Verso site).
* Sachs, Jonzon, Sjölander & Gabriel (2023), *A general method for deriving tight symbolic bounds on causal effects*, JCGS 32(2).
* Jonzon, Sachs & Gabriel (2023), *Accessible computation of tight symbolic bounds on causal effects using an intuitive graphical interface*, R Journal 15(4).
* Jonzon, Gabriel, Sjölander & Sachs (2025), *Adding covariates to bounds: what is the question?*, Journal of Causal Inference 13(1), 20250004, doi:10.1515/jci-2025-0004 (preprint arXiv:2502.03156).
