#!/usr/bin/env python3
"""Aggregates of a measure.py result file: totals per configuration, per
set, against the default and the unoptimised build. Prints only sums and
counts, never a corpus program's own numbers.

  python aggregate.py RESULT.json [--base default] [--sets workloads,corpus]
                      [--configs a,b] [--work]
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import clipping  # noqa: E402


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("result")
    ap.add_argument("--base", default="default")
    ap.add_argument("--sets", default="workloads,corpus")
    ap.add_argument("--configs", default="")
    ap.add_argument("--work", action="store_true")
    a = ap.parse_args()
    d = json.load(open(a.result, encoding="utf-8"))
    names = [n for n in a.configs.split(",") if n]
    if not names:
        names = list(next(iter(d.values())).keys())
        names.remove("set")
    for s in a.sets.split(","):
        progs = {k: v for k, v in d.items() if v["set"] == s}
        # Programs every compared configuration compiled.
        ok = [k for k, v in progs.items()
              if all(v.get(n, {}).get("elements") is not None for n in {a.base, *names} if n in v)]
        print(f"\n## {s}: {len(progs)} programs, {len(ok)} compile in every configuration")
        # Work sums leave out a program whose work a simulator cap clipped
        # in any configuration (`bench/clipping.py`): the figure is the cap's.
        okw = [k for k in ok if not any(clipping.work_clipped(v.get("work")) for v in progs[k].values()
                                         if isinstance(v, dict))] if a.work else ok
        if a.work and len(okw) != len(ok):
            print(f"work: {len(ok) - len(okw)} programs left out, clipped by a simulator cap")
        tot = lambda n, key=lambda x: x["elements"], ks=None: sum(key(progs[k][n]) for k in (ok if ks is None else ks))  # noqa: E731
        base = tot(a.base)
        noopt = tot("noopt") if "noopt" in names and "noopt" in progs[ok[0]] else 0
        print(f"{'config':<22}{'elements':>9}{'vs ' + a.base:>9}{'vs noopt':>9}{'changed':>8}{'smaller':>8}{'larger':>7}", end="")
        print(f"{'work/s':>11}{'vs base':>9}" if a.work else "")
        wb = tot(a.base, lambda x: x["work"]["units"], okw) if a.work else 0
        for n in names:
            if n not in progs[ok[0]]:
                continue
            t = tot(n)
            ch = sum(progs[k][n]["elements"] != progs[k][a.base]["elements"] for k in ok)
            sm = sum(progs[k][n]["elements"] < progs[k][a.base]["elements"] for k in ok)
            lg = sum(progs[k][n]["elements"] > progs[k][a.base]["elements"] for k in ok)
            line = f"{n:<22}{t:>9}{t - base:>+9}{(t - noopt) if noopt else 0:>+9}{ch:>8}{sm:>8}{lg:>7}"
            if a.work and progs[ok[0]][n]["work"]:
                w = tot(n, lambda x: x["work"]["units"], okw)
                line += f"{w:>11.1f}{100 * (w - wb) / wb if wb else 0:>+8.2f}%"
            print(line)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
