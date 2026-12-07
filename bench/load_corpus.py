#!/usr/bin/env python3
"""Checks v0.9's server-load flags on real-world programs.

For each program of a corpus, compiles it without and with one
experimental flag, asks `overrust compare` whether the two builds behave
the same in the four simulated worlds, and reports how many builds the
flag changed, how many behave differently, and the simulated work of
each (actions and values a second, summed over the worlds).

The simulated work is a measure of the program's work in the simulator,
not of server load: it says where a flag acts, not what it saves in
game.

Corpus inputs (read only, never committed):
  * OverRust sources `*.ovr` (by default the migrated OverPy corpus in
    bench/out/opy_diff/*.m.ovr of the main checkout, when present);
  * Workshop text `*.ow` (OverPy's builds, `N.ow`), compiled through
    OverRust's optimiser.

Usage:
  python bench/load_corpus.py FLAG [--dir DIR] [--seconds S] [--exe PATH]
                              [--json OUT] [--limit N]
FLAG is an experimental flag name, `all`, or `default` (no flag).
`--base ARGS` adds compile arguments to the first build only; for the
server-load defaults: `default --base=--no-opt=living-players,loop-builtins,no-churn`.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_DIRS = [
    ROOT / "bench" / "out" / "opy_diff",
    Path("C:/Projects/OverRust/bench/out/opy_diff"),
]


def exe(arg: str | None) -> str:
    if arg:
        return arg
    name = "overrust.exe" if os.name == "nt" else "overrust"
    for d in ("target/l/release", "target/release"):
        p = ROOT / d / name
        if p.exists():
            return str(p)
    sys.exit("build overrust first: cargo build --release -p overrust-cli")


def inputs(d: Path) -> list[Path]:
    """The migrated sources, and OverPy's builds (`N.ow`, not `N.w2.ow`)."""
    srcs = sorted(d.glob("*.m.ovr"), key=key)
    ows = sorted((p for p in d.glob("*.ow") if re.fullmatch(r"\d+\.ow", p.name)), key=key)
    return srcs + ows


def key(p: Path):
    m = re.match(r"(\d+)", p.name)
    return (int(m.group(1)) if m else 0, p.name)


def compile_to(o: str, src: Path, out: Path, flag: str | None, extra: list[str] | None = None) -> str | None:
    """Compiles `src` to `out`; the error text, or None."""
    args = [o, "compile", str(src), "-o", str(out)] + (extra or [])
    if flag and flag != "default":
        args += ["--experimental", flag]
    r = subprocess.run(args, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=900)
    return None if r.returncode == 0 else (r.stderr.strip().splitlines() or ["failed"])[-1]


def work(o: str, ow: Path, seconds: int) -> float | None:
    """Simulated actions + values a second, summed over the scenarios."""
    r = subprocess.run(
        [o, "cost", str(ow), "--seconds", str(seconds)],
        capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=900,
    )
    if r.returncode != 0:
        return None
    total = 0.0
    found = False
    for line in r.stdout.splitlines():
        m = re.match(r"\s+(actions|values in actions|values in conditions)\s+([\d.\s]+)$", line)
        if m:
            total += sum(float(x) for x in m.group(2).split())
            found = True
    return round(total, 1) if found else None


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("flag")
    ap.add_argument("--dir")
    ap.add_argument("--seconds", type=int, default=60)
    ap.add_argument("--exe")
    ap.add_argument("--json")
    ap.add_argument("--limit", type=int)
    ap.add_argument("--base", default="", help="extra compile arguments for the first build")
    a = ap.parse_args()
    o = exe(a.exe)
    d = Path(a.dir) if a.dir else next((p for p in DEFAULT_DIRS if p.exists()), None)
    if d is None:
        sys.exit("no corpus: pass --dir with *.m.ovr or *.ow programs")
    files = inputs(d)[: a.limit]
    rows = []
    with tempfile.TemporaryDirectory(prefix="overrust-load-") as tmp:
        t = Path(tmp)
        for f in files:
            row: dict = {"file": f.name}
            base, flagged = t / "a.ow", t / "b.ow"
            err = compile_to(o, f, base, None, a.base.split()) or compile_to(o, f, flagged, a.flag)
            if err:
                row["error"] = err
                rows.append(row)
                print(f"{f.name:>12}  error: {err}")
                continue
            row["changed"] = base.read_bytes() != flagged.read_bytes()
            if row["changed"]:
                r = subprocess.run(
                    [o, "compare", str(base), str(flagged), "--seconds", str(a.seconds)],
                    capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=1800,
                )
                row["same"] = r.returncode == 0
                if not row["same"]:
                    row["why"] = (r.stdout + r.stderr).strip()[-400:]
                row["work_before"] = work(o, base, min(a.seconds, 20))
                row["work_after"] = work(o, flagged, min(a.seconds, 20))
            rows.append(row)
            mark = "same" if row.get("same", True) else "DIFFERENT"
            print(f"{f.name:>12}  {'changed' if row['changed'] else 'unchanged':>9}  {mark}")
    changed = [r for r in rows if r.get("changed")]
    different = [r for r in changed if not r.get("same")]
    errors = [r for r in rows if "error" in r]
    print(
        f"\n{a.flag}: {len(rows)} programs, {len(changed)} changed, "
        f"{len(different)} behave differently, {len(errors)} did not compile"
    )
    for r in different:
        print(f"  {r['file']}: {r.get('why', '')}")
    if a.json:
        Path(a.json).write_text(json.dumps(rows, indent=2) + "\n", encoding="utf-8")
    sys.exit(1 if different else 0)


if __name__ == "__main__":
    main()
