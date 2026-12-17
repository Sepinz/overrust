#!/usr/bin/env python3
"""Snippet-level differential test of OverRust's OverPy front end.

  python bench/opy_snippets.py [--only SUBSTR] [--file SNIPPETS] [-v]

Every snippet of bench/opy_snippets.txt (our own text, one construct each)
is compiled twice, both without optimisations:

  W1  by OverPy itself          (node bench/opy_reference.js)
  W3  by OverRust               (overrust compile x.opy --no-opt)

Both are then written out by OverRust's Workshop emitter (`compile x.ow
--no-opt` keeps every element), so that only a real difference in the
elements remains, and compared as text. A snippet whose texts differ is
also run in the simulator (`overrust compare`): `same` there means the two
spell one behaviour differently, `DIFF` a difference in what they do.

Snippets OverPy rejects must be rejected by OverRust too (`both reject`);
a snippet marked `!reject` must be rejected by OverRust whatever OverPy
does (a construct whose OverPy output is wrong, see docs/overpy.md). A
snippet marked `!differs` behaves differently by design, a difference
listed under "Partial" in docs/overpy.md: it is reported, not counted.

Results: bench/out/opy_snippets.json. Requires the release build and node.
"""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

BENCH = Path(__file__).resolve().parent
sys.path.insert(0, str(BENCH))
import clipping  # noqa: E402
ROOT = BENCH.parent
OUT = BENCH / "out" / "opy_snippets"
EXE = ROOT / "target" / "release" / ("overrust.exe" if sys.platform == "win32" else "overrust")
OVERPY = BENCH / "competitors" / "overpy" / "node_modules" / "overpy"

HEADER = (
    "#!disableOptimizations\n"
    "globalvar x\nglobalvar y\nglobalvar z\nglobalvar w\n"
    "playervar px\nplayervar py\nsubroutine sub\n"
)


def run(args: list[str], timeout: int = 300) -> subprocess.CompletedProcess:
    return subprocess.run(
        args, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout
    )


def snippets(path: Path) -> list[tuple[str, set[str], str]]:
    """(name, flags, program text) for each `## name [@flag...]` block."""
    out: list[tuple[str, set[str], list[str]]] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("## "):
            words = line[3:].split()
            name = " ".join(w for w in words if not w.startswith(("@", "!")))
            flags = {w for w in words if w.startswith(("@", "!"))}
            out.append((name, flags, []))
        elif out:
            out[-1][2].append(line)
    progs = []
    for name, flags, lines in out:
        while lines and not lines[-1].strip():
            lines.pop()
        body = "\n".join(lines)
        if "@raw" in flags:
            text = body + "\n"
        else:
            event = "    @Event eachPlayer\n" if "@player" in flags else ""
            ind = "\n".join("    " + l if l.strip() else l for l in lines)
            text = HEADER + 'rule "probe":\n' + event + ind + "\n"
        progs.append((name, flags, text))
    return progs


def canonical(path: Path) -> str | None:
    """The Workshop text at `path` as OverRust writes it, every element kept."""
    r = run([str(EXE), "compile", str(path), "--no-opt", "--color", "never"])
    return r.stdout if r.returncode == 0 else None


def first_error(text: str) -> str:
    for line in text.splitlines():
        if line.startswith("error"):
            return line
    return text.strip().splitlines()[-1] if text.strip() else ""


def first_diff(a: str, b: str) -> str:
    al, bl = a.splitlines(), b.splitlines()
    for i, (x, y) in enumerate(zip(al, bl)):
        if x != y:
            return f"line {i + 1}:\n      OverPy:   {x.strip()}\n      OverRust: {y.strip()}"
    return f"lengths {len(al)} / {len(bl)}"


def main() -> int:
    only = sys.argv[sys.argv.index("--only") + 1] if "--only" in sys.argv else None
    verbose = "-v" in sys.argv
    src = Path(sys.argv[sys.argv.index("--file") + 1]) if "--file" in sys.argv else BENCH / "opy_snippets.txt"
    progs = [p for p in snippets(src) if not only or only in p[0]]
    OUT.mkdir(parents=True, exist_ok=True)
    files = []
    for i, (_, _, text) in enumerate(progs):
        f = OUT / f"{i}.opy"
        f.write_text(text, encoding="utf-8", newline="\n")
        files.append(f)
    ref = run(
        ["node", str(BENCH / "opy_reference.js"), str(OVERPY), str(OUT / "w1"), *map(str, files)],
        timeout=900,
    )
    recs = [json.loads(l) for l in ref.stdout.splitlines() if l.startswith("{")]
    by_file = {Path(r["file"]).name: r for r in recs}
    results, counts = [], {}
    for i, (name, flags, _) in enumerate(progs):
        f = files[i]
        r = by_file.get(f.name, {"ok": False, "error": "OverPy did not run"})
        ours = run([str(EXE), "compile", str(f), "--no-opt", "--color", "never",
                    "-o", str(OUT / f"{i}.w3.ow")])
        res = {"name": name}
        if "!reject" in flags:
            res["status"] = "rejects" if ours.returncode != 0 else "ACCEPTS"
            res["why"] = first_error(ours.stderr)
        elif not r.get("ok"):
            res["status"] = "both reject" if ours.returncode != 0 else "only OverPy rejects"
            res["why"] = f"OverPy: {r.get('error', '')}; OverRust: {first_error(ours.stderr)}"
        elif ours.returncode != 0:
            res["status"] = "ONLY OVERRUST REJECTS"
            res["why"] = first_error(ours.stderr)
        else:
            a, b = canonical(Path(r["out"])), canonical(OUT / f"{i}.w3.ow")
            if a is None or b is None:
                res["status"] = "CANNOT READ"
                res["why"] = "OverPy's output" if a is None else "OverRust's output"
            elif a == b:
                res["status"] = "identical"
            else:
                c = run([str(EXE), "compare", r["out"], str(OUT / f"{i}.w3.ow"),
                         "--seconds", "2"])
                try:
                    verdict = clipping.compare_verdict(c.returncode, c.stdout)
                except clipping.OldBuild:
                    raise clipping.refuse_old(str(EXE)) from None
                same = verdict == "same"
                res["status"] = (
                    "clipped" if verdict == "clipped"
                    else "same behaviour" if same
                    else "documented difference" if "!differs" in flags
                    else "DIFF"
                )
                res["why"] = first_diff(a, b) + ("" if same else "\n      " + c.stdout.strip()[:300])
        counts[res["status"]] = counts.get(res["status"], 0) + 1
        results.append(res)
        if verbose or res["status"].isupper() or res["status"] in ("ACCEPTS", "only OverPy rejects", "same behaviour"):
            print(f"{res['status']:>22}  {name}" + (f"\n      {res['why']}" if res.get("why") else ""))
    (BENCH / "out" / "opy_snippets.json").write_text(json.dumps(results, indent=1), encoding="utf-8")
    print(f"\n{len(progs)} snippets: " + ", ".join(f"{v} {k}" for k, v in sorted(counts.items())))
    bad = sum(v for k, v in counts.items() if k.isupper() or k == "ACCEPTS")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
