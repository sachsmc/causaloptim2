# corpus/relaxation/ -- graphs outside the Sachs et al. class (card X3)

Bellot (2026, arXiv:2611.33950v1, sections 4.1-4.4) gives four graphs that are linear programs under his Theorem 1 but
lie outside the class of Sachs et al. (2023, Proposition 2), because the drawn confounding is *narrower* than
Conditions 3-4. 2.0 solves the per-side merge of Conditions 3-4 (one latent common cause per side), exactly as
causaloptim 1.x did silently, and reports the relaxation (bound-result schema 1.3, member `relaxation`; `causaloptim2
check`). Bellot's own (sharper) methods are a future project (decisions D12-14) and are not implemented.

* `<id>.cobound` -- the **drawn** model: Bellot's latent sets, no `sides` override. Hand-written.
* `<id>.expected.json` -- causaloptim 1.1.0 on the **merged** model, in the format of `corpus/cases`
  (`corpus/README.md`), written by `Rscript corpus/tools/extract_x3.R` (deterministic). 1.x cannot be given the drawn
  model: it has one right-side latent `Ur` over the whole right side and one `Ul` over the left side; drawing the
  mediated chain with `Ur -> X, W` only puts `Y` on the left and fails ("No edges can go from right to left"). The
  member `relaxation_case` records the 1.x graph and why it is the merged one. The extra point is Bellot's table;
  where Bellot (or the card) prints the one-hyperedge interval, extract_x3.R checks it to the printed digits.
* The expected labels of these and of every other corpus model are in `corpus/sharpness-labels.json`.

Checked by `cargo test -p co-bounds --test relaxation_corpus` (term sets equal 1.x after canonical normalization;
exact values and active terms at the 20 sample points and Bellot's table; two independent instruments equal corpus case
`two_ivs`) and `cargo test -p co-bounds --test sharpness_labels` (labels, relaxation report, schema version).

| case | drawn latent sets | query | partition used | label | 1.1.0 at Bellot's table | Bellot |
|---|---|---|---|---|---|---|
| `bellot_mediated_chain` | {X, W} | ATE | R = {W, X, Y} (enlarged: OnlyR fails for R = {Y}) | valid; sharpness not guaranteed | [-12/25, 13/25] = [-0.48, 0.52] | sharp with Y pinned: [-0.08, 0.12] |
| `bellot_pair_chain_pns` | {X, W}, {W, Y} | PNS | R = {W, X, Y} | valid; sharpness not guaranteed | [0, 13/20] = [0, 0.65] | two hyperedges: [0, 0.6] |
| `bellot_pair_chain_py1` | {X, W}, {W, Y} | P(Y(X = 1) = 1) | R = {W, X, Y} | valid; sharpness not guaranteed | [7/20, 17/20] = [0.35, 0.85] | same |
| `bellot_iv_zx` | {Z, X}, {X, Y} | P(Y(X = 1) = 1) | R = {X, Y, Z} | valid; sharpness not guaranteed | [1539/10000, 7053/10000] | Balke-Pearl [0.283, 0.615] |
| `bellot_iv_zx_joint` | {Z, X}, {X, Y} | P(Y(X = 1) = 1, Z = 0) | R = {X, Y, Z} | valid; sharpness not guaranteed | [43/500, 697/1250] = [0.086, 0.5576] | one hyperedge [0.086, 0.558]; sharp [0.215, 0.468] |
| `bellot_two_ivs` | {X, Y} | ATE | L = {Z1, Z2}, R = {X, Y} | **sharp** (only the left-side latent is missing) | equal to `two_ivs` (112 / 112 terms) | his query weights by Z1, Z2 (Tier B1) |

Why two independent instruments are sharp: Corollary 2 concerns Condition 4 (right side) only. The bounds are
conditional on the left side, and Lean `CausalOptim.Bound.proposition4_tight` attains them with a uniform (product,
hence independent) distribution of the left-side response functions (`compatible_of_feasible`), which the drawn model
allows. The missing latent only implies the testable constraint P(Z1, Z2) = P(Z1) P(Z2), which the bounds do not use;
it is reported as the note `l_confounding_added`.
