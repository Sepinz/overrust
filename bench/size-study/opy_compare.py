#!/usr/bin/env python3
"""Aggregate comparison of OverPy's element counts (opy_counts.py) with
OverRust configurations (measure.py), on the programs both compile.
Prints sums and counts only.

  python opy_compare.py OPY.json OURS.json [--configs a,b]
"""
from __future__ import annotations

import argparse
import json


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("opy")
    ap.add_argument("ours")
    ap.add_argument("--configs", default="default,size")
    a = ap.parse_args()
    o = json.load(open(a.opy, encoding="utf-8"))
    r = json.load(open(a.ours, encoding="utf-8"))
    cfg = a.configs.split(",")
    ks = [k for k in o if k in r and r[k]["set"] == "corpus"
          and all(o[k][v] is not None for v in o[k]) and all(r[k][c]["elements"] is not None for c in cfg)]
    print(f"{len(ks)} corpus programs that OverPy (4 modes) and OverRust ({', '.join(cfg)}) all compile")
    base = sum(r[k]["default"]["elements"] for k in ks)
    for v in ("opy-noopt", "opy", "opy-size", "opy-sizestrict"):
        t = sum(o[k][v] for k in ks)
        print(f"{v:<22}{t:>9}  {100 * (t - base) / base:+.2f}% vs OverRust default")
    for c in cfg:
        t = sum(r[k][c]["elements"] for k in ks)
        print(f"{'or:' + c:<22}{t:>9}  {100 * (t - base) / base:+.2f}% vs OverRust default")
    # where each is smaller
    for v in ("opy", "opy-sizestrict"):
        for c in cfg:
            lo = sum(o[k][v] < r[k][c]["elements"] for k in ks)
            hi = sum(o[k][v] > r[k][c]["elements"] for k in ks)
            print(f"  {v} smaller than or:{c} on {lo}, larger on {hi}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
