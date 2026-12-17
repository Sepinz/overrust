#!/usr/bin/env python3
"""Aggregates of `outline_step1.py`'s output: sums, counts and the largest
figure of a distribution. Prints nothing per corpus program."""
from __future__ import annotations

import json
import sys
from pathlib import Path
from statistics import median

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import clipping  # noqa: E402

d = json.load(open(sys.argv[1], encoding="utf-8"))
SETS = ["workloads", "corpus", "examples", "size-examples"]


def ok(v):
    """Measured by both builds, in everything the sums use: the sums over
    base and new then cover the same programs."""
    return all(v[b][k] is not None for b in ("base", "new")
               for k in ("size_elements", "default_elements", "size_work")) and not any(
        clipping.work_clipped(v[b]["size_work"]) for b in ("base", "new"))


for s in SETS:
    rows = {k: v for k, v in d.items() if v["set"] == s}
    good = {k: v for k, v in rows.items() if ok(v)}
    comp = {k: v for k, v in rows.items() if v["base"]["default_hash"] is not None}
    same_def = sum(v["base"]["default_hash"] == v["new"]["default_hash"] for v in comp.values())
    same_size = sum(v["base"]["size_hash"] == v["new"]["size_hash"] for v in good.values())
    failed_new_only = [k for k, v in rows.items()
                       if (v["base"]["default_hash"] is None) != (v["new"]["default_hash"] is None)]
    left = sum(1 for v in rows.values() if any(
        clipping.work_clipped(v[b]["size_work"]) for b in ("base", "new")))
    print(f"== {s}: {len(rows)} programs, {len(good)} measured by both builds in everything"
          + (f"; {left} left out: a simulator cap clipped their work" if left else ""))
    print(f"   default goal: {same_def}/{len(comp)} compile to identical text (SHA-256), "
          f"{len(failed_new_only)} differ in whether they compile")
    if not good:
        continue
    de = sum(v["base"]["default_elements"] for v in good.values())
    b = sum(v["base"]["size_elements"] for v in good.values())
    n = sum(v["new"]["size_elements"] for v in good.values())
    print(f"   elements: default {de}, size before {b}, size now {n}: "
          f"{n - b:+d} vs before ({100 * (n - b) / b:+.2f}%), {100 * (n - de) / de:+.2f}% vs default")
    changed = [k for k, v in good.items() if v["new"]["size_elements"] != v["base"]["size_elements"]]
    larger_than_default = [k for k, v in good.items()
                           if v["new"]["size_elements"] > (v["base"]["default_elements"] or 10**9)]
    larger_than_before = [k for k, v in good.items() if v["new"]["size_elements"] > v["base"]["size_elements"]]
    print(f"   programs smaller: {len(changed)}; larger than default goal: {len(larger_than_default)}; "
          f"larger than before: {len(larger_than_before)}")
    wb = sum(v["base"]["size_work"]["units"] for v in good.values())
    wn = sum(v["new"]["size_work"]["units"] for v in good.values())
    cb = sum(v["base"]["size_work"]["calls"] for v in good.values())
    cn = sum(v["new"]["size_work"]["calls"] for v in good.values())
    print(f"   work units/s (sum over scenarios): {wb:.0f} -> {wn:.0f} ({100 * (wn - wb) / wb:+.3f}%); "
          f"Call Subroutine/s {cb:.0f} -> {cn:.0f}")
    inc = []
    for v in good.values():
        x, y = v["base"]["size_work"], v["new"]["size_work"]
        if x["units"] > 0:
            inc.append(100 * (y["units"] - x["units"]) / x["units"])
    if inc:
        print(f"   per-program work change: largest {max(inc):+.2f}%, median {median(inc):+.3f}%, "
              f"over +5%: {sum(i > 5 for i in inc)}")
    if all(v[b].get("size_seconds") is not None for v in good.values() for b in ("base", "new")):
        tb = sum(v["base"]["size_seconds"] for v in good.values())
        tn = sum(v["new"]["size_seconds"] for v in good.values())
        db = sum(v["base"]["default_seconds"] for v in good.values())
        dn = sum(v["new"]["default_seconds"] for v in good.values())
        print(f"   compile time (best of N, summed): size {tb:.3f}s -> {tn:.3f}s ({100 * (tn - tb) / tb:+.1f}%); "
              f"default {db:.3f}s -> {dn:.3f}s ({100 * (dn - db) / db:+.1f}%)")
