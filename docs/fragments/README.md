# Documentation fragments for the app's explain mode

Short, plain pieces of text that the app (card **A5**, explain mode and contextual help) shows next to the matching step or
element. They are the **same source** as the book: [`reference/fragments.qmd`](../reference/fragments.qmd) includes these files
verbatim, so the book and the app cannot drift apart (proposal §7).

* One file per fragment, plain Markdown (paragraphs, bullet lists, `**bold**`, `*italic*`, inline code). No headings, no
  tables, no HTML, no images, about 150 words.
* Mathematical notation is written in plain text and Unicode (**P q = p**, **α**ᵀ**q**), so a fragment renders correctly
  in a plain Markdown renderer without KaTeX.
* The last paragraph of every fragment starts with `Sources:` and gives the citations. **Citations** are pandoc citations,
  `[@key, locator]`, with keys from [`../references.bib`](../references.bib). **Lean names** are inline code, relative to the
  namespace `CausalOptim` (`Bound.proposition4_valid` is `CausalOptim.Bound.proposition4_valid`). The correspondence page
  [`../reference/lean-correspondence.qmd`](../reference/lean-correspondence.qmd) says where each name is used.
* [`index.json`](index.json) is the machine-readable mapping that the app reads. It lists, for each fragment, the slot it fills,
  the `citations` of the explain step in the form of the engine's `explain_data` response (`{proposition, theorem}`; see
  `spec/api.md` §12), the cite keys and the Lean names.
* `python docs/tools/check_docs.py` checks that every fragment file is in the index, every cite key is in
  `references.bib`, every Lean name exists in the index generated from the Lean development, and that the mapping below
  agrees with `index.json`.

## Mapping to explain-mode steps

The five steps of explain mode are those of proposal §3.5; the `api_step` is the step id in the `steps` field of the engine's
`explain_data` request.

| Explain step | `api_step` | Fragment | Proposition and Lean theorem cited |
|---|---|---|---|
| 1. Response types | `response_types` | [`response-types.md`](response-types.md) | Prop. 1: `SCM.proposition1` |
| 2. The P matrix (heat map) | `p_matrix` | [`p-matrix.md`](p-matrix.md) | Prop. 2: `LR.condObs_eq_mulVec`, `LR.condObs_realizable` |
| 3. α | `alpha` | [`alpha.md`](alpha.md) | Prop. 3, Cor. 1: `Query.AtomicQuery.proposition3`, `Query.corollary1` |
| 4. The LP | `lp` | [`lp.md`](lp.md) | Prop. 4: `Bound.proposition4_valid`, `Bound.proposition4_tight` |
| 5. Dual vertices → bound terms | `dual_vertices`, `term_map` | [`dual-vertices-terms.md`](dual-vertices-terms.md) | §5, weak duality: `Bound.dual_certificate_le_lowerBound`, `Bound.upperBound_le_dual_certificate` |

## Mapping to contexts outside the five steps

| Context id | Where the app shows it | Fragment | Cited |
|---|---|---|---|
| `results.guarantee_label` | Info icon on the label of a bound (`sharp`, `valid_not_guaranteed_sharp`) and "learn more" in step 4 | [`valid-vs-sharp.md`](valid-vs-sharp.md) | Definitions 1–2; Prop. 4 |
| `covariates.sharpness_audit` | Covariate workflow, sharpness audit (ca versus co) | [`pointwise-vs-uniform.md`](pointwise-vs-uniform.md) | Definitions 3–5; Props 1–2 of arXiv:2502.03156; `Covariates.proposition1`, `Covariates.proposition2` |
| `model.used_vs_drawn` | "Model used versus model drawn" overlay, and the reason `r_confounding_added` of a `valid_not_guaranteed_sharp` label | [`corollary2-relaxation.md`](corollary2-relaxation.md) | Corollary 2; `Bound.proposition4_valid` |

## How to add or change a fragment

1. Write or edit the Markdown file. Keep it short and plain; do not claim anything that is not in a cited source. If a statement needs a
   hypothesis (for example "finite S"), the fragment carries it.
2. Add or update its entry in `index.json` and in the tables above.
3. Run `python docs/tools/check_docs.py`, then `quarto render docs`, and read the fragment on the rendered
   [fragments page](../reference/fragments.qmd).
