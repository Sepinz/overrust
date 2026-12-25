#!/usr/bin/env python3
"""P1 size study: elements and simulated work per configuration.

Runs `overrust stats` (elements) and `overrust cost --json` (work) for a
set of programs under named configurations and writes the per-program
numbers to a JSON file kept OUTSIDE the repository; the repository gets
only aggregates (`aggregate.py`).

The licensed OverPy corpus is a black box. This script runs the compiler
on the corpus paths and reads only its numeric reports (the element count
and the work counters). It never reads, prints or keeps a program's text
or the compiler's output for it.

  python measure.py --overrust PATH --out FILE [--sets workloads,corpus,examples]
                    [--configs a,b,c] [--work] [-j 6]

Environment: BENCH_HOME is the bench worktree (default C:/Projects/OverRust-bench/bench).
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

BENCH_HOME = Path(os.environ.get("BENCH_HOME", "C:/Projects/OverRust-bench/bench"))
HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE.parent))
import clipping  # noqa: E402

PASSES = ["fold", "long-strings", "inline-locals", "living-players", "loop-builtins", "hoist"]
EXPERIMENTAL = [
    "outline", "condition-order", "f32-fold", "operand-order", "event-filter",
    "loop-builtins", "no-churn", "reevaluation", "inspector-off", "packed-structs",
    "const-tables", "const-forms", "pack-strings", "skip-if",
]


def configs() -> dict[str, list[str]]:
    c: dict[str, list[str]] = {
        "noopt": ["--no-opt"],
        "default": [],
        "size": ["--goal", "size"],
        "speed": ["--goal", "speed"],
    }
    for p in PASSES:
        c[f"off:{p}"] = [f"--no-opt={p}"]
        others = ",".join(q for q in PASSES if q != p)
        c[f"only:{p}"] = [f"--no-opt={others}"]
        c[f"size-off:{p}"] = ["--goal", "size", f"--no-opt={p}"]
    for x in EXPERIMENTAL:
        c[f"x:{x}"] = ["--experimental", x]
        c[f"size-x:{x}"] = ["--goal", "size", "--experimental", x]
    c["x:all"] = ["--experimental", "all"]
    c["size-x:all"] = ["--goal", "size", "--experimental", "all"]
    return c


def extra_configs(spec: list[str]) -> dict[str, list[str]]:
    """`name=flag flag ...` from the command line (prototype modes)."""
    out = {}
    for s in spec:
        name, _, flags = s.partition("=")
        out[name] = flags.split()
    return out


def workload_files() -> dict[str, Path]:
    """The 23 hand-written workloads (ours, not licensed), as .ovr."""
    src = BENCH_HOME / "p3" / "gen" / "src"
    out = {}
    for d in sorted(src.iterdir()):
        if d.is_dir() and d.name != "empty" and (d / "main.ovr").exists():
            out[d.name] = d / "main.ovr"
    return out


def corpus_files() -> dict[str, Path]:
    """The corpus main files, selected as the benchmark harness does (its
    pre-registered exclusions and de-duplication). Names are opaque."""
    sys.path.insert(0, str(BENCH_HOME))
    os.environ.setdefault("OVERRUST_BENCH_HOME", str(BENCH_HOME))
    sys.dont_write_bytecode = True
    import opy_corpus  # noqa: PLC0415

    root = BENCH_HOME / "competitors" / "opy-corpus"
    out, seen = {}, set()
    for proj in sorted(p for p in root.iterdir() if p.is_dir() and p.name != "Zezombye__overpy"):
        for f in opy_corpus.main_files(proj):
            if ".__p3" in f.name:
                continue
            digest = hashlib.sha256(f.read_bytes()).hexdigest()
            if digest in seen:
                continue
            seen.add(digest)
            rel = f.relative_to(root).as_posix()
            out["c" + hashlib.sha1(rel.encode()).hexdigest()[:8]] = f
    return out


def example_files(d: Path) -> dict[str, Path]:
    return {p.stem: p for p in sorted(d.glob("*.ovr"))}


def run(exe: str, cmd: str, f: Path, flags: list[str], tail: list[str] | None = None):
    argv = [exe, cmd, str(f), *flags, *(tail or [])]
    try:
        r = subprocess.run(argv, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=600, cwd=f.parent)
    except subprocess.TimeoutExpired:
        return None, "timeout"
    return r, None


GVARS: dict = {}


def elements(exe: str, f: Path, flags: list[str]):
    r, err = run(exe, "stats", f, ["-q", *flags])
    if r is None or r.returncode != 0:
        return None
    m = re.search(r"^elements\s+(\d+)", r.stdout, re.M)
    g = re.search(r"^global vars\s+(\d+)", r.stdout, re.M)
    GVARS[(str(f), tuple(flags))] = int(g.group(1)) if g else None
    return int(m.group(1)) if m else None


def work(exe: str, f: Path, flags: list[str]):
    """Work per second, summed over scenarios, from `cost --json` under the
    on-change-strict model: actions, values and condition values (the last
    two at the goal weight 0.25), and the subroutine calls."""
    # `--seconds 10` pinned: the length these figures were measured at.
    # `cost`'s default became 60 s (flagship friction T1); without it the
    # work per second would change silently against earlier results.
    r, err = run(exe, "cost", f, ["-q", *flags], ["--json", "--seconds", "10"])
    if r is None or r.returncode != 0:
        return None
    try:
        j = json.loads(r.stdout)
    except json.JSONDecodeError:
        return None
    try:
        clipped = clipping.json_clips(j)
    except clipping.OldBuild:
        raise clipping.refuse_old(exe) from None
    a = v = cv = cc = calls = 0.0
    for s in j["scenarios"]:
        if s.get("per_second") is None:
            # No tick ran in this scenario (a cap cut it at once).
            clipped = [*clipped, s.get("name", "")]
            continue
        w = s["per_second"]["on-change-strict"]
        a += w["action"]
        v += w["value"]
        cv += w["condition_value"]
        cc += w["condition_check"]
        calls += w["call_subroutine"]
    return {
        "action": a, "value": v, "cond_value": cv, "cond_check": cc, "calls": calls,
        "units": a + 0.25 * (v + cv),
        # Scenarios a simulator cap cut short: their figures are the cap's,
        # and the aggregators leave the program out (`bench/clipping.py`).
        "clipped": clipped,
    }


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--overrust", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--sets", default="workloads,corpus")
    ap.add_argument("--examples-dir", default=str(ROOT / "bench" / "size-examples"))
    ap.add_argument("--configs", default="noopt,default,size")
    ap.add_argument("--extra", action="append", default=[], help="name=flags")
    ap.add_argument("--work", action="store_true", help="also run cost --json")
    ap.add_argument("--no-elements", action="store_true")
    ap.add_argument("-j", type=int, default=6)
    a = ap.parse_args()

    table = {**configs(), **extra_configs(a.extra)}
    names = [n for n in a.configs.split(",") if n] + [e.partition("=")[0] for e in a.extra]
    progs: dict[str, tuple[str, Path]] = {}
    for s in a.sets.split(","):
        files = {"workloads": workload_files, "corpus": corpus_files,
                 "examples": lambda: example_files(Path(a.examples_dir))}[s]()
        for k, f in files.items():
            progs[k] = (s, f)

    jobs = [(k, n) for k in progs for n in dict.fromkeys(names)]
    result: dict = {}

    def one(job):
        k, n = job
        _, f = progs[k]
        e = None if a.no_elements else elements(a.overrust, f, table[n])
        w = work(a.overrust, f, table[n]) if a.work else None
        return k, n, e, w, GVARS.get((str(f), tuple(table[n])))

    with ThreadPoolExecutor(a.j) as ex:
        for k, n, e, w, g in ex.map(one, jobs):
            d = result.setdefault(k, {"set": progs[k][0]})
            d[n] = {"elements": e, "work": w, "gvars": g}
    Path(a.out).write_text(json.dumps(result, indent=1), encoding="utf-8")
    print(f"{len(progs)} programs x {len(set(names))} configs -> {a.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
