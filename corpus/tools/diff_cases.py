#!/usr/bin/env python3
"""Build the differential corpus cases `corpus/cases/diff-<n>.{cobound,expected.json}` (card E6).

Each entry of `corpus/tools/diff_cases.json` is one discrepancy found by the differential run against causaloptim
1.1.0 (`corpus/tools/diff_run.py`), triaged in `spec/reports/differential.md`. The script

1. writes `corpus/cases/<id>.cobound`: the generated problem (`causaloptim2 gen --seed S <gen_args>`) or, for a shrunk
   reproducer, the inline `cobound` of the entry, with the title and description replaced;
2. either (a) reuses an already computed 1.x reference file (`reference_file`, written by the triage run in
   `target/e6/<run>/triage/` or the stock run in `target/e6/<run>/1x/`), transforming only `case`, `title`,
   `source`, `model.cobound` and adding the `differential` block, or (b) runs
   `corpus/tools/diff_driver.R` on it (`--id=<id>`, so the sample points are seeded by the case id) with the
   reference the triage chose:
     `1x`              stock causaloptim 1.1.0
     `1x_relaxed`      1.1.0 with its two graph-specific query checks removed (`--relax-checks`): the reference for
                       queries 1.x rejects only through those checks
     `1x_explicit`     1.1.0 on the explicitly nested query `query_1x` (same model, same sample points): the reference
                       for queries 1.x completes wrongly (deviation D4)
     `1x_mono`         1.1.0 on the variant model with each monotone edge written as the restriction
                       `H(T = 1) >= H(T = 0)` (the reference model's constraints differ from the case's
                       `monotone_edges`; see the entry's `reference_file` / driver variant)
     `1x_mono_relaxed` as `1x_mono`, with `--relax-checks` as well
     `zero_objective`  1.x prints empty bounds because the objective is identically zero; recorded as an expected
                       error at stage `optimize_effect_2`, and the corpus harness requires [0, 0]. The
                       `reference_file` (when present) is the genuine empty-bounds run that proves this: stock
                       1.x when stock itself returns empty bounds, otherwise the relaxed / mono-variant run
                       (stock may reject the query or return a non-zero bound for another reason; the entry's
                       `status_1x` / `message_1x` always record the stock outcome, and `reference_detail`
                       records which run produced the file). It is never labelled as a stock result.
   Reused reference files keep the sample points seeded by the original generated id (`--seed-id=<gen_id>` in
   the triage run), not by the diff id; that is recorded in the `differential` block. Reused files are written
   with indent 1 (the triage driver's format) to keep the corpus size down; driver-generated files use indent 2.
3. adds a `differential` block (class, root cause, the original 1.x outcome, the reference) to the expected.json.

Deterministic: a second run writes byte-identical files. Needs R with causaloptim 1.1.0 and a release build of the CLI
(`cargo build --release -p co-cli`) for entries without `reference_file`; entries with `reference_file` need
neither (the reference files under `target/e6/` must already exist).

Usage:  python3 corpus/tools/diff_cases.py [id ...]
"""
import json
import os
import subprocess
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
CASES = os.path.join(ROOT, "corpus", "cases")
CLI = os.path.join(ROOT, "target", "release", "causaloptim2")
DRIVER = os.path.join(ROOT, "corpus", "tools", "diff_driver.R")
MANIFEST = os.path.join(ROOT, "corpus", "tools", "diff_cases.json")
CLASSES = {"1x_bug": "1.x bug", "2x_bug": "2.0 bug", "semantic": "spec-defined semantic difference",
           "unexplained": "unexplained", "agreement": "agreement"}


def build(e):
    cid = e["id"]
    if "cobound" in e:
        doc = json.loads(json.dumps(e["cobound"]))
        doc.setdefault("metadata", {})
    elif "cobound_file" in e:
        with open(os.path.join(ROOT, e["cobound_file"])) as fh:
            doc = json.load(fh)
    else:
        out = subprocess.run([CLI, "gen", "--seed", str(e["seed"])] + e.get("gen_args", "").split(),
                             check=True, capture_output=True, text=True).stdout
        doc = json.loads(out)
    meta = doc["metadata"]
    meta["title"] = "%s: %s" % (cid, e["title"])
    if "cobound_file" in e:
        origin = "co-gen seed %d, original problem file %s (%s)" % (
            e["seed"], e["cobound_file"], e.get("run", ""))
    elif "seed" in e:
        origin = ("co-gen seed %d (`%s`)" % (e["seed"], meta["generator"]["command"]))
    else:
        origin = "reproducer from co-gen seed %d" % e["shrunk_from"]
    meta["description"] = "Differential case (card E6, spec/reports/differential.md), %s. %s: %s" % (
        origin, CLASSES[e["class"]], e["summary"])
    path = os.path.join(CASES, cid + ".cobound")
    with open(path, "w") as fh:
        fh.write(json.dumps(doc, indent=2, ensure_ascii=False) + "\n")

    ref = e["reference"]
    if "reference_file" in e:
        # Reuse the genuine 1.x reference computed by the triage/stock run. Only the case identity and
        # the differential block are new; bounds, dual, sample points and observable constraints are
        # byte-for-byte the triage/stock data (modulo JSON formatting).
        src = os.path.join(ROOT, e["reference_file"])
        exp = json.load(open(src))
        exp["case"] = cid
        exp["title"] = meta["title"]
        exp["source"] = "co-gen: %s.cobound (differential run %s)" % (e.get("gen_id", cid), e.get("run", ""))
        if isinstance(exp.get("model"), dict):
            exp["model"]["cobound"] = cid + ".cobound"
        want_status = "expected_error" if ref in ("zero_objective", "stock_error_primal") else "ok"
        if exp.get("status") != want_status:
            raise SystemExit("%s: reference file %s has status %s, expected %s"
                             % (cid, e["reference_file"], exp.get("status"), want_status))
        ref_query = e.get("query_1x")
        if ref_query is None:
            q = exp.get("query") or {}
            ref_query = q.get("effect", doc["query"]) if isinstance(q, dict) else doc["query"]
        exp["differential"] = {
            "class": e["class"],
            "class_label": CLASSES[e["class"]],
            "root_cause": e["root_cause"],
            "summary": e["summary"],
            "query": doc["query"],
            "status_1x": e["status_1x"],
            "message_1x": e.get("message_1x"),
            "reference": ref,
            "reference_query": ref_query,
            "origin": origin,
            "gen_id": e.get("gen_id"),
            "report": "spec/reports/differential.md",
            "reference_file": e["reference_file"],
        }
        if e.get("reference_detail"):
            exp["differential"]["reference_detail"] = e["reference_detail"]
        for field in ("verified", "verification_scope", "secondary_root_cause"):
            if field in e:
                exp["differential"][field] = e[field]
        if e.get("expected_expansion"):
            exp["differential"]["expected_expansion"] = e["expected_expansion"]
        if ref == "stock_error_primal" and exp.get("expected_error", {}).get("stage") == "optimize_effect_2":
            exp["expected_error"]["note"] = ("1.x accepts the original query but returns empty bounds; "
                                               "the cause is separately triaged, not inferred from emptiness.")
        exp_path = os.path.join(CASES, cid + ".expected.json")
        with open(exp_path, "w") as fh:
            fh.write(json.dumps(exp, indent=1, ensure_ascii=False) + "\n")
        return cid, exp["status"]

    args = ["Rscript", DRIVER, "--out-dir=" + CASES, "--id=" + cid, "--timeout=600", "--cli=" + CLI]
    if ref == "1x_relaxed":
        args.append("--relax-checks")
    if ref == "1x_explicit":
        args.append("--query=" + e["query_1x"])
    source_path = path
    if ref in ("1x_mono", "1x_mono_relaxed"):
        # causaloptim 1.x's non-binary edge.monotone implementation differs from
        # the spec. Express the same order as 1.x response-type restrictions.
        variant = json.loads(json.dumps(doc))
        constraints = list(variant.get("constraints", []))
        for edge in variant.pop("monotone_edges", []):
            parents = [x["from"] for x in variant["edges"] if x["to"] == edge["to"]]
            if parents != [edge["from"]]:
                raise ValueError("1x_mono requires a single-parent head")
            constraints.append("%s(%s = 1) >= %s(%s = 0)" %
                               (edge["to"], edge["from"], edge["to"], edge["from"]))
        variant["constraints"] = constraints
        source_path = os.path.join(ROOT, "target", cid + "-mono.cobound")
        os.makedirs(os.path.dirname(source_path), exist_ok=True)
        with open(source_path, "w") as fh:
            json.dump(variant, fh, indent=2)
        if ref == "1x_mono_relaxed":
            args.append("--relax-checks")
    args.append(source_path)
    subprocess.run(args, check=True, capture_output=True)
    side_path = os.path.join(CASES, cid + ".1x.json")
    side = json.load(open(side_path))
    os.remove(side_path)
    want = "empty_bounds" if ref == "zero_objective" else "ok"
    if side["status"] != want:
        raise SystemExit("%s: the %s reference run gives status %s (%s), expected %s"
                         % (cid, ref, side["status"], side.get("message"), want))
    exp_path = os.path.join(CASES, cid + ".expected.json")
    exp = json.load(open(exp_path))
    exp["differential"] = {
        "class": e["class"],
        "class_label": CLASSES[e["class"]],
        "root_cause": e["root_cause"],
        "summary": e["summary"],
        "query": doc["query"],
        "status_1x": e["status_1x"],
        "message_1x": e.get("message_1x"),
        "reference": ref,
        "reference_query": e.get("query_1x", doc["query"]),
        "origin": origin,
        "report": "spec/reports/differential.md",
    }
    for field in ("verified", "verification_scope", "secondary_root_cause"):
        if field in e:
            exp["differential"][field] = e[field]
    with open(exp_path, "w") as fh:
        fh.write(json.dumps(exp, indent=2, ensure_ascii=False) + "\n")
    return cid, side["status"]


def main():
    entries = json.load(open(MANIFEST))["cases"]
    only = set(sys.argv[1:])
    for e in entries:
        if only and e["id"] not in only:
            continue
        print("%-8s %s" % build(e), flush=True)


if __name__ == "__main__":
    main()
