"""Resource budgets of the modes that use the libraries.

For each mode, `overrust stats --json` gives elements, rules, conditions,
actions, global and player variables and subroutines. Each must stay within
the game's limit, and within the blessed figure in budgets.json: a mode that
grows is a finding to explain (a library change that costs more), not a
silent change. `--bless-budgets` rewrites budgets.json from a run; the diff
is reviewed like any other change.

Runtime pools (texts and entities in use) are checked by the interaction
tests (arena_tests.ovr I1), where the game's counts are read.
"""

from __future__ import annotations

import json
from pathlib import Path

from . import common
from .identity import CASES

BUDGETS = Path(__file__).resolve().parent / "budgets.json"
LIMITS = {"elements": 32768, "global_variables": 128, "player_variables": 128, "subroutines": 128}


def measure(exe: str, path: Path) -> dict:
    s = common.stats_json(exe, path)
    return {
        "elements": s["elements"]["total"],
        "rules": s["rules"],
        "conditions": s["conditions"],
        "actions": s["actions"],
        "global_variables": s["variables"]["global"]["total"],
        "player_variables": s["variables"]["player"]["total"],
        "subroutines": s["subroutines"]["used"],
    }


def run(exe: str, out: Path, bless: bool = False) -> dict:
    blessed = json.loads(BUDGETS.read_text(encoding="utf-8")) if BUDGETS.exists() else {}
    report: dict = {"modes": {}, "failures": []}
    for name, mode, _tests in CASES:
        got = measure(exe, mode)
        report["modes"][name] = got
        for key, limit in LIMITS.items():
            if got[key] > limit:
                report["failures"].append(f"{name}: {key} {got[key]} over the game's {limit}")
        want = blessed.get(name)
        if want is None:
            if not bless:
                report["failures"].append(f"{name}: no blessed budget (run with --bless-budgets)")
            continue
        for key, value in got.items():
            if value > want.get(key, value):
                report["failures"].append(f"{name}: {key} {value} over its budget {want[key]}")
            elif value < want.get(key, value):
                report.setdefault("below_budget", []).append(f"{name}: {key} {value} < {want[key]}")
    if bless:
        BUDGETS.write_text(json.dumps(report["modes"], indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
    return report
