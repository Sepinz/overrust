#!/usr/bin/env python3
"""Re-measures the simulated work of a bench/load_corpus.py run three ways.

Before phase3/main d5097a5, `overrust cost X.ow` re-optimised Workshop text
with the default passes before counting it, and load_corpus.py's `work()`
passed no `--no-opt`. This script repeats load_corpus.py's procedure with an
old build (compile without and with FLAG, `compare` the two builds) and
counts the work of both builds three ways:

  old      the old build's `cost` with no flags (what load_corpus.py did);
  written  a build that counts Workshop text as written (d5097a5 or later);
  noopt    the old build's `cost --no-opt`, as a cross-check.

Black box: inputs and outputs are passed by path; only the numbers `cost`
prints and the exit status of `compare` are read. Nothing else from a
program or its output is printed or kept, and the outputs go to a
temporary directory (`--tmp-root`) that is removed at the end.

Usage:
  python bench/load_errata.py FLAG --old EXE --written EXE --dir DIR
                              [--base ARGS] [--seconds 60] [--jobs 6]
                              [--tmp-root DIR] [--json OUT]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from load_corpus import compile_to, inputs, parse_work  # noqa: E402

WAYS = ("old", "written", "noopt")


def run_cost(args: list[str]) -> float | None:
    r = subprocess.run(args, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=900)
    return parse_work(r.stdout) if r.returncode == 0 else None


def digest(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def one(a: argparse.Namespace, f: Path, t: Path) -> dict:
    row: dict = {"file": f.name}
    t.mkdir()
    base, flagged = t / "a.ow", t / "b.ow"
    err = compile_to(a.old, f, base, None, a.base.split()) or compile_to(a.old, f, flagged, a.flag)
    if err:
        return {"file": f.name, "error": True}
    row["changed"] = digest(base) != digest(flagged)
    if not row["changed"]:
        return row
    r = subprocess.run(
        [a.old, "compare", str(base), str(flagged), "--seconds", str(a.seconds)],
        capture_output=True, timeout=1800,
    )
    row["same"] = r.returncode == 0
    s = str(min(a.seconds, 20))
    cmds = {
        "old": [a.old, "cost"],
        "written": [a.written, "cost"],
        "noopt": [a.old, "cost", "--no-opt"],
    }
    for way, cmd in cmds.items():
        row[way] = [run_cost(cmd + [str(p), "--seconds", s]) for p in (base, flagged)]
    return row


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("flag")
    ap.add_argument("--old", required=True)
    ap.add_argument("--written", required=True)
    ap.add_argument("--dir", required=True)
    ap.add_argument("--base", default="")
    ap.add_argument("--seconds", type=int, default=60)
    ap.add_argument("--jobs", type=int, default=6)
    ap.add_argument("--tmp-root", default=None)
    ap.add_argument("--json")
    ap.add_argument("--per-program", action="store_true", help="also each changed program's figures")
    a = ap.parse_args()
    files = inputs(Path(a.dir))
    with tempfile.TemporaryDirectory(prefix="overrust-lerr-", dir=a.tmp_root) as tmp:
        t = Path(tmp)
        with ThreadPoolExecutor(a.jobs) as ex:
            rows = list(ex.map(lambda i: one(a, files[i], t / str(i)), range(len(files))))
    changed = [r for r in rows if r.get("changed")]
    out: dict = {
        "flag": a.flag,
        "base": a.base,
        "programs": len(rows),
        "errors": sum(1 for r in rows if r.get("error")),
        "changed": len(changed),
        "different": sum(1 for r in changed if not r["same"]),
    }
    for way in WAYS:
        ok = [r[way] for r in changed if None not in r[way]]
        before = sum(b for b, _ in ok)
        after = sum(x for _, x in ok)
        out[way] = {
            "measured": len(ok),
            "before": round(before, 1),
            "after": round(after, 1),
            "delta": round(after - before, 1),
            "delta_pct": round(100 * (after - before) / before, 4) if before else None,
            "programs_moved": sum(1 for b, x in ok if b != x),
        }
    if a.per_program:
        out["per_program"] = {r["file"]: {w: r[w] for w in WAYS} for r in changed}
    print(json.dumps(out, indent=2))
    if a.json:
        Path(a.json).write_text(json.dumps(out, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
