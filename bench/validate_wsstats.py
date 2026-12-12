#!/usr/bin/env python3
"""Check bench/wsstats.py against `overrust stats` on OverRust's own outputs.

  python bench/validate_wsstats.py [--overrust PATH] [--experimental LIST]

Compiles every crates/overrust-compiler/tests/cases/*.ovr that compiles, every generated
workload in bench/gen and bench/modes/koth/koth.ovr, then compares the element / rule /
condition / action totals (disabled items included, as `overrust stats` counts them). It also runs
`overrust stats` on each compiled .ow, which reports the text as written, and expects the same figures.
Exits 1 on any mismatch.
"""
from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tempfile
from pathlib import Path

import wsstats

BENCH = Path(__file__).resolve().parent
ROOT = BENCH.parent


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--overrust", default=str(ROOT / "target" / "release" / "overrust.exe"))
    ap.add_argument("--experimental", default="")
    args = ap.parse_args()
    args.overrust = str(Path(args.overrust).resolve())
    extra = ["--experimental", args.experimental] if args.experimental else []
    files = sorted((ROOT / "crates" / "overrust-compiler" / "tests" / "cases").glob("*.ovr"))
    files = [f for f in files if ".err." not in f.name]
    files += sorted(BENCH.glob("gen/*/main.ovr")) + [BENCH / "modes" / "koth" / "koth.ovr"]
    bad = 0
    with tempfile.TemporaryDirectory() as td:
        out = Path(td) / "out.ow"
        for f in files:
            c = subprocess.run([args.overrust, "compile", str(f), "-o", str(out), "-q", *extra],
                               capture_output=True, text=True)
            if c.returncode != 0:
                print(f"skip  {f.relative_to(ROOT)} (does not compile)")
                continue
            s = subprocess.run([args.overrust, "stats", str(f), "-q", *extra],
                               capture_output=True, text=True).stdout
            theirs = {k: int(re.search(rf"^{k}\s+(\d+)", s, re.M).group(1))
                      for k in ("elements", "rules", "conditions", "actions")}
            st = wsstats.analyse_file(out)
            # `overrust stats` on the compiled text itself counts it as written
            # (no recompiling): it must give the .ovr's own figures, and wsstats'.
            w = subprocess.run([args.overrust, "stats", str(out), "-q"],
                               capture_output=True, text=True).stdout
            written = {k: int(re.search(rf"^{k}\s+(\d+)", w, re.M).group(1))
                       for k in ("elements", "rules", "conditions", "actions")}
            if "mode        as written" not in w or written != theirs:
                bad += 1
                print(f"BAD   {f.relative_to(ROOT)}  stats on its .ow ({written}) differs from stats on the source ({theirs})")
            # `overrust stats` counts disabled rules, conditions and actions in
            # its totals; wsstats keeps them apart, so compare its all_* totals.
            ours = {"elements": st.elements, "rules": st.all_rules,
                    "conditions": st.all_conditions, "actions": st.all_actions}
            ok = ours == theirs
            bad += not ok
            print(f"{'ok ' if ok else 'BAD'}   {f.relative_to(ROOT)}  stats={theirs}  wsstats={ours}")
    print("all match" if not bad else f"{bad} mismatches")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
