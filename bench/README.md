# bench/

The benchmarks and CI performance gates (decision D10: the models in the causaloptim 1.1.0 test suite) are created by card **P1**.

* `baseline-1.1.0.json` (card **F3**): causaloptim 1.1.0 timings for every corpus case. Each entry is the median of 5 runs of elapsed seconds for `create_causalmodel`, `create_linearcausalproblem`, `optimize_effect_2` and the two `rcdd::scdd` calls inside it. The file also records the machine (CPU, cores, memory, R, rcdd and igraph versions). Regenerate it with `Rscript corpus/tools/extract.R` (see `corpus/README.md`). The P1 gates compare against these numbers, so regenerate only on the reference machine. The two known path-completion failures record the failing stage.
* `r-baseline/` holds the earlier causaloptim 1.1.0 timing scripts (proposal section 1.3) and is kept as is. The F3 baseline supersedes it.
