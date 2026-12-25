#!/usr/bin/env python3
"""P1b step 1: `--goal size` runs `outline`. Compares two builds.

  PYTHONDONTWRITEBYTECODE=1 python outline_step1.py --base BASE.exe --new NEW.exe
        --out FILE.json [--timing N]

For every program of the 23 workloads, `examples/`, `bench/size-examples/`
and the licensed corpus it measures, with each build:

* the default goal: only a SHA-256 of the compiled text (computed here and
  never printed), to count how many programs compile identically;
* `--goal size`: elements (`overrust stats`), simulated work
  (`overrust cost --json`, on-change-strict, units = action + 0.25 x
  (value + condition value), summed over the scenarios), `Call
  Subroutine` per second, and the compile time (`overrust compile`, best of N).

The corpus is a black box: files are passed to the tool by path; the
compiled text is hashed in memory and dropped; nothing but counts, hashes
and times is written, and the output file keeps no program text. The list
comes from `workloads3.py` of the bench worktree (imported, read only; it is
not asked to write variants).
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

BENCH_P3 = Path(os.environ.get("BENCH_P3", "C:/Projects/OverRust-bench/bench/p3"))
ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(ROOT / "bench"))
import clipping  # noqa: E402


def programs() -> dict[str, tuple[str, Path]]:
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(BENCH_P3))
    import workloads3  # noqa: PLC0415

    out: dict[str, tuple[str, Path]] = {}
    for w in workloads3.hand_written():
        if "ovr" in w.files:
            out[w.name] = ("workloads", w.files["ovr"])
    for w in workloads3.corpus():
        out[w.name] = ("corpus", w.files["opy"])
    for p in sorted((ROOT / "examples").rglob("main.ovr")) + sorted((ROOT / "examples").glob("*.ovr")):
        out["ex:" + p.relative_to(ROOT / "examples").as_posix()] = ("examples", p)
    for p in sorted((ROOT / "bench" / "size-examples").glob("*.ovr")):
        out["dev:" + p.stem] = ("size-examples", p)
    return out


def run(exe: str, cmd: str, f: Path, flags: list[str], tail: list[str] | None = None):
    argv = [exe, cmd, str(f), *flags, *(tail or [])]
    return subprocess.run(argv, capture_output=True, cwd=f.parent, timeout=900)


def digest(exe: str, f: Path, flags: list[str]):
    r = run(exe, "compile", f, ["-q", *flags])
    return hashlib.sha256(r.stdout).hexdigest() if r.returncode == 0 else None


def elements(exe: str, f: Path, flags: list[str]):
    r = run(exe, "stats", f, ["-q", *flags])
    if r.returncode != 0:
        return None
    m = re.search(rb"^elements\s+(\d+)", r.stdout, re.M)
    return int(m.group(1)) if m else None


def work(exe: str, f: Path, flags: list[str]):
    # `--seconds 10` pinned: the length these figures were measured at.
    # `cost`'s default became 60 s (flagship friction T1); without it the
    # work per second would change silently against earlier results.
    r = run(exe, "cost", f, ["-q", *flags], ["--json", "--seconds", "10"])
    if r.returncode != 0:
        return None
    try:
        j = json.loads(r.stdout)
    except json.JSONDecodeError:
        return None
    try:
        clipped = clipping.json_clips(j)
    except clipping.OldBuild:
        raise clipping.refuse_old(exe) from None
    a = v = cv = calls = 0.0
    for s in j["scenarios"]:
        if s.get("per_second") is None:
            # No tick ran in this scenario (a cap cut it at once): no figure,
            # and the program counts as clipped.
            clipped = [*clipped, s.get("name", "")]
            continue
        w = s["per_second"]["on-change-strict"]
        a += w["action"]
        v += w["value"]
        cv += w["condition_value"]
        calls += w["call_subroutine"]
    return {"units": a + 0.25 * (v + cv), "calls": calls, "clipped": clipped}


def best_time(exe: str, f: Path, flags: list[str], n: int):
    best = None
    for _ in range(n):
        t = time.perf_counter()
        r = run(exe, "compile", f, ["-q", *flags])
        dt = time.perf_counter() - t
        if r.returncode != 0:
            return None
        best = dt if best is None else min(best, dt)
    return best


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", required=True)
    ap.add_argument("--new", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--timing", type=int, default=0, help="runs per program for compile time (0: skip)")
    ap.add_argument("-j", type=int, default=6)
    a = ap.parse_args()
    progs = programs()
    size = ["--goal", "size"]

    def one(k):
        _, f = progs[k]
        d = {"set": progs[k][0]}
        for tag, exe in (("base", a.base), ("new", a.new)):
            d[tag] = {
                "default_hash": digest(exe, f, []),
                "size_hash": digest(exe, f, size),
                "size_elements": elements(exe, f, size),
                "size_work": work(exe, f, size),
                "default_elements": elements(exe, f, []),
            }
        return k, d

    with ThreadPoolExecutor(a.j) as ex:
        result = dict(ex.map(one, progs))
    if a.timing:
        # One at a time: the machine is as quiet as it can be made.
        for k in progs:
            _, f = progs[k]
            for tag, exe in (("base", a.base), ("new", a.new)):
                result[k][tag]["size_seconds"] = best_time(exe, f, size, a.timing)
                result[k][tag]["default_seconds"] = best_time(exe, f, [], a.timing)
    Path(a.out).write_text(json.dumps(result, indent=1), encoding="utf-8")
    print(f"{len(progs)} programs -> {a.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
