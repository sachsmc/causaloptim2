#!/usr/bin/env python3
"""Copy the workspace crates into the R package FFI crate.

Run from the monorepo root:
    python3 bindings/r/causaloptim2/tools/sync_crates.py

Copies crates/{co-model,co-query,co-lp,co-bounds,co-poly,co-cert} into
bindings/r/causaloptim2/src/rust/crates/, stripping workspace
inheritance (version.workspace etc.) so the copies build standalone
as path dependencies of the extendr FFI crate. Re-run when the core
crates change, then re-run tools/vendor.R.
"""
import shutil
import re
import pathlib

WORK = pathlib.Path(__file__).resolve().parents[4]  # monorepo root
CRATES = ["co-model", "co-query", "co-lp", "co-bounds", "co-poly", "co-cert", "co-cov"]
VALS = {
    "version": '"0.1.0"',
    "edition": '"2021"',
    "rust-version": '"1.90"',
    "authors": '["Michael C Sachs"]',
    "repository": '"https://github.com/sachsmc/causaloptim2"',
}

def strip_sections(text: str, names=("example", "bench", "test")) -> str:
    """Drop `[[example]]` / `[[bench]]` / `[[test]]` tables.

    `.Rbuildignore` keeps `crates/*/examples`, `benches` and `tests` out of the CRAN tarball,
    so a manifest that still declares them fails to parse ("can't find the example ...").
    """
    out, skip = [], False
    for line in text.splitlines(keepends=True):
        s = line.strip()
        if s.startswith("[") and s.endswith("]"):
            skip = s.strip("[]").strip() in names
        if not skip:
            out.append(line)
    return "".join(out)


def fix(ct: pathlib.Path):
    text = ct.read_text()
    for k, v in VALS.items():
        text = re.sub(r"^(%s\.workspace\s*=\s*).*$" % re.escape(k),
                      lambda m, vv=v, kk=k: f"{kk} = {vv}", text, flags=re.M)
    # Remove any trailing [workspace] (copies must not be their own workspace;
    # the FFI crate's [workspace] governs).
    text = re.sub(r"\n\[workspace\]\s*$", "\n", text)
    text = strip_sections(text).rstrip("\n") + "\n"
    # co-gen (card E6) is a test-only generator that is not vendored; the dev-dependency would
    # otherwise make cargo look for ../co-gen when it loads this path dependency.
    text = re.sub(r"^co-gen\s*=.*\n", "", text, flags=re.M)
    ct.write_text(text)

def main():
    dest_root = WORK / "bindings" / "r" / "causaloptim2" / "src" / "rust" / "crates"
    if dest_root.exists():
        shutil.rmtree(dest_root)
    dest_root.mkdir(parents=True)
    for c in CRATES:
        src = WORK / "crates" / c
        dst = dest_root / c
        shutil.copytree(src, dst, ignore=shutil.ignore_patterns("target", ".git"))
        fix(dst / "Cargo.toml")
        print(f"copied {c}")

if __name__ == "__main__":
    main()
