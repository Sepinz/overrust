#!/usr/bin/env python3
"""Markdown tables of the size study from measure.py results (sums only).

  python tables.py RESULT.json [--set workloads|corpus|examples] [--work]
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import clipping  # noqa: E402

PASSES = ["fold", "long-strings", "inline-locals", "living-players", "loop-builtins", "hoist"]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("result")
    ap.add_argument("--set", default="corpus")
    ap.add_argument("--exclude", default="", help="program name prefixes to leave out, comma-separated")
    a = ap.parse_args()
    d = json.load(open(a.result, encoding="utf-8"))
    skip = tuple(x for x in a.exclude.split(",") if x)
    progs = {k: v for k, v in d.items() if v["set"] == a.set and not (skip and k.startswith(skip))}

    left: set[str] = set()

    def ok(names):
        """Programs compiled in all of `names`, and whose work no simulator
        cap clipped in any of them (`bench/clipping.py`: a clipped run's
        figure is the cap's, so the program is left out of every sum)."""
        out = []
        for k, v in progs.items():
            if not all(v.get(n, {}).get("elements") is not None for n in names):
                continue
            if any(clipping.work_clipped(v[n].get("work")) for n in names):
                left.add(k)
                continue
            out.append(k)
        return out

    def el(ks, n):
        return sum(progs[k][n]["elements"] for k in ks)

    def wk(ks, n):
        return sum(progs[k][n]["work"]["units"] for k in ks)

    def calls(ks, n):
        return sum(progs[k][n]["work"]["calls"] for k in ks)

    # Per default pass: on programs that compile in all of these.
    names = ["noopt", "default", "size"] + [f"{p}:{q}" for q in PASSES for p in ("off", "only")]
    ks = ok(names)
    print(f"### Per default pass, {a.set} ({len(ks)} programs that compile in every configuration)\n")
    print(f"unoptimised {el(ks, 'noopt')}, default {el(ks, 'default')} "
          f"({100 * (el(ks, 'noopt') - el(ks, 'default')) / el(ks, 'noopt'):.1f}% removed), "
          f"work/s unoptimised {wk(ks, 'noopt'):.0f}, default {wk(ks, 'default'):.0f}\n")
    print("| pass | alone: elements removed | alone: work/s added | taken off: elements added | taken off: work/s | programs it changes |")
    print("|---|---:|---:|---:|---:|---:|")
    for q in PASSES:
        alone = el(ks, "noopt") - el(ks, f"only:{q}")
        alone_w = wk(ks, f"only:{q}") - wk(ks, "noopt")
        off = el(ks, f"off:{q}") - el(ks, "default")
        off_w = wk(ks, f"off:{q}") - wk(ks, "default")
        ch = sum(progs[k][f"off:{q}"]["elements"] != progs[k]["default"]["elements"] for k in ks)
        print(f"| {q} | {alone} | {alone_w:+.0f} | {off} | {off_w:+.0f} | {ch} |")
    print()
    # Goals and experimental flags
    exp = [n[2:] for n in next(iter(progs.values())) if n.startswith("x:") and n != "x:all"]
    names2 = ["default", "size"] + [f"x:{x}" for x in exp] + [f"size-x:{x}" for x in exp]
    ks2 = ok(names2)
    print(f"### Goals and experimental flags, {a.set} ({len(ks2)} programs)\n")
    bd, bs = el(ks2, "default"), el(ks2, "size")
    wd, ws = wk(ks2, "default"), wk(ks2, "size")
    print(f"default {bd} elements, {wd:.0f} work/s; size {bs} ({bs - bd:+d}), work {ws - wd:+.0f} ({100 * (ws - wd) / wd:+.2f}%)\n")
    print("| flag | default goal: elements | work/s | programs | size goal: elements | work/s |")
    print("|---|---:|---:|---:|---:|---:|")
    for x in exp:
        e1, w1 = el(ks2, f"x:{x}") - bd, wk(ks2, f"x:{x}") - wd
        e2, w2 = el(ks2, f"size-x:{x}") - bs, wk(ks2, f"size-x:{x}") - ws
        ch = sum(progs[k][f"x:{x}"]["elements"] != progs[k]["default"]["elements"] for k in ks2)
        print(f"| {x} | {e1:+d} | {w1:+.0f} | {ch} | {e2:+d} | {w2:+.0f} |")
    # Combinations
    combos = [n for n in next(iter(progs.values())) if n[:2] in ("S1", "S2", "S3", "B1", "B2")]
    ks3 = ok(["default", *combos])
    print(f"\n### Combinations, {a.set} ({len(ks3)} programs)\n")
    b3 = el(ks3, "default")
    w3 = wk(ks3, "default")
    print("| configuration | elements | vs default | work/s vs default | Call Subroutine/s added | programs smaller |")
    print("|---|---:|---:|---:|---:|---:|")
    for n in ["default", *combos]:
        e = el(ks3, n)
        sm = sum(progs[k][n]["elements"] < progs[k]["default"]["elements"] for k in ks3)
        print(f"| {n} | {e} | {100 * (e - b3) / b3:+.2f}% | {100 * (wk(ks3, n) - w3) / w3:+.2f}% | {calls(ks3, n) - calls(ks3, 'default'):+.0f} | {sm} |")
    if left:
        print(f"\n{len(left)} programs are left out of every sum above: a simulator cap clipped their work "
              "in a compared configuration (`bench/clipping.py`).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
