#!/usr/bin/env python3
"""Differential run against causaloptim 1.1.0 (card E6).

Stages (each is skipped for files whose output already exists, so an interrupted run resumes):

  gen      target/release/causaloptim2 gen --seed S --count N --out-dir OUT/problems
  r        Rscript corpus/tools/diff_driver.R per problem (parallel, --jobs) -> OUT/1x/<id>.{expected,1x}.json;
           the 1.x pipeline gets --timeout seconds (default 60); the R process is killed after timeout + 60 s
  compare  target/release/examples/diff_compare <problem> <expected.json> -> OUT/compare/<id>.json
  summary  OUT/summary.json and OUT/summary.md: counts per outcome, and the discrepancy list

Outcomes (summary):
  agree             1.x ok, 2.0 solves, exact values equal at every sample point (term sets and observable constraints
                    are reported separately: with constraint rows 2.0 does not prune dominated terms)
  agree_error       1.x rejects the query and 2.0 rejects it too
  value_diff        1.x ok, 2.0 solves, some value differs                                         (discrepancy)
  only_2x_solves    1.x rejects or returns no bounds, 2.0 solves                                    (discrepancy)
  only_1x_solves    1.x ok, 2.0 fails                                                               (discrepancy)
  timeout           1.x did not finish within the limit (excluded)
  1x_failure        1.x fails in create_causalmodel (model_error) or the driver fails (excluded, listed)

Build first:  cargo build --release -p co-cli -p co-bounds --example diff_compare
Usage:        python3 corpus/tools/diff_run.py --out DIR [--seed 0] [--count 600] [--jobs 12] [--timeout 60]
                                               [--gen-args "..."] [--stages gen,r,compare,summary]
"""

import argparse
import concurrent.futures as cf
import json
import os
import subprocess
import sys
import time
from collections import Counter

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
CLI = os.path.join(ROOT, "target", "release", "causaloptim2")
CMP = os.path.join(ROOT, "target", "release", "examples", "diff_compare")
DRIVER = os.path.join(ROOT, "corpus", "tools", "diff_driver.R")


def stem(f):
    return os.path.basename(f)[: -len(".cobound")]


def _stale(out_path, *inputs):
    """True when a cached output is older than any input it was derived from."""
    try:
        m = os.path.getmtime(out_path)
    except OSError:
        return True
    return any(os.path.exists(i) and os.path.getmtime(i) > m for i in inputs)


def run_r(f, out1x, timeout):
    sid = stem(f)
    side = os.path.join(out1x, sid + ".1x.json")
    if os.path.exists(side) and not _stale(side, f):
        return sid, "cached"
    if os.path.exists(side):
        os.remove(side)  # the problem changed since the cached run; do not reuse it
    exp = os.path.join(out1x, sid + ".expected.json")
    if os.path.exists(exp) and _stale(exp, f):
        os.remove(exp)
    t0 = time.time()
    timed_out = False
    result = None
    try:
        result = subprocess.run(
            ["Rscript", DRIVER, "--out-dir=" + out1x, "--timeout=%d" % timeout, "--cli=" + CLI, f],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
            timeout=timeout + 60,
            check=False,
        )
    except subprocess.TimeoutExpired:
        timed_out = True
    if not os.path.exists(side):
        # A missing sidecar is a timeout only when the outer watchdog actually fired;
        # an R startup or driver crash must not be counted as a timed-out 1.x solve.
        if timed_out:
            status, message = "timeout", "R process killed after %.0f s" % (time.time() - t0)
        else:
            assert result is not None
            status, message = "driver_error", "driver exited %s without sidecar: %s" % (
                result.returncode, result.stderr[-1000:])
        with open(side, "w") as fh:
            json.dump({"id": sid, "file": f, "status": status, "message": message}, fh, indent=2)
    return sid, json.load(open(side))["status"]


def run_cmp(f, out1x, outc):
    sid = stem(f)
    dst = os.path.join(outc, sid + ".json")
    exp = os.path.join(out1x, sid + ".expected.json")
    if os.path.exists(dst) and not _stale(dst, f, exp):
        return sid
    if os.path.exists(dst):
        os.remove(dst)  # problem or reference data changed since the cached comparison
    if not os.path.exists(exp):
        return sid
    d = None
    # the exact primal LPs (co-bounds' and 1.x's unmerged problem, at 20 points) dominate the time on the larger
    # problems; when the full comparison does not finish in 900 s, compare without them
    for extra in ([], ["--no-lp"]):
        try:
            r = subprocess.run([CMP, f, exp] + extra, capture_output=True, text=True, timeout=900)
            d = json.loads(r.stdout)
            if extra:
                d["lp_skipped"] = "the comparison with the primal LPs did not finish in 900 s"
            break
        except subprocess.TimeoutExpired:
            d = {"crash": True, "stderr": "diff_compare %s timed out after 900 s" % " ".join(extra)}
        except ValueError:
            d = {"crash": True, "stderr": r.stderr[-4000:], "returncode": r.returncode}
            break
    with open(dst, "w") as fh:
        json.dump(d, fh, indent=1)
    return sid


def classify(side, cmpd):
    st = side["status"]
    if st == "timeout":
        return "timeout"
    if st in ("model_error", "driver_error", "unsupported"):
        return "1x_failure"
    if cmpd is None or cmpd.get("crash"):
        return "compare_crash"
    solved = cmpd["solve"]["ok"]
    if st == "ok":
        if not solved:
            return "only_1x_solves"
        c = cmpd["compare"]
        n = c["n_points"]
        # n_points includes extras; require at least the 20 prescribed samples.
        if n < 20:
            return "compare_crash"
        if c["lower_equal"] != n or c["upper_equal"] != n:
            return "value_diff"
        return "agree" if c["terms_equal"] and c["constraints_equal"] else "terms_or_constraints_diff"
    # rejected / empty_bounds
    return "only_2x_solves" if solved else "agree_error"


def summary(out, files):
    rows = []
    for f in files:
        sid = stem(f)
        side_p = os.path.join(out, "1x", sid + ".1x.json")
        if not os.path.exists(side_p):
            continue
        side = json.load(open(side_p))
        cp = os.path.join(out, "compare", sid + ".json")
        cmpd = json.load(open(cp)) if os.path.exists(cp) else None
        doc = json.load(open(f))
        g = doc["metadata"]["generator"]
        row = {
            "id": sid, "seed": g["seed"], "template": g["template"], "query": doc["query"],
            "n_vars": len(doc["variables"]), "constraints": doc.get("constraints", []),
            "monotone_edges": len(doc.get("monotone_edges", [])),
            "status_1x": side["status"], "message_1x": side.get("message"),
            "time_1x": (side.get("times") or {}).get("total_s"),
            "outcome": classify(side, cmpd),
        }
        if cmpd and not cmpd.get("crash"):
            s = cmpd["solve"]
            row["solve_ok"] = s["ok"]
            row["codes"] = s.get("codes")
            row["message_2x"] = s.get("message")
            row["ms_2x"] = s.get("ms")
            row["query_expanded"] = s.get("query_expanded")
            if "compare" in cmpd:
                c = cmpd["compare"]
                row.update({k: c[k] for k in ("terms_equal", "constraints_equal", "lower_equal", "upper_equal",
                                               "n_points", "d_oc1")})
                row["problems"] = c["problems"][:4]
            if "model" in cmpd:
                row["model"] = cmpd["model"]
            if "lp" in cmpd:
                row["lp"] = cmpd["lp"]
        rows.append(row)
    cnt = Counter(r["outcome"] for r in rows)
    finished = [r for r in rows if r["outcome"] not in ("timeout", "1x_failure")]
    agree_ok = [r for r in rows if r["outcome"] == "agree"]
    res = {
        "n_problems": len(rows),
        "n_1x_finished": len(finished),
        "outcomes": dict(sorted(cnt.items())),
        "agree_terms_equal": sum(1 for r in agree_ok if r.get("terms_equal")),
        "agree_constraints_equal": sum(1 for r in agree_ok if r.get("constraints_equal")),
        "templates": dict(sorted(Counter(r["template"] for r in finished).items())),
        "with_restrictions": sum(1 for r in finished if r["constraints"] or r["monotone_edges"]),
        "discrepancies": [r for r in rows if r["outcome"] in
                          ("value_diff", "only_2x_solves", "only_1x_solves", "compare_crash",
                           "terms_or_constraints_diff")],
        "agree_with_term_or_constraint_diff": [
            {k: r.get(k) for k in ("id", "query", "constraints", "terms_equal", "constraints_equal", "problems")}
            for r in agree_ok if not (r.get("terms_equal") and r.get("constraints_equal"))],
        "excluded": [{k: r.get(k) for k in ("id", "status_1x", "message_1x")} for r in rows
                     if r["outcome"] in ("timeout", "1x_failure")],
    }
    with open(os.path.join(out, "summary.json"), "w") as fh:
        json.dump(res, fh, indent=1)
    with open(os.path.join(out, "rows.jsonl"), "w") as fh:
        for r in rows:
            fh.write(json.dumps(r) + "\n")
    print(json.dumps({k: res[k] for k in ("n_problems", "n_1x_finished", "outcomes", "agree_terms_equal",
                                          "agree_constraints_equal", "templates", "with_restrictions")}, indent=1))
    for r in res["discrepancies"]:
        print("%-10s %-15s %-12s %s | 2.0: %s | 1.x: %s" % (r["id"], r["outcome"], r["status_1x"], r["query"],
                                                         (r.get("codes") or "") if not r.get("solve_ok") else "ok",
                                                         (r.get("message_1x") or "")[:100]))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--count", type=int, default=600)
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) - 2))
    ap.add_argument("--timeout", type=int, default=60)
    ap.add_argument("--gen-args", default="")
    ap.add_argument("--stages", default="gen,r,compare,summary")
    a = ap.parse_args()
    out = os.path.abspath(a.out)
    pdir, out1x, outc = (os.path.join(out, d) for d in ("problems", "1x", "compare"))
    for d in (pdir, out1x, outc):
        os.makedirs(d, exist_ok=True)
    stages = a.stages.split(",")
    if "gen" in stages:
        subprocess.run([CLI, "gen", "--seed", str(a.seed), "--count", str(a.count), "--out-dir", pdir]
                       + a.gen_args.split(), check=True)
    files = sorted((os.path.join(pdir, f) for f in os.listdir(pdir) if f.endswith(".cobound")),
                   key=lambda s: (len(s), s))
    if "r" in stages:
        t0 = time.time()
        done = 0
        with cf.ThreadPoolExecutor(a.jobs) as ex:
            for sid, st in ex.map(lambda f: run_r(f, out1x, a.timeout), files):
                done += 1
                if done % 50 == 0:
                    print("r: %d/%d (%.0f s)" % (done, len(files), time.time() - t0), file=sys.stderr, flush=True)
    if "compare" in stages:
        with cf.ThreadPoolExecutor(a.jobs) as ex:
            list(ex.map(lambda f: run_cmp(f, out1x, outc), files))
    if "summary" in stages:
        summary(out, files)


if __name__ == "__main__":
    main()
