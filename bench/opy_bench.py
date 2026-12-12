#!/usr/bin/env python3
"""OverRust against OverPy on the real-world corpus: compilation speed, peak
memory, generated elements and simulated execution cost.

  python bench/opy_corpus.py          # fetch the corpus once
  python bench/opy_diff.py            # W1 (OverPy's output) and W3 for each program
  python bench/opy_bench.py [--runs N] [--seconds S] [--only SUBSTR]

The programs are those of bench/out/opy_diff.json that both compilers
compile (OverPy's W1 and OverRust's W3 exist). For each:

  wall      `node overpy/cli.js compile -i FILE` against `overrust compile
            FILE -q`, each a separate process writing to a discarded
            stdout: one warm-up, then N timed runs (best and median).
            OverPy's time includes starting Node, OverRust's starting
            the executable: what a user waits for.
  memory    the peak memory of each process tree in one run (Windows job
            object: peak committed memory), as bench/run.py measures it.
  elements  `overrust stats --no-opt` of W1 and of W3: the Workshop
            editor's count. W3x is W3 with the experimental flags
            (`--experimental all`), shown apart: they stay off by default.
  work      `overrust cost --no-opt --scenario full --seconds S` of W1 and
            of W3: simulated actions per second and values evaluated per
            second (in actions and in rule conditions) in a 12-player game.

Results: bench/out/opy_bench.json, and a summary printed as Markdown (the
v0.6 qualification report quotes it). Windows only (job objects).

Environment (optional): OVERRUST_EXE, the compiler to measure;
OVERRUST_BENCH_HOME, the bench folder holding competitors/ (another
checkout's); OVERRUST_BENCH_OUT, where results go instead of bench/out.
"""
from __future__ import annotations

import json
import os
import math
import re
import statistics
import subprocess
import sys
import time
from pathlib import Path

BENCH = Path(__file__).resolve().parent
ROOT = BENCH.parent
EXE = Path(os.environ.get("OVERRUST_EXE", ROOT / "target" / "release" / ("overrust.exe" if sys.platform == "win32" else "overrust")))
HOME = Path(os.environ.get("OVERRUST_BENCH_HOME", BENCH))
OUTROOT = Path(os.environ.get("OVERRUST_BENCH_OUT", BENCH / "out"))
OVERPY = HOME / "competitors" / "overpy" / "node_modules" / "overpy"
CORPUS = HOME / "competitors" / "opy-corpus"

sys.path.insert(0, str(BENCH))
import clipping  # noqa: E402
from run import run_with_memory  # noqa: E402  (Windows job objects)


def sh(args: list[str], timeout: int = 900) -> subprocess.CompletedProcess:
    return subprocess.run(args, capture_output=True, text=True, encoding="utf-8",
                          errors="replace", timeout=timeout)


def wall(cmd: list[str], runs: int) -> tuple[float, float]:
    """Best and median milliseconds of `runs` runs, after one warm-up."""
    subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    times = []
    for _ in range(runs):
        t = time.perf_counter_ns()
        subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        times.append((time.perf_counter_ns() - t) / 1e6)
    return min(times), statistics.median(times)


def elements(ow: Path, *flags: str) -> int | None:
    r = sh([str(EXE), "stats", str(ow), "-q", "--no-opt", *flags])
    m = re.search(r"^elements\s+(\d+)", r.stdout, re.M)
    return int(m.group(1)) if m else None


def work(ow: Path, seconds: float) -> dict | None:
    r = sh([str(EXE), "cost", str(ow), "-q", "--no-opt", "--scenario", "full",
            "--seconds", str(seconds), "--color", "never"])
    if r.returncode != 0:
        return None
    try:
        # The figures of a run a simulator cap cut short are the cap's
        # (`clipping.py`): the row is marked and left out of the sums.
        clipped = bool(clipping.text_clips(r.stdout))
    except clipping.OldBuild:
        raise clipping.refuse_old(str(EXE)) from None
    got = {"clipped": clipped}
    for key, label in [("actions", "actions"), ("action_values", "values in actions"),
                       ("checks", "rule condition checks"),
                       ("condition_values", "values in conditions")]:
        # Since v0.9 the condition rows have one line per model below the
        # label; "every tick" is the model this comparison uses.
        m = re.search(rf"^\s*{re.escape(label)}[ \t]+([\d.]+)", r.stdout, re.M) or re.search(
            rf"^\s*{re.escape(label)}[ \t]*\n\s*every tick \*?[ \t]+([\d.]+)", r.stdout, re.M)
        if not m:
            return None
        got[key] = float(m.group(1))
    return got


def geomean(xs: list[float]) -> float:
    xs = [x for x in xs if x > 0]
    return math.exp(sum(math.log(x) for x in xs) / len(xs)) if xs else float("nan")


def main() -> int:
    argv = sys.argv[1:]
    runs = int(argv[argv.index("--runs") + 1]) if "--runs" in argv else 3
    seconds = float(argv[argv.index("--seconds") + 1]) if "--seconds" in argv else 60
    only = argv[argv.index("--only") + 1] if "--only" in argv else None
    diff = json.loads((OUTROOT / "opy_diff.json").read_text(encoding="utf-8"))
    progs = [r for r in diff if r.get("opy_ok") and isinstance(r.get("w3"), int)
             and (not only or only in r["file"])]
    node = sh(["node", "--version"]).stdout.strip()
    opy_ver = json.loads((OVERPY / "package.json").read_text(encoding="utf-8"))["version"]
    ours_ver = sh([str(EXE), "--version"]).stdout.strip()
    rows = []
    for k, r in enumerate(progs):
        src = CORPUS / r["file"]
        w1 = ROOT / r["w1"]
        w3 = w1.with_suffix(".w3.ow")
        print(f"[{k + 1}/{len(progs)}] {r['file']}", file=sys.stderr)
        opy_cmd = ["node", str(OVERPY / "cli.js"), "compile", "-i", str(src)]
        our_cmd = [str(EXE), "compile", str(src), "-q"]
        row = {"file": r["file"]}
        row["opy_ms"] = wall(opy_cmd, runs)
        row["our_ms"] = wall(our_cmd, runs)
        _, _, row["opy_mem"] = run_with_memory(opy_cmd, ROOT)
        _, _, row["our_mem"] = run_with_memory(our_cmd, ROOT)
        row["opy_el"] = elements(w1)
        row["our_el"] = elements(w3)
        w3x = w1.with_suffix(".w3x.ow")
        x = sh([str(EXE), "compile", str(src), "-q", "--experimental", "all", "-o", str(w3x)])
        row["our_el_x"] = elements(w3x) if x.returncode == 0 else None
        row["opy_work"] = work(w1, seconds)
        row["our_work"] = work(w3, seconds)
        rows.append(row)
    out = OUTROOT / "opy_bench.json"
    out.write_text(json.dumps({"overpy": opy_ver, "node": node, "overrust": ours_ver,
                               "runs": runs, "seconds": seconds, "rows": rows}, indent=1),
                   encoding="utf-8")
    report(rows, opy_ver, node, ours_ver, runs, seconds)
    return 0


def report(rows, opy_ver, node, ours_ver, runs, seconds) -> None:
    print(f"\n{len(rows)} programs; OverPy {opy_ver} on Node {node}; {ours_ver}; "
          f"best of {runs} runs; {seconds:g} s simulated per program\n")
    print("| Measure | OverPy | OverRust | OverRust / OverPy |\n|---|---|---|---|")
    ms_o = [r["opy_ms"][0] for r in rows]
    ms_r = [r["our_ms"][0] for r in rows]
    print(f"| Compile time, all programs (best runs summed) | {sum(ms_o) / 1000:.1f} s | "
          f"{sum(ms_r) / 1000:.2f} s | {sum(ms_r) / sum(ms_o):.3f} |")
    print(f"| Compile time per program (geometric mean of ratios) | | | "
          f"{geomean([b / a for a, b in zip(ms_o, ms_r)]):.3f} |")
    mem_o = [r["opy_mem"] for r in rows]
    mem_r = [r["our_mem"] for r in rows]
    print(f"| Peak memory, the highest of any program | {max(mem_o) / 2**20:.0f} MB | "
          f"{max(mem_r) / 2**20:.0f} MB | {max(mem_r) / max(mem_o):.3f} |")
    print(f"| Peak memory per program (geometric mean of ratios) | | | "
          f"{geomean([b / a for a, b in zip(mem_o, mem_r)]):.3f} |")
    el = [r for r in rows if r["opy_el"] is not None and r["our_el"] is not None]
    eo, er = sum(r["opy_el"] for r in el), sum(r["our_el"] for r in el)
    print(f"| Elements, all programs | {eo:,} | {er:,} | {er / eo:.4f} |")
    smaller = sum(r["our_el"] < r["opy_el"] for r in el)
    larger = sum(r["our_el"] > r["opy_el"] for r in el)
    print(f"| Programs with fewer / more elements than OverPy | | {smaller} / {larger} | |")
    elx = [r for r in el if r.get("our_el_x") is not None]
    ex = sum(r["our_el_x"] for r in elx)
    print(f"| Elements with the experimental flags (off by default) | {sum(r['opy_el'] for r in elx):,} "
          f"| {ex:,} | {ex / sum(r['opy_el'] for r in elx):.4f} |")
    both = [r for r in rows if r["opy_work"] and r["our_work"]]
    wk = [r for r in both if not r["opy_work"]["clipped"] and not r["our_work"]["clipped"]]
    for key, label in [("actions", "Simulated actions per second, summed"),
                       ("action_values", "Values in actions per second, summed"),
                       ("condition_values", "Values in rule conditions per second, summed")]:
        a = sum(r["opy_work"][key] for r in wk)
        b = sum(r["our_work"][key] for r in wk)
        print(f"| {label} | {a:,.0f} | {b:,.0f} | {b / a:.4f} |" if a else f"| {label} | 0 | {b:,.0f} | |")
    print(f"\n({len(wk)} programs simulated; work is in the `full` scenario: 12 players; "
          f"{len(both) - len(wk)} more left out: a simulator cap clipped a run, so its work is the cap's.)")


if __name__ == "__main__":
    sys.exit(main())
