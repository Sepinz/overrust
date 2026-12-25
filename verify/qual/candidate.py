"""`run.py --candidate`: the gate for a release candidate, in one command on one build.

Every check, deep, once per flag mode (default, `--experimental all`, `--goal size`, `--no-opt`), each with the
released build as the baseline (rc.5 by default, rc5.exe beside --exe; `--baseline rc4.exe` for rc.4); then one verdict file, `verdict.json` and `verdict.txt`, which says for each oracle what it covers
and what it found in each mode, and for every regression entry of `corpus.py` whether it held. It records no
timing (a run's own summaries, in one folder per mode, still have theirs).

Verdict: PASS when every mode ran every check with no finding and no harness error; KNOWN when the only findings
are known defects (listed, for whoever decides the release); FAIL otherwise. Exit code 0, 1 and 2 for these."""

import json
import os
import subprocess
import sys

import corpus
from proc import Child

HERE = os.path.dirname(os.path.abspath(__file__))
MODES = (("default", None), ("experimental-all", "--experimental all"), ("goal-size", "--goal size"),
         ("no-opt", "--no-opt"))

# What each oracle stands for: the requirement it covers (letters as in README.md) and what it judges.
COVERS = {
    "known": "regression: every defect found so far, each with its right outcome (corpus.py)",
    "verdicts": "(b) every right test passes, every wrong one fails, no right test is \"not run\" (feature programs)",
    "frozen": "(a) `compile` byte-identical with and without tests, helper and test-only package (feature programs)",
    "vsrc4": "(c) the mode alone against the baseline (rc.5; the name is rc.4's) and against its source's values, "
             "default and `bots` worlds",
    "noopt": "(d) optimised against --no-opt, simulated",
    "diag": "(e) language server and MCP diagnostics and verdicts equal the CLI's",
    "repeat": "(f) repeat compiles byte-identical, repeat test runs identical",
    "determinism": "(f) determinism of compile and reports over generated and corpus programs",
    "mutants": "false passes: a test asserting the mode's outputs fails on every non-equivalent mode mutant",
    "isolation": "tests leave the mode's text, messages, stats, explain, cost and source map unchanged",
    "carry": "what a test proves is not taken as known in the mode",
    "tested": "a test sees the mode that ships (settled numbers)",
    "packages": "a package's or the app's tests leave the app's text unchanged",
    "termination": "every command ends: compile, check, stats, explain, cost, analyze, simulate, test, lsp",
    "equivalence": "subroutine and inlined forms compute the same; resource-filled programs still right",
    "live": "live HUD and chase arguments stay per player",
    "order": "arguments and defaults evaluated in the agreed order",
    "left": "a `left` rule computes what the documented model says, and changes no other rule",
    "released": "the faults released in rc.4 stay fixed",
    "budgets": "programs within the Workshop limits compile and run right; over them, refused",
    "sweep": "every public program: newly refused, newly accepted and changed text against the baseline",
}


def run_mode(o, name, flags, out):
    cmd = [sys.executable, "-I", os.path.join(HERE, "run.py"), "--exe", o.exe, "--deep", "--out", out,
           "--baseline", o.baseline, "--memory", str(o.memory), "--min-disk", str(o.min_disk)]
    if flags:
        cmd.append(f"--flags={flags}")
    if o.sim:
        cmd += ["--sim", o.sim]
    for check in o.check or ():         # narrowing is for trying the gate out: a narrowed gate says so
        cmd += ["--check", check]
    if o.seeds:
        cmd += ["--seeds", str(o.seeds)]
    print(f"candidate: {name}: {' '.join(cmd[2:])}", flush=True)
    child = Child(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        child.wait()
    finally:
        child.end()
    path = os.path.join(out, "summary.json")
    if not os.path.exists(path):
        return None
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def regression(summary):
    """{corpus id: "held" | "found" | "not reached"} from one mode's `known` check."""
    if summary is None or "known" not in summary["checks"]:
        return {k.id: "not reached" for k in corpus.ALL}
    found = {r["signature"].split(":")[0] for r in summary["groups"] if r["check"] == "known"}
    return {k.id: ("found" if k.id in found else "held") for k in corpus.ALL}


def mode_report(summary):
    if summary is None:
        return {"ran": False}
    groups = summary["groups"]
    return {
        "ran": True,
        "checks": {c: {"cases": f["cases"],
                       "new": sum(r["count"] for r in groups if r["check"] == c and not r["note"] and not r["known"]),
                       "known": sorted({r["known"] for r in groups if r["check"] == c and not r["note"] and r["known"]}),
                       "notes": sum(r["count"] for r in groups if r["check"] == c and r["note"])}
                   for c, f in summary["checks"].items()},
        "new_findings": [{"check": r["check"], "signature": r["signature"], "count": r["count"], "repeat": r["repeat"],
                          "folder": r["folder"]} for r in groups if not r["note"] and not r["known"]],
        "known_ids": summary["known_ids"],
        "harness_errors": len(summary["harness_errors"]),
        "not_run": summary["not_run"],
    }


def gate(o):
    if not o.baseline:
        print("run.py --candidate: needs the released build (--baseline, or rc5.exe beside --exe)", file=sys.stderr)
        return 2
    out = os.path.abspath(o.out)
    os.makedirs(out, exist_ok=True)
    modes, regress = {}, {}
    for name, flags in MODES:
        s = run_mode(o, name, flags, os.path.join(out, name))
        modes[name] = mode_report(s)
        regress[name] = regression(s)
        if s is None:
            print(f"candidate: {name} wrote no summary", file=sys.stderr)
        if s and s.get("version"):
            o.version = s["version"]
    bad = any(not m["ran"] or m["new_findings"] or m["harness_errors"] or m["not_run"] for m in modes.values())
    known = sorted({k for m in modes.values() if m["ran"] for k in m["known_ids"]})
    verdict = "FAIL" if bad else "KNOWN" if known else "PASS"
    if o.check or o.seeds:
        verdict = f"NARROWED ({verdict})"
    report = {"verdict": verdict, "exe": os.path.abspath(o.exe), "baseline": os.path.abspath(o.baseline),
              "version": getattr(o, "version", "?"), "known_open": known,
              "oracles": {c: {"covers": what, **{n: modes[n]["checks"].get(c) if modes[n]["ran"] else None
                                                 for n, _ in MODES}} for c, what in COVERS.items()},
              "modes": modes,
              "regression": {k.id: {"title": k.title, **{n: regress[n][k.id] for n, _ in MODES}} for k in corpus.ALL}}
    with open(os.path.join(out, "verdict.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(report, f, indent=1)
    with open(os.path.join(out, "verdict.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write(text(report))
    print(text(report))
    return {"PASS": 0, "KNOWN": 1, "FAIL": 2}.get(verdict, 2)


def text(r):
    names = [n for n, _ in MODES]
    lines = [f"{r['verdict']}: {r['version']} {r['exe']} (baseline {r['baseline']})",
             f"known defects still open: {', '.join(r['known_open']) or 'none'}", "",
             "oracle | covers | " + " | ".join(names)]
    for c, row in r["oracles"].items():
        if all(row[n] is None for n in names) and r["verdict"].startswith("NARROWED"):
            continue
        cells = []
        for n in names:
            x = row[n]
            cells.append("not run" if x is None else
                         f"{x['cases']} cases, {x['new']} new" + (f", known {'/'.join(x['known'])}" if x["known"] else ""))
        lines.append(f"{c} | {row['covers']} | " + " | ".join(cells))
    for n in names:
        m = r["modes"][n]
        if not m["ran"]:
            lines.append(f"\n{n}: did not run")
            continue
        for f in m["new_findings"]:
            lines.append(f"\n{n}: NEW {f['check']}: {f['signature']} (x{f['count']})\n    {f['repeat']}")
        if m["harness_errors"] or m["not_run"]:
            lines.append(f"\n{n}: {m['harness_errors']} harness errors; not run: {m['not_run']}")
    lines += ["", "regression | " + " | ".join(names)]
    for k, row in r["regression"].items():
        lines.append(f"{k} | " + " | ".join(row[n] for n in names))
    return "\n".join(lines) + "\n"
