#!/usr/bin/env python3
"""Reference self-noise: how much do a compiler's own variants disagree with each other?

  python bench/p3/selfnoise.py PASS_DIR [--seconds 20]

For each corpus program, runs the equivalence checks of phase_equiv (bench3.py) between
OverPy's default output and OverPy's other variants (noopt, size, size+strict), and between
OverRust's default output and its own variants (noopt, size). The outputs already exist in
PASS_DIR/outputs (verified by hash in PASS_DIR/verify.jsonl); nothing is recompiled.

A difference between two variants of one compiler means that program's observed behaviour is
sensitive to how it was compiled (timing, evaluation order, coercions), or that a variant
miscompiles. Either way, a difference of the same kind between OverRust and OverPy cannot be
read as an OverRust error without more work. Writes PASS_DIR/../selfnoise/selfnoise.jsonl.
Untimed; reads only tool reports, never the programs.
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench3 as B  # noqa: E402
import common as C  # noqa: E402
import workloads3 as W  # noqa: E402

PAIRS = [("opy", "opy-noopt"), ("opy", "opy-size"), ("opy", "opy-size-strict"),
         ("or-opy", "or-opy-noopt"), ("or-opy", "or-opy-size")]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("pass_dir", type=Path)
    ap.add_argument("--seconds", type=int, default=20)
    a = ap.parse_args()
    ok = B._expected_sha(a.pass_dir)
    out_dir = a.pass_dir.parent / "selfnoise"
    out_dir.mkdir(exist_ok=True)
    out = out_dir / "selfnoise.jsonl"
    if out.exists():
        raise SystemExit(f"{out} exists; refusing to mix runs")
    sink = C.Sink(out)
    for w in W.corpus():
        sims: dict[str, dict] = {}
        for base, var in PAIRS:
            if (base, w.name) not in ok or (var, w.name) not in ok:
                continue
            pb, pv = B.out_path(a.pass_dir, base, w.name), B.out_path(a.pass_dir, var, w.name)
            for k, p in ((base, pb), (var, pv)):
                if k not in sims:
                    sims[k] = B.simulate(p, a.seconds)
            cmp = B.compare(pb, pv, a.seconds)
            se = B.sim_equal(sims[base], sims[var])
            identical = C.sha256_file(pb) == C.sha256_file(pv)
            sink.put(wl=w.name, tier=w.tier, base=base, variant=var, identical_text=identical,
                     compare=cmp, sim=se, sim_rc=[sims[base]["rc"], sims[var]["rc"]],
                     work=[sims[base]["work"], sims[var]["work"]])
            print(f"{w.name:12} {base:8} {var:16} cmp={'same' if cmp['same'] else 'DIFF'} "
                  f"globals_differ={se['globals_differ']}", flush=True)
    sink.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
