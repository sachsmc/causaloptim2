# Coverage of causaloptim 1.1.0 model-building calls

Every `test_that` block in `tests/testthat/` and every vignette code line that calls `analyze_graph()`, `create_causalmodel()` or
`create_linearcausalproblem()`, mapped to the corpus case ids. `corpus/tools/extract.R` scans the sources and stops if this table
(`COVERAGE` in `corpus/tools/cases.R`) and the scan disagree, so an unmapped call cannot go unnoticed.

Scan: 31 blocks/lines found, 31 mapped, 0 unmapped.

## tests/testthat/test-known-bounds.R

| line | `test_that` block | calls (lines) | cases |
|---|---|---|---|
| 1 | ## simple unconfounded X -> Y | 8 | `unconfounded_xy` |
| 20 | ## simple confounded X -> Y | 26, 40 | `confounded_xy`, `confounded_x3_2v0` |
| 49 | instrumental variable | 59, 85, 98, 112, 116 | `iv_ate`, `iv_monotone`, `iv_complier_defier`, `iv_treated_nonlinear` |
| 129 | Mediator | 143, 155, 169, 193, 211, 223, 239 | `med_total`, `med_total_alt`, `med_cde`, `med_cde_mono`, `med_nde`, `med_nde_mono`, `med_nde_arvid` |
| 251 | Multiple IV numeric comparison | 261, 265 | `two_ivs` |
| 299 | Missing paths filling in works properly | none | `med_xleft_implicit`, `med_xleft_explicit` (indirect: parse_effect()/list_to_path() only; the graph of b1 and the query p{Y(X = 1) = 1} are the case med_xleft_implicit (and its explicit nesting med_xleft_explicit).) |
| 371 | IV with outcome dependent sampling | 379, 381, 390, 392 | `ods_case_control`, `ods_iv` |
| 403 | Sina's problem in different orders | 425, 428, 431 | `iv_y3_true`, `iv_y3_eff1`, `iv_y3_eff2` |

## tests/testthat/test-certification.R

| line | `test_that` block | calls (lines) | cases |
|---|---|---|---|
| 39 | confounded X->Y (binary): certification validity and bounds agreement | 42 | `confounded_xy` |
| 82 | confounded X->Y (3-level Y): certification runs without error | 86 | `confounded_x3_2v0` |
| 103 | IV graph (Z->X->Y): certification validity and bounds agreement | 107 | `iv_ate` |
| 162 | IV graph rejects a distribution violating instrumental inequalities | 166 | `iv_ate` |
| 206 | mediator controlled direct effect: dual certification and bounds agreement | 210 | `med_cde` |
| 251 | guard: obj structure and iqR is NULL | 254 | `confounded_xy` |

## tests/testthat/test-check-linearity.R

| line | `test_that` block | calls (lines) | cases |
|---|---|---|---|
| 1 | ## regular and contaminated IV case | 12, 27 | `iv_contaminated`, `iv_yx_order` |
| 38 | ## interventional direct effects | 57, 65 | `interventional_direct` |

## tests/testthat/test-inequalities.R

| line | `test_that` block | calls (lines) | cases |
|---|---|---|---|
| 1 | ## iv inequalities and confounded | 8, 9, 18 | `iv_ate`, `confounded_xy` |

## tests/testthat/test-processing.R

| line | `test_that` block | calls (lines) | cases |
|---|---|---|---|
| 1 | text processing | 11, 25 | `confounded_x3_2v0`, `mr_ternary_iv` |

## tests/testthat/test-server.R

No block calls the three functions directly (the shiny `testServer` blocks reach `analyze_graph()` through `optimizeGraph()`). The blocks that build and solve a model:

| block | note | cases |
|---|---|---|
| `tests/testthat/test-server.R:894` Classic Balke-Pearl works 2 (shiny testServer; optimizeGraph() calls analyze_graph internally) | IV graph with explicit leftside, ATE. | `iv_ate` |
| `tests/testthat/test-server.R:1173` Classic Balke-Pearl works with monotone IV (optimizeGraph()) | IV graph, ATE, constraint X(Z = 1) >= X(Z = 0). | `iv_monotone` |
| `tests/testthat/test-server.R:1854` Natural direct effect works (optimizeGraph()) | graph X -> Y, X -> M, M -> Y, Ur -> M, Y with X on the left; effect p{Y(M(X = 0), X = 1) = 1} - p{Y(M(X = 0), X = 0) = 1}. | `rj_med_nde0` |

The other blocks of `test-server.R` test graph and query parsing and the input checks; their query strings are covered by `spec/syntax-inventory.md`.

## Other blocks that exercise corpus models without a direct call

* `tests/testthat/test-known-bounds.R:299` (Missing paths filling in works properly): parse_effect()/list_to_path() only; the graph of b1 and the query p{Y(X = 1) = 1} are the case med_xleft_implicit (and its explicit nesting med_xleft_explicit). Cases: `med_xleft_implicit`, `med_xleft_explicit`.
* `tests/testthat/test-processing.R:1 (graph at :33 and :60)` (text processing, get_default_effect() on the IV + mediator graph): no analyze_graph call for this graph; it is the case iv_med_implicit / iv_med_explicit. Cases: `iv_med_implicit`, `iv_med_explicit`.

## vignettes/

| file:line | cases |
|---|---|
| `vignettes/example-code.Rmd:30` | `confounded_x3_1v0` |
| `vignettes/example-code.Rmd:34` | `confounded_x3_2v0` |
| `vignettes/example-code.Rmd:38` | `confounded_x3_2v1` |
| `vignettes/example-code.Rmd:55` | `two_ivs` |
| `vignettes/example-code.Rmd:69` | `iv_single_z1` |
| `vignettes/example-code.Rmd:83` | `iv_z4` |
| `vignettes/example-code.Rmd:266` | `meas_error_outcome` |
| `vignettes/hyperarc-example.Rmd:69` | `hyperarc_iv` |
| `vignettes/hyperarc-example.Rmd:192` | `hyperarc_iv` |
| `vignettes/shinyapp.Rmd:30` | `iv_monotone` |
| `vignettes/vertexenum-speed.Rmd:71` | `two_ivs` |
| `vignettes/certification.Rmd:90` | `confounded_xy` |
| `vignettes/certification.Rmd:201` | `iv_ate` |
| `vignettes/certification.Rmd:297` | `med_cde` |

`vignettes/example-code.Rmd:55`, `:69`, `:83` are in a chunk with `eval = FALSE` ("takes a few minutes" in 0.7; seconds in 1.1.0) and are included.

## RJ paper (`refs/jonzon2023-rjournal.md`, not part of the repository)

| line | cases |
|---|---|
| `refs/jonzon2023-rjournal.md:345` | `iv_ate` |
| `refs/jonzon2023-rjournal.md:874` | `rj_med_cde0`, `rj_med_cde1`, `rj_med_nde0`, `rj_med_nde1` |
| `refs/jonzon2023-rjournal.md:969` | `mr_ternary_iv` |

Line 454 is the schematic description of the `analyze_graph` workflow (no model). Sections 5.1 (mediation) and 5.2 (Mendelian randomization) are the cases `rj_med_*` and `mr_ternary_iv`, with the published data as `extra_points`.

## Case -> sources

| case | sources |
|---|---|
| `unconfounded_xy` | `tests/testthat/test-known-bounds.R:8` |
| `confounded_xy` | `tests/testthat/test-known-bounds.R:26`, `tests/testthat/test-certification.R:42`, `tests/testthat/test-inequalities.R:18`, `vignettes/example-code.Rmd:30`, `vignettes/certification.Rmd:90` |
| `confounded_x3_2v0` | `tests/testthat/test-known-bounds.R:40`, `tests/testthat/test-certification.R:86`, `tests/testthat/test-processing.R:11`, `vignettes/example-code.Rmd:34` |
| `confounded_x3_1v0` | `vignettes/example-code.Rmd:30` |
| `confounded_x3_2v1` | `vignettes/example-code.Rmd:38` |
| `iv_ate` | `tests/testthat/test-known-bounds.R:59`, `tests/testthat/test-certification.R:107`, `tests/testthat/test-certification.R:166`, `tests/testthat/test-inequalities.R:8`, `vignettes/certification.Rmd:201`, `refs/jonzon2023-rjournal.md:345` |
| `iv_monotone` | `tests/testthat/test-known-bounds.R:85`, `vignettes/shinyapp.Rmd:30`, `tests/testthat/test-server.R:1173` |
| `iv_complier_defier` | `tests/testthat/test-known-bounds.R:98` |
| `iv_treated_nonlinear` | `tests/testthat/test-known-bounds.R:112`, `tests/testthat/test-known-bounds.R:116` |
| `med_total` | `tests/testthat/test-known-bounds.R:143` |
| `med_total_alt` | `tests/testthat/test-known-bounds.R:155` |
| `med_cde` | `tests/testthat/test-known-bounds.R:169`, `tests/testthat/test-certification.R:210`, `vignettes/certification.Rmd:297` |
| `med_cde_mono` | `tests/testthat/test-known-bounds.R:193` |
| `med_nde` | `tests/testthat/test-known-bounds.R:211` |
| `med_nde_mono` | `tests/testthat/test-known-bounds.R:223` |
| `med_nde_arvid` | `tests/testthat/test-known-bounds.R:239` |
| `two_ivs` | `tests/testthat/test-known-bounds.R:265`, `vignettes/example-code.Rmd:55`, `vignettes/vertexenum-speed.Rmd:71` |
| `ods_case_control` | `tests/testthat/test-known-bounds.R:379`, `tests/testthat/test-known-bounds.R:381` |
| `ods_iv` | `tests/testthat/test-known-bounds.R:390`, `tests/testthat/test-known-bounds.R:392` |
| `iv_y3_true` | `tests/testthat/test-known-bounds.R:425` |
| `iv_y3_eff1` | `tests/testthat/test-known-bounds.R:428` |
| `iv_y3_eff2` | `tests/testthat/test-known-bounds.R:431` |
| `iv_contaminated` | `tests/testthat/test-check-linearity.R:12` |
| `iv_yx_order` | `tests/testthat/test-check-linearity.R:27` |
| `interventional_direct` | `tests/testthat/test-check-linearity.R:57`, `tests/testthat/test-check-linearity.R:65` |
| `mr_ternary_iv` | `refs/jonzon2023-rjournal.md:969`, `tests/testthat/test-processing.R:25` |
| `rj_med_cde0` | `refs/jonzon2023-rjournal.md:874` |
| `rj_med_cde1` | `refs/jonzon2023-rjournal.md:874` |
| `rj_med_nde0` | `refs/jonzon2023-rjournal.md:874`, `tests/testthat/test-server.R:1292` |
| `rj_med_nde1` | `refs/jonzon2023-rjournal.md:874` |
| `hyperarc_iv` | `vignettes/hyperarc-example.Rmd:69`, `vignettes/hyperarc-example.Rmd:192` |
| `iv_z4` | `vignettes/example-code.Rmd:83` |
| `iv_single_z1` | `vignettes/example-code.Rmd:69` |
| `meas_error_outcome` | `vignettes/example-code.Rmd:266` |
| `iv_med_implicit` | `tests/testthat/test-processing.R:33`, `spec/query-language.md section 5.6` |
| `iv_med_explicit` | `tests/testthat/test-processing.R:33`, `spec/query-language.md section 5.6` |
| `med_xleft_implicit` | `tests/testthat/test-known-bounds.R:334`, `spec/query-language.md section 5.6` |
| `med_xleft_explicit` | `tests/testthat/test-known-bounds.R:334`, `spec/query-language.md section 5.6` |
| `chain_m1m2_stretch` | `tests/testthat/test-known-bounds.R:302` |
