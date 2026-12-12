#!/usr/bin/env python3
"""Differential test of OverRust against OverPy on the real-world corpus.

  python bench/opy_corpus.py                       # fetch the corpus once
  python bench/opy_diff.py [--seconds N] [--only SUBSTR] [--table docs/overpy.md]

Each comparison runs every simulated world for N seconds (default 60: long
enough for programs that act after a delay, such as a crash at 20 s).

For every main file of the corpus (bench/opy_corpus.py), three programs:

  W1  OverPy's own output                (node bench/opy_reference.js)
  W2  W1 through OverRust's optimiser     (overrust compile W1.ow)
  W3  the .opy compiled by OverRust       (overrust compile file.opy)

and these checks, each a column of the table:

  opy      elements OverPy reports for W1
  ours     elements OverRust counts for W1 unoptimised (`--no-opt`). Where it
           differs from `opy`, one of the two counters differs from the
           game's editor (OverRust's is the one checked against it)
  W2       elements of W2, and `=` when `overrust compare W1 W2` finds the
           same behaviour in every simulated world
  W3       the same for W3 (OverRust's own OverPy front end)
  M        `=` when `overrust migrate` gives OverRust source that behaves
           as W1 does

With `--table docs/overpy.md`, the results are also written there.

Results go to bench/out/opy_diff.json; the table is printed. Requires the
release build (cargo build --release) and node.

Environment (optional): OVERRUST_EXE, the compiler to measure;
OVERRUST_BENCH_HOME, the bench folder holding competitors/ (another
checkout's); OVERRUST_BENCH_OUT, where results go instead of bench/out.
"""
from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

BENCH = Path(__file__).resolve().parent
ROOT = BENCH.parent
sys.path.insert(0, str(BENCH))
import clipping  # noqa: E402
COMP = Path(os.environ.get("OVERRUST_BENCH_HOME", BENCH)) / "competitors"
OUTROOT = Path(os.environ.get("OVERRUST_BENCH_OUT", BENCH / "out"))
OUT = OUTROOT / "opy_diff"
EXE = Path(os.environ.get("OVERRUST_EXE", ROOT / "target" / "release" / ("overrust.exe" if sys.platform == "win32" else "overrust")))
OVERPY = COMP / "overpy" / "node_modules" / "overpy"


def run(args: list[str], timeout: int = 900) -> subprocess.CompletedProcess:
    return subprocess.run(
        args, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout
    )


def elements(path: Path, *flags: str) -> int | None:
    r = run([str(EXE), "stats", str(path), "-q", *flags])
    m = re.search(r"^elements\s+(\d+)", r.stdout, re.M)
    return int(m.group(1)) if m else None


def compiled(src: Path, out: Path) -> tuple[bool, str]:
    r = run([str(EXE), "compile", str(src), "-o", str(out), "-q", "--color", "never"])
    if r.returncode != 0:
        first = next((l for l in r.stderr.splitlines() if l.startswith("error")), r.stderr[:200])
        return False, first
    return True, ""


def same(a: Path, b: Path, seconds: float) -> tuple[bool, str]:
    """Whether the two behave alike, and why not. A run a simulator cap cut
    short is not "same" (`clipping.py`): the reason starts with `clipped:`."""
    r = run([str(EXE), "compare", str(a), str(b), "--seconds", str(seconds)])
    try:
        verdict = clipping.compare_verdict(r.returncode, r.stdout)
    except clipping.OldBuild:
        raise clipping.refuse_old(str(EXE)) from None
    why = r.stdout.strip().splitlines()[0] if r.stdout.strip() else r.stderr[:200]
    return verdict == "same", f"clipped: {why}" if verdict == "clipped" else why


def main() -> int:
    seconds = 60.0
    only = None
    argv = sys.argv[1:]
    if "--seconds" in argv:
        seconds = float(argv[argv.index("--seconds") + 1])
    if "--only" in argv:
        only = argv[argv.index("--only") + 1]
    sys.path.insert(0, str(BENCH))
    import opy_corpus

    mains = [
        m
        for repo, _, _ in opy_corpus.REPOS
        if (d := opy_corpus.DEST / repo.replace("/", "__")).exists()
        for m in opy_corpus.main_files(d)
    ]
    if only:
        mains = [m for m in mains if only in str(m)]
    OUT.mkdir(parents=True, exist_ok=True)
    ref = run(["node", str(BENCH / "opy_reference.js"), str(OVERPY), str(OUT), *map(str, mains)], 3600)
    rows = []
    for line in ref.stdout.splitlines():
        r = json.loads(line)
        f = Path(r["file"])
        row = {"file": str(f.relative_to(COMP / "opy-corpus")), "opy_ok": r["ok"]}
        rows.append(row)
        if not r["ok"]:
            row["opy_error"] = r["error"]
            continue
        w1 = Path(r["out"])
        row["opy"] = r["elements"]
        row["w1"] = str(w1.relative_to(ROOT)) if w1.is_relative_to(ROOT) else str(w1)
        row["ours"] = elements(w1, "--no-opt")
        w2 = w1.with_suffix(".w2.ow")
        ok, why = compiled(w1, w2)
        if ok:
            row["w2"] = elements(w2, "--no-opt")
            t = time.time()
            row["w2_same"], row["w2_why"] = same(w1, w2, seconds)
            row["compare_s"] = round(time.time() - t, 1)
        else:
            row["w2_error"] = why
        w3 = w1.with_suffix(".w3.ow")
        ok, why = compiled(f, w3)
        if ok:
            row["w3"] = elements(w3, "--no-opt")
            row["w3_same"], row["w3_why"] = same(w1, w3, seconds)
        else:
            row["w3_error"] = why
        m = w1.with_suffix(".m.ovr")
        r = run([str(EXE), "migrate", str(f), "-o", str(m)])
        if r.returncode == 0:
            row["m_same"], row["m_why"] = same(w1, m, seconds)
        else:
            row["m_error"] = r.stderr[:200]
    OUTROOT.mkdir(exist_ok=True)
    (OUTROOT / "opy_diff.json").write_text(json.dumps(rows, indent=1), encoding="utf-8")

    def is_clipped(row: dict, k: str) -> bool:
        return str(row.get(k + "_why", "")).startswith("clipped:")

    def cell(row: dict, k: str) -> str:
        if f"{k}_error" in row:
            return "fail"
        if k not in row or row[k] is None:
            return "-"
        return f"{row[k]}{'=' if row.get(k + '_same') else '~' if is_clipped(row, k) else '!'}"

    def migrated(row: dict) -> str:
        if "m_error" in row:
            return "fail"
        return "=" if row.get("m_same") else "~" if is_clipped(row, "m") else "!" if "m_same" in row else "-"

    print(f"{'program':58} {'opy':>6} {'ours':>6} {'W2':>7} {'W3':>7} {'M':>4}")
    for row in rows:
        name = row["file"][-58:]
        if not row["opy_ok"]:
            print(f"{name:58} OverPy fails: {row['opy_error'][:60]}")
            continue
        print(
            f"{name:58} {row['opy']:>6} {row['ours'] or '-':>6} {cell(row, 'w2'):>7}"
            f" {cell(row, 'w3'):>7} {migrated(row):>4}"
        )
    if "--table" in argv:
        write_table(Path(argv[argv.index("--table") + 1]), rows, cell, migrated)
    return 0


def write_table(doc: Path, rows: list[dict], cell, migrated) -> None:
    """Writes the results as Markdown between the `opy-diff-table` markers."""
    ok = [r for r in rows if r["opy_ok"]]
    lines = [
        "<!-- opy-diff-table -->",
        "",
        "| Program | OverPy | W2 | W3 | Migrated |",
        "|---|---:|---:|---:|:---:|",
    ]
    for r in ok:
        lines.append(
            f"| `{r['file'].replace(chr(92), '/')}` | {r['opy']} | {cell(r, 'w2')} | {cell(r, 'w3')} | {migrated(r)} |"
        )
    n = len(ok)
    count = lambda k: sum(1 for r in ok if r.get(k))
    nclip = sum(1 for r in ok for k in ("w2", "w3", "m") if str(r.get(k + "_why", "")).startswith("clipped:"))
    smaller = sum(1 for r in ok if r.get("w3") is not None and r["w3"] < r["opy"])
    lines += [
        "",
        f"{n} programs that OverPy compiles. Same behaviour: W2 {count('w2_same')}/{n},"
        f" W3 {count('w3_same')}/{n}, migrated {count('m_same')}/{n}."
        f" Clipped, not counted as same: {nclip}."
        f" W3 is smaller than OverPy's output on {smaller}.",
        "`=` is the same behaviour as W1, `!` a difference, `~` a simulator cap clipped a run so only part was compared (not the same), `fail` does not compile.",
        "",
        "<!-- /opy-diff-table -->",
    ]
    text = doc.read_text(encoding="utf-8")
    start = text.index("<!-- opy-diff-table -->")
    end_mark = "<!-- /opy-diff-table -->"
    end = text.find(end_mark, start)
    end = start + len("<!-- opy-diff-table -->") if end < 0 else end + len(end_mark)
    doc.write_text(text[:start] + "\n".join(lines) + text[end:], encoding="utf-8")


if __name__ == "__main__":
    sys.exit(main())
