#!/usr/bin/env python3
"""Checks v0.9's server-load flags on real-world programs.

For each program of a corpus, compiles it without and with one
experimental flag, asks `overrust compare` whether the two builds behave
the same in the four simulated worlds, and reports how many builds the
flag changed, how many behave differently, and the simulated work of
each (actions and values a second, summed over the worlds).

The simulated work is a measure of the program's work in the simulator,
not of server load: it says where a flag acts, not what it saves in
game. It is counted on each build as written, so `--exe` must be a build
of phase3 d5097a5 or later (older `cost` re-optimised the text first; see
docs/qualification/errata-stats-as-written.md, "Work in load_corpus.py").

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
v0.9 defaults: `default --base=--no-opt=living-players,loop-builtins`.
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

sys.path.insert(0, str(Path(__file__).resolve().parent))
import clipping  # noqa: E402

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


def work(o: str, ow: Path, seconds: int) -> tuple[float | None, list[str]]:
    """Simulated actions + values a second, summed over the scenarios, of
    the build as written, and the scenarios whose run a simulator cap cut
    short (`clipping.py`): the figure of a clipped run is the cap's, not
    the program's, and must not be compared.

    Requires a build whose `cost` counts Workshop text as written (phase3
    d5097a5 or later: it prints `mode: as written`). An older `cost`
    re-optimised the text with the default passes first, which can undo
    the very passes a run compares (docs/qualification/
    errata-stats-as-written.md); with such a build this exits.
    """
    r = subprocess.run(
        [o, "cost", str(ow), "--seconds", str(seconds)],
        capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=900,
    )
    if r.returncode != 0:
        return None, []
    if not re.search(r"^mode: as written$", r.stdout, re.M):
        sys.exit(
            f"{o}: `cost` does not count Workshop text as written (no `mode: as written`); "
            "use a build of phase3 d5097a5 or later"
        )
    try:
        clipped = clipping.text_clips(r.stdout)
    except clipping.OldBuild:
        raise clipping.refuse_old(o) from None
    return parse_work(r.stdout), clipped


def parse_work(stdout: str) -> float | None:
    """Sums the actions and values rows of a `cost` report."""
    total = 0.0
    found = False
    for line in stdout.splitlines():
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
                try:
                    row["compare"] = clipping.compare_verdict(r.returncode, r.stdout)
                except clipping.OldBuild:
                    raise clipping.refuse_old(o) from None
                # A run a simulator cap cut short is "clipped", never "same".
                row["same"] = row["compare"] == "same"
                if row["compare"] in ("different", "error"):
                    row["why"] = (r.stdout + r.stderr).strip()[-400:]
                row["compare_clipped"] = [list(c) for c in clipping.compare_clips(r.stdout)]
                before, c_before = work(o, base, min(a.seconds, 20))
                after, c_after = work(o, flagged, min(a.seconds, 20))
                row["clipped"] = clipping.mark(c_before, c_after)
                # A clipped run's figure is the cap's: neither side is compared.
                clipped = clipping.is_clipped(row["clipped"])
                row["work_before"] = None if clipped else before
                row["work_after"] = None if clipped else after
            rows.append(row)
            mark = "clipped" if row.get("compare") == "clipped" else "same" if row.get("same", True) else "DIFFERENT"
            note = "  work CLIPPED (not compared)" if row.get("clipped") and clipping.is_clipped(row["clipped"]) else ""
            print(f"{f.name:>12}  {'changed' if row['changed'] else 'unchanged':>9}  {mark}{note}")
    changed = [r for r in rows if r.get("changed")]
    different = [r for r in changed if r.get("compare") in ("different", "error")]
    compare_clipped = [r for r in changed if r.get("compare") == "clipped"]
    errors = [r for r in rows if "error" in r]
    clipped = [r for r in changed if clipping.is_clipped(r["clipped"])]
    print(
        f"\n{a.flag}: {len(rows)} programs, {len(changed)} changed, "
        f"{len(different)} behave differently, {len(compare_clipped)} compared only in part (clipped), "
        f"{len(errors)} did not compile, "
        f"{len(clipped)} with work clipped by a simulator cap (figure left out)"
    )
    for r in different:
        print(f"  {r['file']}: {r.get('why', '')}")
    if a.json:
        Path(a.json).write_text(json.dumps(rows, indent=2) + "\n", encoding="utf-8")
    sys.exit(1 if different else 0)


if __name__ == "__main__":
    main()
