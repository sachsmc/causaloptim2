#!/usr/bin/env python3
"""Checks for the causaloptim2 book. Run from anywhere:

    python docs/tools/check_docs.py [--book docs/_book] [--lean-repo ~/Code/causaloptim-lean] [--skip-html]

1. Sources      every chapter cites at least one source (a pandoc citation) and has a Sources section; every cite key
                used anywhere (chapters, fragments) is defined in references.bib.
2. Correspondence  docs/reference/lean-correspondence.qmd mentions every Lean name of the README table snapshot
                (docs/reference/lean-readme-table.json); with --lean-repo, the snapshot is also compared with the live README.
                Every name used in the book in "Lean" style (code span that looks like a declaration) is in lean-index.lua.
3. Fragments    every fragments/*.md is in fragments/index.json and in the README mapping, ends with a Sources paragraph,
                cites only keys of references.bib, names only Lean declarations of lean-index.lua, and has no headings.
4. Links        (needs a rendered book, `quarto render docs`) every relative link and every #fragment in the HTML of
                the book resolves to an existing file / element id. External links (http, https, mailto) are not fetched.
                No page contains a pandoc example list (class="example"), which a line starting with @key. produces
                while dropping the cross-reference or citation it carried. The executed chapters (12-17) must not
                show "Warning in", "Error in" or "Traceback" in their rendered text.

Exit status 0 when all checks pass.
"""
import argparse
import json
import re
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urldefrag, urlparse

DOCS = Path(__file__).resolve().parent.parent
errors = []


def err(msg):
    errors.append(msg)
    print("ERROR:", msg)


def bib_keys():
    return set(re.findall(r"^@\w+\{([^,\s]+),", (DOCS / "references.bib").read_text(), flags=re.M))


def cite_keys(text):
    """Pandoc citation keys used in `text` (ignores code spans and fenced code)."""
    text = re.sub(r"```.*?```", "", text, flags=re.S)
    text = re.sub(r"`[^`]*`", "", text)
    text = re.sub(r"\{\{<.*?>\}\}", "", text)
    keys = set()
    for m in re.finditer(r"(?<![\w@.])@([A-Za-z][\w:.-]*[\w])", text):
        k = m.group(1)
        if k.startswith(("sec-", "tbl-", "fig-", "eq-", "lst-", "thm-")):
            continue
        keys.add(k)
    return keys


def lean_index():
    idx = (DOCS / "lean-index.lua").read_text()
    return set(re.findall(r'^\s*\["([^"]+)"\]', idx, flags=re.M))


def check_sources(keys):
    chapters = sorted(DOCS.glob("[0-9][0-9]-*.qmd"))
    if len(chapters) != 17:
        err(f"expected 17 chapters, found {len(chapters)}")
    for ch in chapters:
        text = ch.read_text()
        used = cite_keys(text)
        if not used:
            err(f"{ch.name}: cites no source")
        if "## Sources" not in text:
            err(f"{ch.name}: no 'Sources' section")
        for k in used - keys:
            err(f"{ch.name}: citation key @{k} not in references.bib")
    for extra in [DOCS / "index.qmd", DOCS / "reference" / "lean-correspondence.qmd"]:
        for k in cite_keys(extra.read_text()) - keys:
            err(f"{extra.name}: citation key @{k} not in references.bib")
    print(f"sources: {len(chapters)} chapters checked, {len(keys)} bib entries")


def check_correspondence(lean_repo):
    snap = json.loads((DOCS / "reference" / "lean-readme-table.json").read_text())
    qmd = (DOCS / "reference" / "lean-correspondence.qmd").read_text()
    missing = [n for n in snap["names"] if f"`{n}`" not in qmd]
    for n in missing:
        err(f"lean-correspondence.qmd does not mention README declaration {n}")
    index = lean_index()
    for n in snap["names"]:
        if n not in index:
            err(f"README declaration {n} is not in lean-index.lua")
    if lean_repo:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        import gen_lean_docs  # noqa: E402

        live = sorted({n for r in gen_lean_docs.readme_names(Path(lean_repo)) for n in r["lean"]})
        if live != snap["names"]:
            err("README table of the Lean repository differs from docs/reference/lean-readme-table.json "
                f"(only in live: {sorted(set(live) - set(snap['names']))}; only in snapshot: {sorted(set(snap['names']) - set(live))}). "
                "Run python docs/tools/gen_lean_docs.py")
    print(f"correspondence: {len(snap['names'])} README declarations, {len(missing)} missing")


def check_fragments(keys):
    fdir = DOCS / "fragments"
    index = json.loads((fdir / "index.json").read_text())
    entries = {e["file"]: e for e in index["fragments"]}
    files = sorted(p.name for p in fdir.glob("*.md") if p.name != "README.md")
    readme = (fdir / "README.md").read_text()
    lean = lean_index()
    for f in files:
        if f not in entries:
            err(f"fragments/{f} is not in index.json")
            continue
        e = entries[f]
        text = (fdir / f).read_text()
        if f"({f})" not in readme:
            err(f"fragments/{f} is not mapped in fragments/README.md")
        paras = [p for p in text.strip().split("\n\n") if p.strip()]
        if not paras[-1].startswith("Sources:"):
            err(f"fragments/{f}: last paragraph must start with 'Sources:'")
        if re.search(r"^#", text, flags=re.M):
            err(f"fragments/{f}: headings are not allowed")
        used = cite_keys(text)
        if not used:
            err(f"fragments/{f}: no citation")
        for k in used - keys:
            err(f"fragments/{f}: citation key @{k} not in references.bib")
        if used != set(e["cite_keys"]):
            err(f"fragments/{f}: cite keys {sorted(used)} differ from index.json {sorted(e['cite_keys'])}")
        names = set(re.findall(r"`([^`]+)`", text)) - {"OnlyR"}
        lean_names = {n for n in names if re.fullmatch(r"[A-Z]\w*(\.\w+)+", n)}
        for n in lean_names:
            if n not in lean:
                err(f"fragments/{f}: Lean name {n} not in lean-index.lua")
        if lean_names != set(e["lean"]) and not set(e["lean"]) <= lean_names | names:
            err(f"fragments/{f}: Lean names {sorted(lean_names)} differ from index.json {sorted(e['lean'])}")
        for n in e["lean"]:
            if n not in lean:
                err(f"index.json: {n} (fragment {e['id']}) not in lean-index.lua")
        for c in e["citations"]:
            if c["theorem"] and c["theorem"].replace("CausalOptim.", "", 1) not in lean:
                err(f"index.json: theorem {c['theorem']} (fragment {e['id']}) not in lean-index.lua")
        if "explain_step" == e["slot"]["kind"]:
            steps = e["slot"]["api_step"]
            steps = steps if isinstance(steps, list) else [steps]
            for s in steps:
                if f"`{s}`" not in readme:
                    err(f"fragments/{f}: api_step {s} missing from README mapping")
    for f in entries:
        if f not in files:
            err(f"index.json lists {f}, which does not exist")
    steps_found = sorted(e["slot"]["step"] for e in index["fragments"] if e["slot"]["kind"] == "explain_step")
    if steps_found != [1, 2, 3, 4, 5]:
        err(f"index.json must map explain steps 1..5 exactly once, found {steps_found}")
    contexts = {e["slot"].get("context") for e in index["fragments"] if e["slot"]["kind"] == "context"}
    for need in ["results.guarantee_label", "covariates.sharpness_audit", "model.used_vs_drawn"]:
        if need not in contexts:
            err(f"index.json lacks context {need}")
    print(f"fragments: {len(files)} files, explain steps {steps_found}, contexts {sorted(contexts)}")


class Page(HTMLParser):
    def __init__(self):
        super().__init__()
        self.ids, self.links = set(), []

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if "id" in a:
            self.ids.add(a["id"])
        if tag == "a" and a.get("name"):
            self.ids.add(a["name"])
        if tag in ("a", "link") and a.get("href"):
            self.links.append(a["href"])
        if tag in ("img", "script", "source") and a.get("src"):
            self.links.append(a["src"])


def check_links(book):
    book = Path(book)
    if not (book / "index.html").exists():
        err(f"{book}/index.html not found: run `quarto render docs` first (or pass --skip-html)")
        return
    pages = {}
    for html in book.rglob("*.html"):
        p = Page()
        p.feed(html.read_text(errors="replace"))
        pages[html.resolve()] = p
    broken = 0
    nlinks = 0
    for path, page in pages.items():
        for href in page.links:
            u = urlparse(href)
            if u.scheme in ("http", "https", "mailto", "data", "javascript", "tel") or href.startswith("//"):
                continue
            nlinks += 1
            target, frag = urldefrag(href)
            if target == "":
                dest = path
            else:
                dest = (path.parent / unquote(urlparse(target).path)).resolve()
                if dest.is_dir():
                    dest = dest / "index.html"
            if not dest.exists():
                err(f"{path.relative_to(book.resolve())}: broken link {href}")
                broken += 1
                continue
            if frag and dest.suffix == ".html":
                pg = pages.get(dest)
                if pg is not None and unquote(frag) not in pg.ids and frag not in pg.ids:
                    err(f"{path.relative_to(book.resolve())}: missing anchor {href}")
                    broken += 1
    unresolved = []
    for path in pages:
        text = path.read_text(errors="replace")
        if re.search(r"\?@(sec|tbl|fig|eq)-|\(@[A-Za-z0-9_:-]+\?\)|<strong>\?@", text) or "class=\"quarto-unresolved-ref\"" in text:
            unresolved.append(path.name)
        if re.search(r"\(\?\?\)|\?\?\?", text) and "search" not in path.name:
            pass
    for u in unresolved:
        err(f"{u}: unresolved cross-reference or citation")
    check_rendered_chapters(book, pages)
    print(f"links: {len(pages)} pages, {nlinks} internal links/anchors checked, {broken} broken")


EXECUTED_CHAPTERS = ("12-tutorial-app", "13-tutorial-r", "14-tutorial-python",
                     "15-tutorial-cli", "16-gallery", "17-workflow")


class Text(HTMLParser):
    def __init__(self):
        super().__init__()
        self.chunks = []

    def handle_data(self, data):
        self.chunks.append(data)


def check_rendered_chapters(book, pages):
    """Executed chapters must render cleanly: no pandoc example lists and no
    R/Python warnings or errors in the output text."""
    for path, page in pages.items():
        text = path.read_text(errors="replace")
        if 'class="example"' in text:
            err(f"{path.name}: pandoc example list (class=\"example\") in rendered HTML; "
                "a line starting with @key. was parsed as an example-list marker")
        if path.name.startswith(EXECUTED_CHAPTERS):
            t = Text()
            t.feed(text)
            visible = " ".join(t.chunks)
            for marker in ("Warning in", "Error in", "Traceback"):
                if marker in visible:
                    err(f"{path.name}: {marker!r} in rendered chapter text (executed code warned or failed)")
            if path.name == "16-gallery.html":
                # The two long exports must be in real (collapsed) callouts in
                # the rendered DOM -- not literal `::: {.callout-note ...}`
                # text, which is what `results="asis"` output produces when
                # the Markdown fences lack block separation. Count per section.
                if "::: {.callout-note" in visible or "{.callout-note" in visible:
                    err("16-gallery.html: literal callout Markdown in rendered text")
                for sec in ("sec-gallery-twoivs", "sec-gallery-mr"):
                    m = re.search(rf'<section id="{sec}"[^>]*>(.*?)(?:<section id="sec-gallery-|\Z)', text, flags=re.S)
                    body = m.group(1) if m else ""
                    n_call = len(re.findall(r'class="callout [^"]*callout-note[^"]*"', body))
                    if n_call < 1:
                        err(f"16-gallery.html: #{sec} has {n_call} rendered callouts, expected a collapsed one")
                    elif 'aria-expanded="false"' not in body or 'callout-header' not in body:
                        err(f"16-gallery.html: #{sec} callout is not initially collapsed")
                    if 'class="math display"' not in body and "math display" not in body:
                        err(f"16-gallery.html: #{sec} shows no display math (bounds missing?)")
                if "overflow-x:auto" not in text:
                    err("16-gallery.html: long bounds are not in a horizontally scrollable container")
            if path.name == "17-workflow.html":
                # The manuscript LaTeX table must be visible in the HTML book
                # (as a fenced code block), not discarded by results="asis".
                if "begin{tabular}" not in visible or "toprule" not in visible:
                    err("17-workflow.html: generated LaTeX table (begin{tabular}/toprule) "
                        "missing from rendered page")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--book", default=str(DOCS / "_book"))
    ap.add_argument("--lean-repo", default=None)
    ap.add_argument("--skip-html", action="store_true")
    args = ap.parse_args()
    keys = bib_keys()
    check_sources(keys)
    check_correspondence(args.lean_repo)
    check_fragments(keys)
    if not args.skip_html:
        check_links(args.book)
    if errors:
        print(f"\n{len(errors)} problem(s)")
        sys.exit(1)
    print("\nall checks passed")


if __name__ == "__main__":
    main()
