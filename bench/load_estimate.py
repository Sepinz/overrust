#!/usr/bin/env python3
"""Rank a corpus of programs by simulated work per class, or by estimated load.

  python bench/load_estimate.py [DIR] [--prices FILE] [--conditions MODEL]
                                [--seconds N] [--scenario LIST] [--top N]
                                [--jobs N] [--exe PATH] [--json OUT]

Runs `overrust cost --json` on every program of DIR (`*.m.ovr` sources and
`*.ow` Workshop text; default: the local real-world corpus
C:/Projects/OverRust/bench/out/opy_diff, which is never committed) and
lists each program's work per second by class in its heaviest scenario.
This picks the programs for the in-game benchmark of v0.9 (Phase 3).

With `--prices` (a prices file measured in game, `verify/load/decode.py`)
programs are ranked by the estimated Server Load they add, with its 95%
interval. Without one, nothing is estimated: they are ranked by simulated
work, actions + 0.25 x values (the weight `overrust cost` uses), which is
a simulator figure, not a load.

Python standard library only. `--exe` defaults to $OVERRUST, then
target/release/overrust.
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import clipping  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_CORPUS = Path("C:/Projects/OverRust/bench/out/opy_diff")
EXE_NAME = "overrust.exe" if sys.platform == "win32" else "overrust"
# The weight of a value against an action in `overrust cost` (VALUE_WEIGHT).
VALUE_WEIGHT = 0.25
# Classes in the order `overrust cost` reports them (sim/work.rs).
CLASSES = [
    "action", "value", "condition_check", "condition_value", "custom_string",
    "call_subroutine", "start_rule", "raycast", "array_element",
    "nearest_walkable", "entity_create", "entity_destroy",
]
SHORT = {
    "action": "act", "value": "val", "condition_check": "chk",
    "condition_value": "cval", "custom_string": "cstr",
    "call_subroutine": "call", "start_rule": "start", "raycast": "ray",
    "array_element": "elem", "nearest_walkable": "walk",
    "entity_create": "make", "entity_destroy": "kill",
}


def default_exe() -> Path:
    env = os.environ.get("OVERRUST")
    return Path(env) if env else ROOT / "target" / "release" / EXE_NAME


def programs(folder: Path) -> list[Path]:
    files = sorted(set(folder.glob("*.m.ovr")) | set(folder.glob("*.ow")))
    return [f for f in files if f.is_file()]


def work_units(rates: dict) -> float:
    """Simulated work: actions + VALUE_WEIGHT x values (not a load)."""
    values = rates.get("value", 0.0) + rates.get("condition_value", 0.0)
    return rates.get("action", 0.0) + VALUE_WEIGHT * values


def cost(exe: Path, f: Path, args) -> dict:
    cmd = [str(exe), "cost", str(f), "--json", "--color", "never",
           "--conditions", args.conditions, "--seconds", str(args.seconds)]
    if args.prices:
        cmd += ["--prices", str(args.prices)]
    if args.scenario:
        cmd += ["--scenario", args.scenario]
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8",
                           timeout=args.timeout)
    except subprocess.TimeoutExpired:
        return {"file": f.name, "error": f"timed out after {args.timeout} s"}
    if p.returncode != 0 or not p.stdout.strip():
        lines = [l for l in p.stderr.splitlines() if l.startswith("error")]
        return {"file": f.name, "error": (lines or [p.stderr.strip() or "failed"])[0][:200]}
    try:
        report = json.loads(p.stdout)
    except json.JSONDecodeError as e:
        return {"file": f.name, "error": f"bad JSON: {e}"}
    try:
        clipped = clipping.json_clips(report)
    except clipping.OldBuild:
        raise clipping.refuse_old(str(exe)) from None
    return summarise(f.name, report, args.conditions, clipped)


def summarise(name: str, report: dict, model: str, clipped: list[str] | None = None) -> dict:
    """The program's heaviest scenario: by load with prices, else by work.

    `clipped` names the scenarios a simulator cap cut short (`clipping.py`):
    the figure of such a scenario is the cap's, so the row says so.
    """
    best = None
    for sc in report.get("scenarios", []):
        rates = sc["per_second"].get(model) or sc["per_second"]["every-tick"]
        load = (sc.get("load") or {}).get(model)
        key = load["load"] if load else work_units(rates)
        row = {"scenario": sc["name"], "rates": rates, "load": load,
               "work": work_units(rates), "peak": sc.get("peak", {}), "key": key,
               "clipped": sc["name"] in (clipped or [])}
        if best is None or key > best["key"]:
            best = row
    return {"file": name, "elements": report.get("elements"), "best": best}


def table(rows: list[dict], priced: bool) -> str:
    head = f"{'program':<16} {'elements':>8} {'scenario':<9} "
    head += f"{'load (interval)':>24} " if priced else f"{'work*':>9} "
    head += " ".join(f"{SHORT[c]:>8}" for c in CLASSES)
    out = [head]
    for r in rows:
        b = r["best"]
        # A clipped scenario's figures are the simulator cap's, not the program's.
        name = ("!" if b["clipped"] else "") + r["file"]
        line = f"{name[:16]:<16} {r['elements'] or 0:>8} {b['scenario']:<9} "
        if priced:
            l = b["load"]
            cell = f"{l['load']:.2f} ({l['low']:.2f}..{l['high']:.2f})" if l else "-"
            line += f"{cell:>24} "
        else:
            line += f"{b['work']:>9.1f} "
        line += " ".join(f"{b['rates'].get(c, 0.0):>8.1f}" for c in CLASSES)
        out.append(line)
    return "\n".join(out)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("dir", nargs="?", type=Path)
    ap.add_argument("--prices", type=Path)
    ap.add_argument("--conditions", default="every-tick",
                    choices=["every-tick", "on-change", "on-change-strict"])
    ap.add_argument("--seconds", type=float, default=10.0)
    ap.add_argument("--scenario")
    ap.add_argument("--top", type=int, default=5)
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    ap.add_argument("--timeout", type=int, default=600)
    ap.add_argument("--exe", type=Path, default=default_exe())
    ap.add_argument("--json", type=Path, help="also write the rows as JSON")
    args = ap.parse_args()

    folder = args.dir or DEFAULT_CORPUS
    if not folder.is_dir():
        print(f"error: no folder {folder} (pass the corpus folder)", file=sys.stderr)
        return 2
    if not args.exe.is_file():
        print(f"error: no overrust at {args.exe} (cargo build --release, or --exe)",
              file=sys.stderr)
        return 2
    files = programs(folder)
    if not files:
        print(f"error: no *.m.ovr or *.ow programs in {folder}", file=sys.stderr)
        return 2
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        results = list(pool.map(lambda f: cost(args.exe, f, args), files))
    done = [r for r in results if "error" not in r and r.get("best")]
    failed = [r for r in results if "error" in r]
    priced = args.prices is not None
    done.sort(key=lambda r: -r["best"]["key"])

    print(f"{len(done)} programs from {folder}, {args.seconds:g} s per scenario, "
          f"conditions {args.conditions}; per second in each program's heaviest scenario")
    print(table(done, priced))
    if any(r["best"]["clipped"] for r in done):
        print("! clipped: a simulator cap cut that scenario's run short, so its figures are "
              "the cap's, not the program's: do not compare or rank on them (`overrust help cost`)")
    if not priced:
        print("* work = actions + 0.25 x values: simulated work, not server load "
              "(no prices file; see `overrust help cost`)")
    title = ("by estimated Server Load added" if priced
             else "by simulated work (actions + 0.25 x values; NOT a load estimate)")
    print(f"\ntop {args.top} {title}:")
    for k, r in enumerate(done[: args.top], 1):
        b = r["best"]
        figure = (f"{b['load']['load']:.2f} ({b['load']['low']:.2f}..{b['load']['high']:.2f})"
                  if priced and b["load"] else f"{b['work']:.1f} work/s")
        print(f"  {k}. {r['file']}  {figure}  [{b['scenario']}]{' CLIPPED' if b['clipped'] else ''}")
    if failed:
        print(f"\n{len(failed)} programs not measured:")
        for r in failed:
            print(f"  {r['file']}: {r['error']}")
    if args.json:
        args.json.write_text(json.dumps({"dir": str(folder), "conditions": args.conditions,
                                         "prices": str(args.prices) if priced else None,
                                         "seconds": args.seconds, "programs": done,
                                         "failed": failed}, indent=1), encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
