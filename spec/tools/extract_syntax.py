"""Extract every effect (query) and constraint string from causaloptim 1.1.0
and the RJ paper, check each against spec/query-grammar.ebnf, and write
spec/syntax-inventory.md.

Usage:
    python spec/tools/extract_syntax.py            # write the inventory
    python spec/tools/extract_syntax.py --check    # fail if the file is stale

Sources (read-only):
    /home/micsac/Code/causaloptim/{tests/testthat,vignettes,R}
    /home/micsac/Code/causaloptim2/refs/jonzon2023-rjournal.md  (gitignored)
Override with CAUSALOPTIM_DIR / CAUSALOPTIM_REFS.

Candidate detection (per line):
  1. double-quoted string literals containing `p{`, or constraint-shaped, or
     assigned to a variable whose name says it is a query/effect/constraint;
  2. roxygen/Rd \\code{...} contents (brace-balanced);
  3. backtick code spans in Rmd/markdown prose;
  4. whole lines inside fenced non-R code blocks of Rmd files;
  5. constraint-shaped fragments in prose/comments, including typeset
     relations (\\geq, $\\geq$, U+2265 ...);
  6. typeset rows listed explicitly in the annotations file (`manual`), whose
     anchor text is verified to occur on the stated line.

Every distinct string must have a hand-checked expectation in
spec/tools/inventory-annotations.json (`strings`); a row whose grammar result
disagrees with its expectation, or that has no expectation, is reported as
UNCOVERED / UNCHECKED and the script exits with status 1.
"""

from __future__ import annotations

import json
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ebnf  # noqa: E402

SPEC_DIR = Path(__file__).resolve().parent.parent
CO_DIR = Path(os.environ.get("CAUSALOPTIM_DIR", "/home/micsac/Code/causaloptim"))
REFS_DIR = Path(os.environ.get("CAUSALOPTIM_REFS", "/home/micsac/Code/causaloptim2/refs"))
ANNOT_PATH = SPEC_DIR / "tools" / "inventory-annotations.json"
OUT_PATH = SPEC_DIR / "syntax-inventory.md"

REL_RE = r"(?:>=|<=|==|!=|=|<|>|≥|≤|\$?\\geq\$?|\$?\\leq\$?)"
# V(args) REL V(args) | V(args) REL level; names without "_"/"." and args
# without "$" so that R code such as nrow(obj$R) = 1 is not picked up.
CONSTRAINT_SHAPE = re.compile(
    r"(?<![A-Za-z0-9_.$])[A-Za-z][A-Za-z0-9]*\s*\([^()$]*\)\s*" + REL_RE
    + r"\s*(?:[A-Za-z][A-Za-z0-9]*\s*\([^()$]*\)|\d+)"
)
STRING_RE = re.compile(r'"((?:[^"\\]|\\.)*)"')
ASSIGN_CTX_RE = re.compile(
    r"\b([A-Za-z_.][A-Za-z0-9_.]*)\s*(?:<-|=)\s*$"
)
CTX_NAME_RE = re.compile(r"(constraint|effect|query|^eff|fill$|^mono|riskdiff)", re.IGNORECASE)
QSTRING_RE = re.compile(r"^\s*q\d")


def source_files():
    files = []
    for sub, pat in (("tests/testthat", "*.R"), ("vignettes", "*.Rmd"), ("R", "*.R")):
        files += sorted((CO_DIR / sub).glob(pat))
    rj = REFS_DIR / "jonzon2023-rjournal.md"
    if rj.exists():
        files.append(rj)
    return files


def rel_name(path: Path) -> str:
    if path.is_relative_to(CO_DIR):
        return "causaloptim/" + str(path.relative_to(CO_DIR))
    return "refs/" + path.name


def code_spans(line: str):
    """\\code{...} contents with brace balancing."""
    out = []
    for m in re.finditer(r"\\code\{", line):
        i = m.end()
        depth = 1
        j = i
        while j < len(line) and depth:
            if line[j] == "{":
                depth += 1
            elif line[j] == "}":
                depth -= 1
            j += 1
        if depth == 0:
            out.append(line[i:j - 1])
    return out


def is_candidate_text(s: str) -> bool:
    return "p{" in s.replace(" ", "") or bool(CONSTRAINT_SHAPE.search(s))


def extract(path: Path):
    """Yield (line_no, text, how) candidates."""
    lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    is_md = path.suffix in (".Rmd", ".md")
    is_refs = path.suffix == ".md"          # RJ paper: typeset prose handled via `manual`
    is_test = "tests" in path.parts         # context rule only for test files
    in_fence = False
    fence_is_r = False
    for no, raw in enumerate(lines, start=1):
        line = raw.rstrip("\r")
        stripped = line.strip()
        if is_md and stripped.startswith("```"):
            if not in_fence:
                in_fence = True
                fence_is_r = bool(re.match(r"```\s*\{?\s*r\b", stripped))
            else:
                in_fence = False
            continue
        found = []
        # 1. string literals
        consumed = []
        for m in STRING_RE.finditer(line):
            s = m.group(1)
            prefix = line[:m.start()]
            ctx = ASSIGN_CTX_RE.search(prefix)
            ctx_ok = is_test and bool(ctx and CTX_NAME_RE.search(ctx.group(1)))
            consumed.append((m.start(), m.end()))
            if QSTRING_RE.match(s):
                continue
            if is_candidate_text(s) or (ctx_ok and s.strip()):
                found.append((s, "string literal"))
        rest = line
        for a, b in reversed(consumed):
            rest = rest[:a] + " " * (b - a) + rest[b:]
        # 2. \code{}
        for s in code_spans(rest):
            if is_candidate_text(s):
                found.append((s, "\\code{} span"))
        rest2 = re.sub(r"\\code\{.*\}", " ", rest)
        # 3. backtick spans (markdown prose)
        if is_md and not in_fence:
            for m in re.finditer(r"`([^`]+)`", rest2):
                s = m.group(1)
                if is_candidate_text(s):
                    found.append((s, "backtick span"))
            rest2 = re.sub(r"`[^`]+`", " ", rest2)
        # 4. fenced non-R block lines
        if is_md and in_fence and not fence_is_r:
            if stripped.startswith("p{") or CONSTRAINT_SHAPE.fullmatch(stripped):
                found.append((stripped, "fenced block line"))
        # 5. constraint-shaped fragments in prose / comments (not the RJ
        #    markdown, whose typeset formulas are listed as `manual` rows)
        is_prose = ((is_md and not in_fence) or stripped.startswith("#'")) and not is_refs
        if is_prose:
            for m in CONSTRAINT_SHAPE.finditer(rest2):
                found.append((m.group(0), "prose fragment"))
        for s, how in found:
            yield no, s, how


def classify(text: str):
    """Return (start symbol or None, tree, canonical)."""
    for start in ("query", "constraint"):
        t = ebnf.parse(start, text)
        if t is not None:
            return start, t, ebnf.print_canonical(t, text)
    return None, None, None


FEATURES = [
    "rt_constraint", "prob_constraint", "lin_expr", "prob", "event", "cf_event", "obs_event",
    "rt_term", "set_arg", "forall_arg", "nested_arg", "rt_nested", "rt_level",
    "coefficient", "constant", "group", "shorthand", "parameter",
]


def productions(start: str, tree) -> str:
    used = ebnf.rules_used(tree)
    parts = [start]
    nterms = (ebnf.count_rule(tree, "add_op") + 1) if start == "query" else 0
    for f in FEATURES:
        if f not in used:
            continue
        if f == "lin_expr":
            if start == "query":
                parts.append(f"lin_expr[{nterms} term{'s' if nterms > 1 else ''}]")
            continue
        if f == "prob":
            continue
        if f == "event":
            joint = any(len([c for c in n.children if isinstance(c, ebnf.Node) and c.rule == "event"]) > 1
                        for n in _nodes(tree, "prob"))
            parts.append("prob[joint ;]" if joint else "prob")
            continue
        parts.append(f)
    return " › ".join(parts)


def _nodes(tree, rule):
    if isinstance(tree, ebnf.Node):
        if tree.rule == rule:
            yield tree
        for c in tree.children:
            yield from _nodes(c, rule)


def md_escape(s: str) -> str:
    return s.replace("|", "\\|").replace("`", "\\`")


def code(s: str) -> str:
    s = s.replace("|", "\\|")
    if "`" in s:
        return "``" + s + "``"
    return "`" + s + "`"


def normalize_typeset(s: str) -> str:
    s = s.replace("$\\geq$", ">=").replace("$\\leq$", "<=")
    s = s.replace("\\geq", ">=").replace("\\leq", "<=")
    s = s.replace("\\mathrm{g},", "").replace("$", "")
    return s.strip()


def main(check_only: bool = False) -> int:
    annot = json.loads(ANNOT_PATH.read_text(encoding="utf-8"))
    expectations = annot["strings"]          # text -> {expect, note}
    locations = annot.get("locations", {})   # "file:line" -> context note
    manual = annot.get("manual", [])

    rows = []
    seen = set()
    for path in source_files():
        name = rel_name(path)
        for no, text, how in extract(path):
            key = (name, no, text)
            if key in seen:
                continue
            seen.add(key)
            rows.append({"file": name, "line": no, "raw": text, "how": how})
    # manual (typeset) rows
    errors = []
    for m in manual:
        path = (CO_DIR / m["file"].removeprefix("causaloptim/")) if m["file"].startswith("causaloptim/") \
            else REFS_DIR / m["file"].removeprefix("refs/")
        lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
        if not (1 <= m["line"] <= len(lines)) or m["anchor"] not in lines[m["line"] - 1]:
            errors.append(f"manual row anchor not found: {m['file']}:{m['line']} {m['anchor']!r}")
            continue
        key = (m["file"], m["line"], m["raw"])
        if key in seen:
            continue
        seen.add(key)
        rows.append({"file": m["file"], "line": m["line"], "raw": m["raw"], "how": "typeset (manual)"})

    rows.sort(key=lambda r: (r["file"].startswith("refs/"), r["file"], r["line"], r["raw"]))

    n_ok = n_bad = 0
    out_rows = []
    distinct = {}
    for r in rows:
        exp = expectations.get(r["raw"])
        loc_note = locations.get(f"{r['file']}:{r['line']}", "")
        status = "UNCHECKED"
        prod = "—"
        canon = ""
        text = r["raw"]
        if exp is not None:
            kind = exp["expect"]
            if kind == "schematic":
                text = exp["instance"]
            elif kind == "typeset":
                text = exp.get("ascii") or normalize_typeset(r["raw"])
            want = exp["as"] if kind in ("typeset", "schematic") else kind
            start, tree, canon = classify(text)
            if want == "reject":
                ok = start is None
            else:
                ok = start == want
            prod = productions(start, tree) if start is not None else "— (no derivation)"
            status = "covered" if ok else "UNCOVERED"
        if status == "covered":
            n_ok += 1
        else:
            n_bad += 1
        distinct.setdefault(r["raw"], 0)
        distinct[r["raw"]] += 1
        out_rows.append((r, exp, status, prod, canon, loc_note, text))

    # unused annotations (stale) are errors too
    used_texts = {r["raw"] for r in rows}
    for t in expectations:
        if t not in used_texts:
            errors.append(f"annotation for a string not found in the sources: {t!r}")

    md = render(out_rows, n_ok, n_bad, len(distinct), errors)
    if check_only:
        current = OUT_PATH.read_text(encoding="utf-8") if OUT_PATH.exists() else ""
        if current != md:
            print("spec/syntax-inventory.md is stale; re-run extract_syntax.py", file=sys.stderr)
            return 1
    else:
        OUT_PATH.write_text(md, encoding="utf-8")
    print(f"rows: {len(out_rows)}  distinct strings: {len(distinct)}  covered: {n_ok}  "
          f"uncovered/unchecked: {n_bad}  errors: {len(errors)}")
    for e in errors:
        print("ERROR:", e, file=sys.stderr)
    for r, exp, status, *_ in out_rows:
        if status != "covered":
            print(f"{status}: {r['file']}:{r['line']}  {r['raw']!r}", file=sys.stderr)
    return 0 if (n_bad == 0 and not errors) else 1


EXPECT_LABEL = {
    "query": "valid query",
    "constraint": "valid constraint",
    "reject": "invalid syntax (negative test)",
}


def render(out_rows, n_ok, n_bad, n_distinct, errors) -> str:
    L = []
    L.append("# Syntax inventory: 1.x effect and constraint strings vs `query-grammar.ebnf`")
    L.append("")
    L.append("*Generated by `spec/tools/extract_syntax.py` from causaloptim 1.1.0 "
             "(`tests/testthat`, `vignettes`, `R`) and the RJ paper (`refs/jonzon2023-rjournal.md`). "
             "Do not edit by hand: edit `spec/tools/inventory-annotations.json` and re-run.*")
    L.append("")
    L.append(f"**Rows: {len(out_rows)}** ({n_distinct} distinct strings). "
             f"**Covered: {n_ok}. Uncovered or unchecked: {n_bad}.**")
    if errors:
        L.append("")
        L.append("Extraction errors:")
        for e in errors:
            L.append(f"* {e}")
    L.append("")
    L.append("## How to read this table")
    L.append("")
    L.append("* **String**: the text exactly as it appears in the source (typeset rows: as printed; "
             "the ASCII form that was parsed is given in the note).")
    L.append("* **Expected**: the hand-checked expectation recorded in `inventory-annotations.json`: "
             "*valid query* / *valid constraint* (the grammar must derive it from that start symbol), "
             "or *invalid syntax* (an intentional negative test or broken text: the grammar must "
             "**not** derive it). *Schematic* rows are templates with metavariables; the note gives "
             "the instance that was parsed.")
    L.append("* **Production**: the start symbol and the productions used in the derivation "
             "(`lin_expr[n terms]`, `prob[joint ;]` = a `p{...}` with `;`-joined events, `nested_arg` = "
             "nested counterfactual, `obs_event` = factual event, `rt_level` = constant right-hand side, ...).")
    L.append("* **Status**: *covered* = the grammar result agrees with the expectation. "
             "Syntactically valid strings that 1.x rejects for semantic reasons (unknown names, "
             "nonlinear objective, condition violations) are *valid* here: the grammar accepts them "
             "and the engine reports the semantic error.")
    L.append("* **Canonical form**: `print∘parse` per `query-language.md` §8 (no graph needed; "
             "path completion is not applied here).")
    L.append("")
    L.append("Hand-check: every distinct string was read in context and its expectation and note "
             "written into `inventory-annotations.json`; every row below was reviewed against its "
             "source line (location-specific context is in the note column).")
    L.append("")
    L.append("| # | Location | Found as | String | Expected | Production | Status | Canonical form | Note |")
    L.append("|---:|---|---|---|---|---|---|---|---|")
    for i, (r, exp, status, prod, canon, loc_note, text) in enumerate(out_rows, start=1):
        if exp is None:
            expected = "—"
            note = ""
        else:
            e = exp["expect"]
            if e == "schematic":
                expected = f"schematic → {EXPECT_LABEL[exp['as']]}"
            elif e == "typeset":
                expected = f"typeset → {EXPECT_LABEL[exp['as']]}"
            else:
                expected = EXPECT_LABEL[e]
            note = exp.get("note", "")
            if e == "schematic":
                note = (note + " " if note else "") + f"Instance parsed: {code(exp['instance'])}."
            if e == "typeset":
                note = (note + " " if note else "") + f"Parsed as: {code(text)}."
        if loc_note:
            note = (note + " " if note else "") + f"*Here:* {loc_note}"
        L.append(f"| {i} | `{r['file']}:{r['line']}` | {r['how']} | {code(r['raw'])} | {expected} | "
                 f"{md_escape(prod)} | {status} | {code(canon) if canon else ''} | {note.replace('|', chr(92) + '|')} |")
    L.append("")
    return "\n".join(L)


if __name__ == "__main__":
    sys.exit(main(check_only="--check" in sys.argv))
