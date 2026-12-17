"""A mode compiles the same with and without the tests of the libraries it uses.

For each mode: `overrust compile` of the mode alone, then of the mode with a
test appendix, must give the same bytes (and the same `stats`). The appendices
set globals the mode only reads, repeat its library calls, and `use` a std
module the mode does not; the arena appendix also adds a global of its own
(`entity_tests.ovr`). Variants run with the default options and with
`--goal size` (outlining is where test-only sequences could leak, R7-2).
"""

from __future__ import annotations

import difflib
from pathlib import Path

from . import common

MODES = Path(__file__).resolve().parent / "modes"

CASES = [
    ("arena", MODES / "arena.ovr", MODES / "arena_tests.ovr"),
    ("koth-std", common.REPO / "examples" / "koth-std" / "main.ovr", MODES / "koth_tests.ovr"),
    ("ui-example", common.REPO / "examples" / "ui" / "main.ovr", MODES / "ui_tests.ovr"),
    ("entity-example", common.REPO / "examples" / "entity" / "main.ovr", MODES / "entity_tests.ovr"),
]

OPTION_SETS = [[], ["--goal", "size"]]


def _first_diff(a: str, b: str) -> str:
    diff = list(difflib.unified_diff(a.splitlines(), b.splitlines(), "alone", "with tests", n=1, lineterm=""))
    return "\n".join(diff[:20])


def run(exe: str, out: Path, bless: bool = False) -> dict:
    report: dict = {"cases": {}, "failures": []}
    folder = out / "identity"
    for name, mode, tests in CASES:
        mode_text = mode.read_text(encoding="utf-8")
        alone = common.write_temp(mode_text, f"{name}.ovr", folder)
        with_tests = common.write_temp(mode_text + "\n" + tests.read_text(encoding="utf-8"),
                                       f"{name}+tests.ovr", folder)
        case = {}
        for opts in OPTION_SETS:
            key = " ".join(opts) or "default"
            a = common.compile_text(exe, alone, opts)
            b = common.compile_text(exe, with_tests, opts)
            same = a == b
            case[key] = {"identical": same, "bytes": len(a)}
            if not same:
                case[key]["diff"] = _first_diff(a, b)
                report["failures"].append(f"{name} ({key}): output changes with the tests appended")
        run_ = common.run_tests(exe, with_tests, timeout=120)
        case["tests"] = run_.summary
        if run_.failed:
            report["failures"].append(f"{name}: appended tests fail: "
                                      + "; ".join(f"{r.name}: {r.message}" for r in run_.failed))
        report["cases"][name] = case
    return report
