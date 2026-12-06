#!/usr/bin/env python3
"""Triage of the differential run against causaloptim 1.1.0 (card E6).

Reads one or more run directories of `corpus/tools/diff_run.py` (after its summary stage), assigns every discrepancy
a root cause by the rules below, and **verifies** the root cause by re-running 1.1.0 on a reference that isolates it
and comparing causaloptim2's answer for the original problem against it (exact values at the 20 sample points, term
sets, P and alpha):

  root cause         1.x outcome                                  reference run of 1.1.0                class
  ----------------   ------------------------------------------   -----------------------------------   --------
  children_on_left   "Cannot intervene on V because it has        --relax-checks                        semantic
                     children on the leftside"
  condition6_crash   "invalid argument type" (the Condition 6     --relax-checks                        1x_bug
                     path check evaluates !NULL)
  path_rejected      "does not imply a linear objective" while    --query=<causaloptim2's parent-normal 1x_bug
                     causaloptim2 completes the query             form> (explicit nesting)
  path_silent        ok / empty bounds, but a wrong objective     --query=<parent-normal form>          semantic (D4)
                     (incomplete potential outcome not completed)
  zero_objective     empty bounds (scdd finds no vertex); the     none: causaloptim2's bounds must be   1x_bug
                     objective is identically zero                exactly [0, 0]
  monotone_nonbinary edge.monotone with a non-binary head         the monotone edge written as the      1x_bug
                     (`index == settozeroindex` recycles)         restriction H(T = 1) >= H(T = 0)

A discrepancy no rule explains, or whose reference run does not agree, is listed as `unexplained` for manual triage.

Usage:  python3 corpus/tools/diff_triage.py --out triage.json RUN_DIR [RUN_DIR ...] [--jobs 6]
Writes the triage JSON (one record per discrepancy, plus counts) and prints a summary. Reference runs are cached
under RUN_DIR/triage/.
"""
import argparse
import concurrent.futures as cf
import json
import os
import subprocess
from collections import Counter

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
CMP = os.path.join(ROOT, "target", "release", "examples", "diff_compare")
DRIVER = os.path.join(ROOT, "corpus", "tools", "diff_driver.R")
CLASS = {"children_on_left": "semantic", "condition6_crash": "1x_bug", "path_rejected": "1x_bug",
         "path_silent": "semantic", "zero_objective": "1x_bug", "monotone_nonbinary": "1x_bug"}


def load(p):
    with open(p) as fh:
        return json.load(fh)


def _stale(out_path, *inputs):
    """True when a cached output is older than any input it was derived from."""
    try:
        m = os.path.getmtime(out_path)
    except OSError:
        return True
    return any(os.path.exists(i) and os.path.getmtime(i) > m for i in inputs)


def mono_variant(doc):
    """Each monotone edge T -> H (binary T, single parent) as the restriction H(T = 1) >= H(T = 0)."""
    doc = json.loads(json.dumps(doc))
    cons = list(doc.get("constraints", []))
    for m in doc.pop("monotone_edges", []):
        parents = [e["from"] for e in doc["edges"] if e["to"] == m["to"]]
        if parents != [m["from"]]:
            return None
        cons.append("%s(%s = 1) >= %s(%s = 0)" % (m["to"], m["from"], m["to"], m["from"]))
    doc["constraints"] = cons
    return doc


def nonbinary_monotone_head(doc):
    lev = {v["name"]: v["levels"] for v in doc["variables"]}
    return any(lev[m["to"]] > 2 for m in doc.get("monotone_edges", []))


def reference_run(run, sid, tag, args, src):
    d = os.path.join(run, "triage")
    os.makedirs(d, exist_ok=True)
    aid = "%s-%s" % (sid, tag)
    side = os.path.join(d, aid + ".1x.json")
    if os.path.exists(side) and _stale(side, src):
        # The source problem/variant changed since the cached reference run.
        os.remove(side)
        for suffix in (".expected.json", ".compare.json"):
            stale = os.path.join(d, aid + suffix)
            if os.path.exists(stale):
                os.remove(stale)
    if not os.path.exists(side):
        try:
            subprocess.run(["Rscript", DRIVER, "--out-dir=" + d, "--id=" + aid, "--seed-id=" + sid, "--timeout=120"]
                           + args + [src], capture_output=True, timeout=180)
        except subprocess.TimeoutExpired:
            return {"tag": tag, "status": "timeout", "agrees": False}
    if not os.path.exists(side):
        return {"tag": tag, "status": "driver_failure", "agrees": False}
    s = load(side)
    res = {"tag": tag, "args": args, "status": s["status"], "message": s.get("message")}
    if s["status"] == "ok":
        cj = os.path.join(d, aid + ".compare.json")
        exp = os.path.join(d, aid + ".expected.json")
        prob = os.path.join(run, "problems", sid + ".cobound")
        if os.path.exists(cj) and _stale(cj, exp, prob, src):
            os.remove(cj)
        if not os.path.exists(cj):
            try:
                r = subprocess.run([CMP, prob, exp, "--no-lp"],
                                   capture_output=True, text=True, timeout=180)
                json.loads(r.stdout)
            except (subprocess.TimeoutExpired, ValueError):
                return {"tag": tag, "status": "compare_failed", "agrees": False}
            with open(cj, "w") as fh:
                fh.write(r.stdout)
        c = load(cj)
        k = c.get("compare", {})
        res.update({x: k.get(x) for x in ("lower_equal", "upper_equal", "n_points", "terms_equal",
                                          "constraints_equal", "d_oc1", "d_oc2")})
        res["model"] = c.get("model")
        # Numeric agreement alone is not evidence that two models are equivalent.
        # Non-binary monotonicity can change the response-type set and P while leaving
        # particular sampled bound values unchanged. Require the complete model too.
        m = res.get("model") or {}
        res["agrees"] = (k.get("n_points", 0) >= 20 and k["lower_equal"] == k["n_points"]
                         and k["upper_equal"] == k["n_points"] and k.get("parity") is True
                         and k.get("terms_equal") is True and k.get("constraints_equal") is True
                         and m.get("types_equal") is True and m.get("p_equal") is True
                         and m.get("alpha_equal") is True)
    return res


def triage_one(run, row):
    sid = row["id"]
    prob = os.path.join(run, "problems", sid + ".cobound")
    doc = load(prob)
    cmpd = load(os.path.join(run, "compare", sid + ".json"))
    msg = row.get("message_1x") or ""
    expanded = (cmpd.get("solve") or {}).get("query_expanded")
    rec = {"id": sid, "run": os.path.basename(run.rstrip("/")), "seed": row["seed"], "template": row["template"],
           "query": doc["query"], "query_expanded": expanded, "constraints": doc.get("constraints", []),
           "monotone_edges": doc.get("monotone_edges", []), "left": (doc.get("sides") or {}).get("left"),
           "outcome": row["outcome"], "status_1x": row["status_1x"], "message_1x": msg}
    cause, ref = None, None
    if row["outcome"] == "compare_crash":
        rec.update(root_cause="compare_failed", reference=None, verified=False, class_="unexplained")
        rec["class"] = rec.pop("class_")
        return rec
    if row["outcome"] == "only_2x_solves" and "children on the leftside" in msg:
        cause = "children_on_left"
        ref = reference_run(run, sid, "relaxed", ["--relax-checks"], prob)
    elif row["outcome"] == "only_2x_solves" and msg == "invalid argument type":
        cause = "condition6_crash"
        ref = reference_run(run, sid, "relaxed", ["--relax-checks"], prob)
    elif row["outcome"] == "only_2x_solves" and "linear objective" in msg and expanded and expanded != doc["query"]:
        cause = "path_rejected"
        ref = reference_run(run, sid, "explicit", ["--query=" + expanded], prob)
    elif row["outcome"] == "only_2x_solves" and row["status_1x"] == "empty_bounds":
        if cmpd.get("objective_is_zero") is True and cmpd.get("zero_at_points") is True:
            cause = "zero_objective"
            ref = {"tag": "zero", "agrees": True,
                   "note": "exactly zero 2.0 objective and zero bounds at stored sample points"}
        elif expanded and expanded != doc["query"]:
            cause = "path_silent"
            ref = reference_run(run, sid, "explicit", ["--query=" + expanded], prob)
    elif row["outcome"] in ("value_diff", "terms_or_constraints_diff") and nonbinary_monotone_head(doc):
        cause = "monotone_nonbinary"
        v = mono_variant(doc)
        if v is not None:
            vp = os.path.join(run, "triage", sid + "-mono.cobound")
            os.makedirs(os.path.dirname(vp), exist_ok=True)
            if not os.path.exists(vp) or load(vp) != v:
                with open(vp, "w") as fh:
                    json.dump(v, fh, indent=1)
            ref = reference_run(run, sid, "mono", [], vp)
            if (ref["status"] == "empty_bounds" and cmpd.get("objective_is_zero") is True
                    and cmpd.get("zero_at_points") is True):
                ref["agrees"] = True
                ref["note"] = "the restriction makes the objective identically zero; 1.x prints empty bounds, 2.0 [0, 0]"
    elif row["outcome"] in ("value_diff", "terms_or_constraints_diff") and expanded and expanded != doc["query"]:
        cause = "path_silent"
        ref = reference_run(run, sid, "explicit", ["--query=" + expanded], prob)
    if ref and not ref.get("agrees") and nonbinary_monotone_head(doc):
        variant = mono_variant(doc)
        if variant is not None:
            vp = os.path.join(run, "triage", sid + "-mono-relaxed.cobound")
            os.makedirs(os.path.dirname(vp), exist_ok=True)
            if not os.path.exists(vp) or load(vp) != variant:
                with open(vp, "w") as fh:
                    json.dump(variant, fh, indent=1)
            mono_ref = reference_run(run, sid, "mono-relaxed", ["--relax-checks"], vp)
            if (mono_ref.get("status") == "empty_bounds" and cmpd.get("objective_is_zero") is True
                    and cmpd.get("zero_at_points") is True):
                mono_ref["agrees"] = True
                mono_ref["note"] = "rewritten monotonicity has empty 1.x bounds and an exactly zero 2.0 objective"
            if mono_ref.get("agrees"):
                rec["secondary_root_cause"] = "monotone_nonbinary"
                # Preserve the initial rejection/path cause as primary, while disclosing
                # the additional monotonicity bug and using the repaired reference.
                cause, ref = cause or "monotone_nonbinary", mono_ref
    if (ref and ref.get("status") == "empty_bounds" and cmpd.get("objective_is_zero") is True
            and cmpd.get("zero_at_points") is True):
        ref["agrees"] = True
        ref["note"] = "exactly zero 2.0 objective; this reference has empty 1.x bounds"
    rec["root_cause"] = cause
    rec["reference"] = ref
    rec["verified"] = bool(ref and ref.get("agrees"))
    rec["class"] = CLASS.get(cause or "", "unexplained") if rec["verified"] else "unexplained"
    return rec


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("runs", nargs="+")
    ap.add_argument("--out", required=True)
    ap.add_argument("--jobs", type=int, default=6)
    a = ap.parse_args()
    work = []
    totals = Counter()
    for run in a.runs:
        s = load(os.path.join(run, "summary.json"))
        for k, v in s["outcomes"].items():
            totals[k] += v
        for row in s["discrepancies"]:
            work.append((run, row))
    with cf.ThreadPoolExecutor(a.jobs) as ex:
        recs = list(ex.map(lambda w: triage_one(*w), work))
    res = {"outcomes": dict(sorted(totals.items())),
           "classes": dict(sorted(Counter(r["class"] for r in recs).items())),
           "root_causes": dict(sorted(Counter("%s/%s" % (r["class"], r["root_cause"]) for r in recs).items())),
           "discrepancies": recs}
    with open(a.out, "w") as fh:
        json.dump(res, fh, indent=1)
    print(json.dumps({k: res[k] for k in ("outcomes", "classes", "root_causes")}, indent=1))
    for r in recs:
        if r["class"] == "unexplained":
            print("UNEXPLAINED", r["run"], r["id"], r["outcome"], r["query"], r["message_1x"][:80], r["reference"])


if __name__ == "__main__":
    main()
