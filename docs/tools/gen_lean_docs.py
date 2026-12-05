#!/usr/bin/env python3
"""Generate the Lean-derived artifacts of the docs from the sibling Lean repository.

    python docs/tools/gen_lean_docs.py [--lean-repo ~/Code/causaloptim-lean]

Writes (all committed, so that `quarto render docs` needs no Lean checkout):

* docs/lean-index.lua                      every declaration of the Lean development with its module,
                                            read by docs/lean-links.lua so that any inline `Bound.proposition4_valid`
                                            in the book becomes a link to the Verso page;
* docs/reference/lean-readme-table.json    the Lean names in the README correspondence table (snapshot at a commit);
* docs/reference/lean-correspondence.qmd   the correspondence page (paper result <-> Lean <-> engine <-> status).

The annotation (paper label, engine crate/function, status) lives in ROWS below. The script fails if

* a Lean name of the README table is not covered by a row (coverage is by construction, and re-checked by
  docs/tools/check_docs.py), or
* a name used in ROWS does not exist in the Lean sources.
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
DOCS = HERE.parent

DECL = re.compile(
    r"^\s*(?:@\[[^\]]*\]\s*)*(?:private\s+|protected\s+|noncomputable\s+|partial\s+|unsafe\s+)*"
    r"(theorem|lemma|def|abbrev|structure|class|inductive|instance|opaque|axiom)\s+([^\s:({\[]+)")


def lean_declarations(repo: Path):
    """Map 'Full.Name' (without the CausalOptim. prefix) -> module path ('Bounds', 'SCM/Basic', ...)."""
    out = {}
    for f in sorted((repo / "CausalOptim").rglob("*.lean")):
        rel = f.relative_to(repo / "CausalOptim").with_suffix("")
        if rel.parts[0] == "Test":
            continue
        module = "/".join(rel.parts)
        ns = []
        for line in f.read_text().splitlines():
            m = re.match(r"\s*namespace\s+(\S+)", line)
            if m:
                ns.append(m.group(1))
                continue
            m = re.match(r"\s*end\s+(\S+)\s*$", line)
            if m and ns and ns[-1] == m.group(1):
                ns.pop()
                continue
            m = DECL.match(line)
            if not m:
                continue
            name = m.group(2)
            if name.startswith("_") or name == "":
                continue
            full = ".".join([n for n in ns if n != "CausalOptim"] + [name])
            full = re.sub(r"^_root_\.", "", full)
            out.setdefault(full, module)
    return out


def readme_names(repo: Path):
    """Backticked Lean names (CausalOptim. prefix stripped) in the README correspondence table, with files."""
    text = (repo / "README.md").read_text()
    sec = text.split("## Correspondence between the paper and the Lean code", 1)[1].split("Formalization design notes", 1)[0]
    rows = []
    for line in sec.splitlines():
        if not line.startswith("|") or line.startswith("|---") or line.startswith("| Paper"):
            continue
        cells = [c.strip() for c in re.split(r"(?<!\\)\|", line.strip().strip("|"))]
        if len(cells) < 3:
            continue
        names = [re.sub(r"^CausalOptim\.", "", n) for n in re.findall(r"`([^`]+)`", cells[1])]
        names = [n for n in names if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_.']*", n)]
        rows.append({"paper": cells[0], "lean": names, "file": cells[2].strip("`")})
    return rows


# ---------------------------------------------------------------------------------------------------------
# Annotation. status vocabulary:
#   proved            sorry-free in the Lean development (standard axioms only), merged to main
#   proved-ext        proved, but an extension beyond the 2023 paper (Tier A2) or a companion paper (covariates)
#   future            not planned for 2.0
# Engine entries are names from spec/api.md and proposal section 3. The `co-model` crate (card E2) is implemented in this
# repository; the other crates are still skeletons, so their entries are planned. The card is given in brackets.
# ---------------------------------------------------------------------------------------------------------
ROWS = [
    ("Paper section 2: setting", [
        ("DAG over categorical variables (topologically ordered)", ["CausalDAG"],
         "`co-model`: `Model`, `check_model()` [E2]", "proved"),
        ("NPSEM $w_i = F_{W_i}(\\mathrm{pa}_{W_i}, u_{W_i})$", ["SCM"],
         "`co-model`: the semantics of a model; no runtime counterpart [E2]", "proved"),
        ("Recursive evaluation $g^*$ (existence, uniqueness)", ["SCM.eval", "SCM.eval_eq", "SCM.eval_unique"],
         "`co-lp`: evaluation of a response-type profile; `spec/query-language.md` section 5 [E4]", "proved"),
        ("Response functions $f_W(\\cdot, r_W)$ and variables $R_W$", ["RespFun"],
         "`co-lp`: `response_types()` [E4]", "proved"),
        ("**Proposition 1** (canonical partitions)", ["SCM.proposition1", "SCM.finite_canonicalPartition"],
         "`co-lp`: enumeration of R-side response types; explain step `response_types` [E4, A5]", "proved"),
        ("$\\lvert\\nu(R_W)\\rvert = c_W^{\\lvert\\nu(\\mathrm{Pa}_W)\\rvert}$", ["RespFun.card", "RespFun.card_respAssign"],
         "`co-model`: `model_size()` (estimate before compiling) [E2]", "proved"),
        ("Discretisation is faithful", ["SCM.eval_eq_evalR"],
         "`co-lp`: justifies compiling to response types; exercised by the differential tests [E4, E6]", "proved"),
    ]),
    ("Paper section 3: linear relations (Conditions 1-4)", [
        ("**Proposition 2**: $p^* = P^* q$, $p = P q$, $\\Lambda P = P^*$",
         ["LR.obs_spliceDist_eq_mulVec", "LR.condObs_eq_mulVec", "LR.lamMat_mul_pMat", "LR.isUnit_lamMat"],
         "`co-lp`: `p_matrix(type = P / Pstar / Lambda)`; explain step `p_matrix` [E4, A5]", "proved"),
        ("Proposition 2, \"no other constraints\" (completeness)", ["LR.condObs_realizable"],
         "`co-poly` + `co-bounds`: `observable_constraints()` (the observable polytope is exactly $\\{Pq\\}$) [E3, E5]", "proved"),
        ("Conditions 3--4 (worst-case confounding on each side)", ["Bound.Compatible", "Bound.Compatible.feasible", "Bound.compatible_of_feasible"],
         "`co-model`: automatic side assignment and `model_used()`; every model that is compatible with the DAG is feasible, and conversely [E2]", "proved"),
    ]),
    ("Paper section 4: queries (Conditions 5--6)", [
        ("Interventional functional expression $h^{A}$ (interventional matrix $A_i$)", ["Query.hEval", "Query.Intervention"],
         "`co-query`: Rule P path completion, `intervention_paths()`, `expand_query()` [E1]", "proved"),
        ("**Proposition 3**: an atomic query is $\\alpha^\\top q$ with binary $\\alpha$",
         ["Query.AtomicQuery.proposition3", "Query.alphaR_mem_binary"],
         "`co-lp`: `objective()` ($\\alpha$); explain step `alpha` [E4, A5]", "proved"),
        ("Conditions 5--6, replaced by the semantic condition `OnlyR` (Tier A1)", ["Query.AtomicQuery.OnlyR", "Query.AtomicQuery.onlyR_of_J_eq_zero"],
         "`co-lp`: `check_query()`, exact `OnlyR` by enumeration (diagnostic Q120) [E4]", "proved"),
        ("**Corollary 1**: real linear combinations of atomic queries", ["Query.corollary1"],
         "`co-query`: linear expressions, shorthands (`ATE`, `CDE`, `NDE`, ...) [E1]", "proved"),
    ]),
    ("Paper section 5: the LP and its dual (Proposition 4, Corollary 2)", [
        ("The LP feasible set is compact", ["Bound.isCompact_feasibleSet"],
         "`co-poly`: exact rational LP, `solve_at()` [E3]", "proved"),
        ("**Proposition 4**, validity (and **Corollary 2**)", ["Bound.proposition4_valid"],
         "`co-bounds`: `solve()`; label `valid_not_guaranteed_sharp` from `model_used()` [E5, X3]", "proved"),
        ("**Proposition 4**, tightness (sharpness)", ["Bound.proposition4_tight"],
         "`co-cert`: sharpness witnesses, `certificates()`, `certify_at()`; label `sharp` [C1, E5]", "proved"),
        ("Symbolic bounds from dual vertices (weak duality)",
         ["Bound.dual_certificate_le_lowerBound", "Bound.upperBound_le_dual_certificate"],
         "`co-poly`: `dual_vertices()`; `co-cert`: validity certificates, `verify_certificate()`; explain steps `dual_vertices`, `term_map` [E3, C1, A5]", "proved"),
        ("Finite max/min over dual vertices *as a Lean statement* (needs LP strong duality)", [],
         "`co-poly` computes it exactly; not proved in Lean (the validity of each term is)", "future"),
    ]),
    ("Paper section 6: examples", [
        ("**Section 6.1** worked example (ternary $X \\to Y$, confounded): LP optima equal the published closed-form bounds",
         ["Example.lowerBound_eq", "Example.upperBound_eq", "Example.riskDifference_bounds"],
         "`corpus/`: golden case for the confounded example [F3, E5]", "proved"),
    ]),
    ("Extension (not in the paper), Tier A2: linear observation maps and data fusion", [
        ("Compactness of the feasible set $\\{q : K P q = m\\}$", ["Bound.isCompact_feasibleSetObs"],
         "`co-model`: `set_observation()` regimes; `co-lp` observation rows [X1]", "proved-ext"),
        ("Proposition 4 for $m = K p$: validity and tightness", ["Bound.proposition4Obs_valid", "Bound.proposition4Obs_tight"],
         "`co-bounds`: `solve()` under a non-joint regime [X1]", "proved-ext"),
        ("Weak-duality certificates, linear in $(m, d)$", ["Bound.dual_certificate_le_lowerBoundObs", "Bound.upperBoundObs_le_dual_certificate"],
         "`co-cert` [X1, C1]", "proved-ext"),
        ("$K = 1$ recovers Proposition 4", ["Bound.feasibleSetObs_one", "Bound.compatibleObs_one_iff"],
         "regression test: joint regime equals the 1.1.0 bounds [X1, E6]", "proved-ext"),
        ("Fused observational and experimental data ($Q_j.\\mathrm{prob} = e_j$ as extra rows)",
         ["Bound.compatibleFused_iff", "Bound.proposition4Fused_valid", "Bound.proposition4Fused_tight",
          "Bound.dual_certificate_le_lowerBoundFused", "Bound.upperBoundFused_le_dual_certificate"],
         "`co-model` / `co-bounds`: experimental arms in `set_observation()` [X1]", "proved-ext"),
    ]),
    ("Companion paper (Jonzon et al. 2025, arXiv:2502.03156), finite $S$", [
        ("**Prop. 1**: pointwise-valid conditional bounds average to a valid bound", ["Covariates.proposition1"],
         "`co-cov`: `average_bounds()`, `audit_covariate()` (validity audit) [V1]", "proved-ext"),
        ("**Prop. 2**: the averaged bound is sharp $\\Leftrightarrow$ the conditional bounds are uniformly sharp",
         ["Covariates.proposition2", "Covariates.sharp_avgBound_of_uniformlySharp", "Covariates.uniformlySharp_of_sharp_avgBound"],
         "`co-cov`: `audit_covariate()` (sharpness audit, ca vs co) [V1]", "proved-ext"),
        ("Uniformly sharp $\\Rightarrow$ pointwise sharp; counterexamples for the converse, for dropping pointwise validity, and for countably infinite $S$",
         ["Covariates.CovariateSetting.UniformlySharp.pointwiseSharp", "Covariates.pointwiseSharp_not_uniformlySharp",
          "Covariates.proposition2_needs_pointwiseValid", "Covariates.proposition2_forward_fails_countable"],
         "documentation and audit messages; no runtime counterpart [V1]", "proved-ext"),
        ("Stratified LP bounds (Prop. 4 per stratum) are pointwise valid and uniformly sharp, so their average is valid and sharp",
         ["Covariates.stratified_pointwiseValid", "Covariates.stratified_avg_valid", "Covariates.stratified_uniformlySharp",
          "Covariates.stratified_avg_sharp"],
         "`co-cov`: `condition_bounds()`, `covariate_bounds()` (cm, ca, co) [V1]", "proved-ext"),
        ("Jonzon et al. Prop. 3 and 4 (Balke-Pearl bounds with a binary covariate; $S \\perp Z$)", [],
         "`co-cov`: reproduced numerically on the paper's examples; not formalized", "future"),
    ]),
    ("Extension (not in the paper): choosing the side partition (Lean chapter 10, card L3)", [
        ("**Monotonicity.** For cuts $J' \\le J$ ($R \\subseteq R'$) and a query with `OnlyR`, the query values allowed by the $(L,R)$ model are a subset of those allowed by the $(L',R')$ model, so the bounds are nested. **Only when the data are compatible with the coarser $(L',R')$ model**",
         ["Partition.valueSet_subset", "Partition.bounds_nested", "Partition.lp_bounds_nested"],
         "`co-model`: `enlarge_right()`, `alternative_right_sides()`; the relaxation report for an enlarged $R$ [E2]", "proved-ext"),
        ("Value sets equal the Proposition 4 LP values (bridge to the LP); splicing distributions preserves the left marginal",
         ["Partition.valueSet_eq_image", "Partition.spliceDist_margL"],
         "`co-bounds`: the LP computes the value set [E5]", "proved-ext"),
        ("The compatibility hypothesis is necessary (three-vertex counterexample), and the two model classes are *not* nested",
         ["Partition.valueSet_subset_needs_compatibility", "Partition.counterexample_admissible", "Partition.model_not_mem_coarser"],
         "`co-model`: the report states that nesting needs the data to fit the coarser model; no runtime counterpart [E2]", "proved-ext"),
        ("Admissible $R$-sides (outcomes $\\subseteq R$, descendant-closed, a union of districts, semantic `OnlyR`) are closed under intersection",
         ["Partition.onlyRSet_inter", "Partition.Admissible.inter", "Partition.LatentStructure.isDistrictUnion_iff_noStraddle"],
         "`co-model`: `check_partition()`, `check_sides()` (Conditions 1 and 2) [E2]", "proved-ext"),
        ("A unique minimal admissible $R$-side exists; it equals the least descendant-closed union of districts $R^*$ when $R^*$ satisfies `OnlyR`",
         ["Partition.admissible_minAdmissible", "Partition.minAdmissible_subset", "Partition.eq_minAdmissible_of_minimal",
          "Partition.minAdmissible_eq_minGraphAdmissible"],
         "`co-model`: `auto_sides()`, `right_closure()`, `minimal_sets()`; cross-checked by `admissible_right_sides_brute_force()` [E2]", "proved-ext"),
    ]),
    ("Not in the Lean development", [
        ("Bellot (2026), Theorem 1 and Lemmas 1--2 (pinning, root blocks, two-hyperedge components)", [],
         "future project (proposal section 10); none of it is in 2.0", "future"),
    ]),
]

STATUS_TEXT = {
    "proved": "proved",
    "proved-ext": "proved (extension)",
    "future": "not planned for 2.0",
}


def lean_link_cell(names):
    return "<br>".join(f"`{n}`" for n in names) if names else "*none*"


# README names that are not the fully qualified name: README name -> actual name. Reported on the page.
def resolve(name, decls):
    if name in decls:
        return name
    alt = re.sub(r"^Query\.", "Query.AtomicQuery.", name)
    return alt if alt in decls else None


def build_qmd(commit, readme_rows, decls):
    covered = {n for _, rows in ROWS for (_, names, _, _) in rows for n in names}
    needed = {n for r in readme_rows for n in r["lean"]}
    missing = sorted(needed - covered)
    if missing:
        sys.exit("README names not covered by ROWS: " + ", ".join(missing))
    unknown = sorted(n for n in covered if resolve(n, decls) is None)
    if unknown:
        sys.exit("names in ROWS missing from the Lean sources: " + ", ".join(unknown))

    out = []
    w = out.append
    w("""---
title: "Engine ↔ Lean correspondence"
---

This page connects every result the engine relies on to the declaration that proves it and to the place in the
engine where it is used. It is the contract behind the guarantee labels (`sharp`, `valid_not_guaranteed_sharp`) and the
"Cite" lines of the app's explain mode ([the fragments](fragments.qmd)).

* **Paper**: @sachs2023jcgs (with proofs in @sachs2023supp), and for the covariate rows @jonzon2025covariates.
* **Lean**: the development @causaloptimlean, rendered at [{{< meta lean-site >}}]({{< meta lean-site >}}).
  Every name below is a link to its entry on that site. The names are written relative to the namespace `CausalOptim`.
* **Engine**: the planned crate and function, from `spec/api.md` and proposal section 3 of the repository. At the time of writing only `co-model` (card E2) is implemented in the repository; the entries of the other crates are
  *planned*. The card that implements an entry is in square brackets (E = engine, X = Tier A extensions, C = certificates, V = covariates,
  A = app). The status column refers to the **Lean** side only.

::: {.callout-note}
## Snapshot
The table was generated by `docs/tools/gen_lean_docs.py` from the README of the Lean development at commit
`""" + commit + """` (branch `main`, not pushed at the time of writing). It contains **every** declaration listed in the
README correspondence table (`docs/reference/lean-readme-table.json` is the snapshot, and
`python docs/tools/check_docs.py` verifies the coverage). The Lean development is sorry-free and all of its main
results depend only on the axioms `propext`, `Classical.choice` and `Quot.sound` (README, "Building").
:::

**Status.** *proved*: a sorry-free Lean theorem for the statement as in the 2023 paper. *proved (extension)*: proved in
Lean, but beyond the 2023 paper (Tier A2, the companion covariate paper, or the side-partition results of chapter 10 of the Lean development).
*not planned for 2.0*: the engine does not rely on it, and no card exists.

""")
    for section, rows in ROWS:
        w(f"## {section}\n\n")
        w("| Paper result | Lean declaration | Engine (planned) | Status |\n|---|---|---|---|\n")
        for paper, names, engine, status in rows:
            w(f"| {paper} | {lean_link_cell(names)} | {engine} | {STATUS_TEXT[status]} |\n")
        w("\n")
    w("""## Reading the table

* **What "proved" does and does not say.** The Lean theorems state Proposition 4 for a discrete model in which Conditions
  1--2 are structural (variables are indexed in topological order and split into an L side and an R side) and Conditions
  3--4 are represented by *quantifying over all* joint distributions of each side's response-function variables. The paper's
  "no non-redundant constraints" clause of Proposition 2 is formalized as realizability: every distribution $q$ on the
  R-side response functions is produced by some model compatible with the DAG (`LR.condObs_realizable`). Details:
  Lean README, "Formalization design notes".
* **Tightness is proved without LP duality.** `Bound.proposition4_tight` follows from compactness of the feasible set and
  realizability. The symbolic *per-vertex* bounds that the engine prints are covered by the weak-duality theorems: any
  dual-feasible vector certifies a bound that is valid for every observed distribution, and by tightness the best
  certificate equals the exact bound. The statement that the optimum is a finite max over vertices is not in Lean
  (row marked "not planned for 2.0").
* **Extension rows are labelled as such** in the Lean README ("*Extension (not in the paper): Tier A2*" and "*Companion
  result: arXiv:2502.03156 Props 1--2, finite S*"). Finiteness of $S$ is needed for the direction "averaged bound sharp
  $\\Rightarrow$ uniformly sharp" of Prop. 2 (`Covariates.proposition2_forward_fails_countable`); see
  [Covariates](../09-covariates.qmd).
* **README name versus declaration name.** The README writes `Query.alphaR_mem_binary`; the declaration is
  `Query.AtomicQuery.alphaR_mem_binary` (it lives in `namespace AtomicQuery`). The table keeps the README spelling so that
  it matches the README row by row; the link goes to the right page. Engine diagnostics use the declaration name.
* **Names that cite a theorem at runtime.** The engine API reports Lean names in diagnostics (the `theorem` field of a
  diagnostic, `citations` in `explain_data`; `spec/api.md` section 12). Those strings are exactly the names above with the
  prefix `CausalOptim.`.
""")
    return "".join(out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--lean-repo", default=str(Path.home() / "Code" / "causaloptim-lean"))
    args = ap.parse_args()
    repo = Path(args.lean_repo)
    decls = lean_declarations(repo)
    readme_rows = readme_names(repo)
    commit = subprocess.run(["git", "-C", str(repo), "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()

    # lean-index.lua: every declaration -> module
    lines = ["-- GENERATED by docs/tools/gen_lean_docs.py from the Lean repository at commit " + commit + ". Do not edit.",
             "return {"]
    for name in sorted(decls):
        lines.append(f'  ["{name}"] = "{decls[name]}",')
    for name in sorted({n for r in readme_rows for n in r["lean"]}):
        real = resolve(name, decls)
        if real and real != name:
            lines.append(f'  ["{name}"] = "{decls[real]}",  -- alias: README name of {real}')
    lines.append("}")
    (DOCS / "lean-index.lua").write_text("\n".join(lines) + "\n")

    snap = {
        "lean_repo_commit": commit,
        "source": "README.md, section 'Correspondence between the paper and the Lean code'",
        "rows": readme_rows,
        "names": sorted({n for r in readme_rows for n in r["lean"]}),
    }
    (DOCS / "reference" / "lean-readme-table.json").write_text(json.dumps(snap, indent=2, ensure_ascii=False) + "\n")
    (DOCS / "reference" / "lean-correspondence.qmd").write_text(build_qmd(commit, readme_rows, decls))
    print(f"commit {commit}: {len(decls)} declarations indexed, {len(snap['names'])} README names covered")


if __name__ == "__main__":
    main()
