#!/usr/bin/env python3
"""Tallies OverRust's diagnostics on the OverPy corpus, most frequent first.

  python bench/opy_errors.py [--only SUBSTR] [--show N]

For each main file OverPy itself compiles (bench/out/opy_diff.json, written
by bench/opy_diff.py), runs `overrust check file.opy` and groups the error
messages (numbers and quoted names abstracted), with one example location
each. The list of what the OverPy front end still lacks, by real-world
frequency.
"""
from __future__ import annotations

import collections
import json
import re
import subprocess
import sys
from pathlib import Path

BENCH = Path(__file__).resolve().parent
ROOT = BENCH.parent
EXE = ROOT / "target" / "release" / ("overrust.exe" if sys.platform == "win32" else "overrust")
CORPUS = BENCH / "competitors" / "opy-corpus"


def main() -> int:
    argv = sys.argv[1:]
    only = argv[argv.index("--only") + 1] if "--only" in argv else None
    show = int(argv[argv.index("--show") + 1]) if "--show" in argv else 40
    rows = json.loads((BENCH / "out" / "opy_diff.json").read_text(encoding="utf-8"))
    groups: dict[str, list[str]] = collections.defaultdict(list)
    files_ok = 0
    files = 0
    for row in rows:
        if not row.get("opy_ok") or (only and only not in row["file"]):
            continue
        files += 1
        f = CORPUS / row["file"]
        r = subprocess.run(
            [str(EXE), "check", str(f), "--color", "never"],
            capture_output=True, text=True, encoding="utf-8", errors="replace",
        )
        lines = r.stderr.splitlines()
        errs = 0
        for i, l in enumerate(lines):
            if not l.startswith("error"):
                continue
            errs += 1
            where = next((x.strip() for x in lines[i + 1:i + 3] if "-->" in x), "")
            key = re.sub(r"`[^`]*`", "`_`", l)
            key = re.sub(r"\d+", "N", key)
            groups[key].append(f"{l}  {where}")
        files_ok += errs == 0
    print(f"{files_ok}/{files} files without errors\n")
    for key, xs in sorted(groups.items(), key=lambda kv: -len(kv[1]))[:show]:
        print(f"{len(xs):6}  {key}\n        e.g. {xs[0][:200]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
