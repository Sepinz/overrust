#!/usr/bin/env python3
"""Element counts of OverPy's own output on the corpus, for the reference
column of the size study. Black box: each project is copied to a scratch
folder, OverPy's output goes to a file that is only passed to
`overrust stats --no-opt`, and only the element count is kept. The output
is never opened, printed or diffed.

  python opy_counts.py --overrust EXE --scratch DIR --out FILE.json
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import measure  # noqa: E402

CLI = measure.BENCH_HOME / "competitors" / "overpy" / "node_modules" / "overpy" / "cli.js"
ROOT = measure.BENCH_HOME / "competitors" / "opy-corpus"
HEAD = {"opy": "", "opy-noopt": "#!disableOptimizations\n",
        "opy-size": "#!optimizeForSize\n#!optimizeForSizeAggressive\n",
        "opy-sizestrict": "#!optimizeForSize\n#!optimizeForSizeAggressive\n#!optimizeStrict\n"}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--overrust", required=True)
    ap.add_argument("--scratch", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    scratch = Path(a.scratch)
    files = measure.corpus_files()
    copied: dict[str, Path] = {}

    def project_of(f: Path) -> Path:
        return ROOT / f.relative_to(ROOT).parts[0]

    for f in files.values():
        p = project_of(f)
        if p.name not in copied:
            dst = scratch / p.name
            if not dst.exists():
                shutil.copytree(p, dst, ignore=shutil.ignore_patterns(".git", "*.md", "*.png", "*.jpg", "*.gif"))
            copied[p.name] = dst

    def one(item):
        k, f = item
        rel = f.relative_to(ROOT)
        proj = copied[rel.parts[0]]
        src = proj.joinpath(*rel.parts[1:])
        row = {}
        for v, head in HEAD.items():
            var = src.with_name(f"{src.stem}.__size_{v}{src.suffix}")
            var.write_text(head + src.read_text(encoding="utf-8", errors="replace"), encoding="utf-8")
            out = scratch / f"{k}.{v}.ow"
            r = subprocess.run(["node", str(CLI), "compile", "-i", str(var)], capture_output=True,
                               encoding="utf-8", errors="replace", timeout=600, cwd=var.parent)
            if r.returncode != 0 or not r.stdout.strip():
                row[v] = None
                continue
            out.write_text(r.stdout, encoding="utf-8")
            s = subprocess.run([a.overrust, "stats", str(out), "--no-opt", "-q"], capture_output=True,
                               encoding="utf-8", errors="replace", timeout=600)
            m = re.search(r"^elements\s+(\d+)", s.stdout, re.M)
            row[v] = int(m.group(1)) if m else None
            out.unlink(missing_ok=True)
        return k, row

    with ThreadPoolExecutor(6) as ex:
        res = dict(ex.map(one, files.items()))
    Path(a.out).write_text(json.dumps(res, indent=1), encoding="utf-8")
    print(len(res), "programs")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
