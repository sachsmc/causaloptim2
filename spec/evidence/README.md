`bellot_check.R`: exact-arithmetic checks of Bellot (2026) intervals vs causaloptim 1.1.0 (proposal §10.1). Future-project evidence.

`interventional_direct/idir{1,2,3}.R`: stock causaloptim 1.1.0 silently mis-completes the corpus query of
`interventional_direct` (deviation D4, `spec/query-language.md` §5.7; `spec/reports/path-completion.md` §6). Run in
order (`idir1.R` saves the problem to `$IDIR_RDS`, default `$TMPDIR/idir.rds`): 12/64 `c0` coefficients differ from the
correct α (step 1); in 20,000 random models the 1.x upper bound excludes the true effect in 140 (step 2); 1.1.0 is
correct on the explicit nesting (step 3).
