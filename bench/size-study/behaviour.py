#!/usr/bin/env python3
"""Does a configuration change what a program does in the simulator?

Compiles each program under the base and the variant configurations to
Workshop text in a scratch folder (never read or printed; each file is
deleted as soon as its comparison is done, and the folder must be outside
the corpus and the repository) and runs
`overrust compare` on the pair, keeping only the exit code. Prints counts.
The simulator is the only judge here: it is a model of the game, so
"same" means "same in the model", not "same in game".

  python behaviour.py --overrust EXE --scratch DIR --sets workloads,corpus
        --base default --variant "name=flags" [--variant ...]
"""
from __future__ import annotations

import argparse
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import clipping  # noqa: E402
import measure  # noqa: E402


def compile_to(exe, f, flags, out):
    r = subprocess.run([exe, "compile", str(f), "-q", "-o", str(out), *flags], capture_output=True,
                       encoding="utf-8", errors="replace", timeout=600, cwd=f.parent)
    return r.returncode == 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--overrust", required=True)
    ap.add_argument("--scratch", required=True)
    ap.add_argument("--sets", default="workloads,corpus")
    ap.add_argument("--base", default="")
    ap.add_argument("--variant", action="append", required=True)
    ap.add_argument("--seconds", default="10")
    ap.add_argument("--keys", default="", help="only these programs (comma-separated opaque names)")
    ap.add_argument("--list-differing", action="store_true", help="also print the opaque names that differ")
    a = ap.parse_args()
    scratch = Path(a.scratch)
    scratch.mkdir(parents=True, exist_ok=True)
    progs = {}
    for s in a.sets.split(","):
        fs = {"workloads": measure.workload_files, "corpus": measure.corpus_files,
              "examples": lambda: measure.example_files(Path(__file__).resolve().parents[1] / "size-examples")}[s]()
        progs.update({k: (s, f) for k, f in fs.items()})
    if a.keys:
        keep = set(a.keys.split(","))
        progs = {k: v for k, v in progs.items() if k in keep}
    variants = [(v.partition("=")[0], v.partition("=")[2].split()) for v in a.variant]
    base = a.base.split()

    def one(k):
        s, f = progs[k]
        b = scratch / f"{k}.base.ow"
        if not compile_to(a.overrust, f, base, b):
            return k, None
        row = {}
        for name, flags in variants:
            v = scratch / f"{k}.{name}.ow"
            if not compile_to(a.overrust, f, flags, v):
                row[name] = "nocompile"
                continue
            r = subprocess.run([a.overrust, "compare", str(b), str(v), "--seconds", a.seconds],
                               capture_output=True, encoding="utf-8", errors="replace", timeout=900)
            try:
                verdict = clipping.compare_verdict(r.returncode, r.stdout)
            except clipping.OldBuild:
                raise clipping.refuse_old(a.overrust) from None
            # A run a simulator cap cut short is "clipped", never "same".
            row[name] = {"same": "same", "clipped": "clipped", "different": "differs"}.get(verdict, f"rc{r.returncode}")
            v.unlink(missing_ok=True)
        b.unlink(missing_ok=True)
        return k, row

    with ThreadPoolExecutor(6) as ex:
        res = dict(ex.map(one, progs))
    for s in a.sets.split(","):
        rows = [r for k, r in res.items() if progs[k][0] == s and r]
        print(f"\n## {s}: {len(rows)} programs compile under the base")
        for name, _ in variants:
            c = {}
            for r in rows:
                c[r[name]] = c.get(r[name], 0) + 1
            print(f"  {name:<28}" + "  ".join(f"{k}: {v}" for k, v in sorted(c.items())))
            if a.list_differing:
                print("  differing:", ",".join(k for k, r in res.items() if r and r[name] == "differs"))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
