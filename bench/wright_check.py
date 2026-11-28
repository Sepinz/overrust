"""Checks that `overrust --portable` output is read by WrightKit.

Compiles every golden test program and benchmark program with `--portable`
and runs `wright check` on the result. Default output is not checked: it
uses forms the game reads but WrightKit does not (`If` blocks closing a rule
without `End`, verified in game as check A7; `^=`, verified as check E3).

Usage:
  python bench/wright_check.py [--overrust PATH] [--wright PATH]
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

BENCH = Path(__file__).resolve().parent
ROOT = BENCH.parent
WRIGHT = BENCH / "competitors" / "wright" / "wright-0.50.0-x86_64-pc-windows-msvc" / "wright.exe"


def programs() -> list[Path]:
    cases = sorted((ROOT / "crates" / "overrust-compiler" / "tests" / "cases").glob("*.ovr"))
    cases = [f for f in cases if ".err." not in f.name]
    extra = sorted(BENCH.glob("gen/*/main.ovr")) + sorted(BENCH.glob("modes/*/*.ovr"))
    verify = sorted((ROOT / "verify").glob("*.ovr"))
    return cases + extra + verify


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--overrust", default=str(ROOT / "target" / "release" / "overrust.exe"))
    ap.add_argument("--wright", default=str(WRIGHT))
    args = ap.parse_args()
    if not Path(args.wright).exists():
        print(f"wright not found at {args.wright}; see bench/README.md", file=sys.stderr)
        return 2
    bad = 0
    checked = 0
    with tempfile.TemporaryDirectory() as tmp:
        for src in programs():
            out = Path(tmp) / (src.stem + ".ow")
            c = subprocess.run(
                [args.overrust, "compile", "--portable", "-q", str(src), "-o", str(out)],
                capture_output=True,
                text=True,
            )
            if c.returncode != 0:
                # Programs that do not compile (by design) are not checked.
                continue
            checked += 1
            w = subprocess.run([args.wright, "check", str(out)], capture_output=True, text=True)
            first = (w.stdout or w.stderr).splitlines()[:3]
            if w.returncode != 0 or not first or not first[0].startswith("PASS"):
                bad += 1
                print(f"FAIL  {src.relative_to(ROOT)}")
                for line in first:
                    print(f"      {line}")
    print(f"{checked - bad} of {checked} programs pass `wright check`")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
