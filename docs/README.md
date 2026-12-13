# docs/

The causaloptim2 Quarto book: methods, theory, limitations, and the correspondence between engine and Lean theorems
(card **D1**; proposal §7, decisions D7 and D11). Tutorials with live code, the gallery of known bounds and the methods-paper
workflow chapter are card **D2**.

```
docs/
  _quarto.yml                  book configuration (chapters, Lean site URL `lean-site`, bibliography)
  index.qmd                    about, notation, how claims are backed
  01-what-bounds-are.qmd ...   chapters 1-11 (what bounds are ... Limitations)
  11-limitations.qmd
  12-tutorial-app.qmd ...      chapters 12-17: app, R, Python and CLI tutorials, gallery, workflow
  reference/
    lean-correspondence.qmd    GENERATED: paper result <-> Lean declaration <-> engine crate/function <-> status
    lean-readme-table.json     GENERATED: snapshot of the Lean README table (the coverage the checker enforces)
    fragments.qmd              includes docs/fragments/*.md verbatim
  fragments/                   short cited texts for the app's explain mode (card A5); see fragments/README.md
  references.bib               bibliography
  lean-links.lua, lean-index.lua   Pandoc filter + GENERATED index: inline `Bound.proposition4_valid` becomes a link to the Verso page
  tools/                       gen_lean_docs.py (generator), check_docs.py (checks)
```

## Build

```sh
quarto render docs                 # needs Quarto >= 1.9; chapters 13-17 execute R, Python and shell code; output in docs/_book/
python3 docs/tools/check_docs.py   # sources, fragments, correspondence coverage, internal links and anchors
```

The Pages workflow is `.github/workflows/docs.yml` (checks, render, deploy on pushes to `master`).

## The Lean site

The links to the Lean development use the Verso site of `causaloptim-lean`, whose workflow
(`.github/workflows/build_book.yml`) deploys to GitHub Pages on pushes to `main`. The URL is derived from the repository's remote
(`git@github.com:sachsmc/causaloptim-lean.git`) and set once, as `lean-site` in `docs/_quarto.yml`. Change it there if the site
moves; every link in the book follows. A declaration `CausalOptim.A.b` is at `<lean-site>CausalOptim/<Module>/#CausalOptim___A___b`
(Verso's anchor scheme: dots become triple underscores; checked against a local build of the Lean book).

## Regenerating the Lean-derived files

When the Lean development changes (new theorems, a changed README table):

```sh
python3 docs/tools/gen_lean_docs.py --lean-repo ~/Code/causaloptim-lean   # rewrites lean-index.lua, lean-readme-table.json, lean-correspondence.qmd
python3 docs/tools/check_docs.py --lean-repo ~/Code/causaloptim-lean      # also compares the snapshot with the live README
```

The generator fails if a README declaration has no row in its annotation table (`ROWS` in the script) or a row names a
declaration that does not exist, so the correspondence table cannot silently fall behind.

## Writing conventions

* Every chapter ends with a `## Sources {.unnumbered}` section, and cites with pandoc citations (`[@key, locator]`). The checker
  enforces both.
* A Lean declaration is written as inline code with its name relative to `CausalOptim` (`` `Bound.proposition4_valid` ``). The filter
  links it. Do not put such a name in a link yourself.
* Say what is proved (a paper result or a Lean declaration), what is the planner's derivation, and what is a design decision (D1-D14).
  Do not state a guarantee without one of them.
