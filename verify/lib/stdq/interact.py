"""Interaction tests: modes/arena.ovr (round, timer, zone, ui, entity, hud,
math, vec in one mode) with modes/arena_tests.ovr appended, run by
`overrust test`. Also records which ledger rows the tests rest on, so a test
that passes only because of an unknown or contradicted row is visible."""

from __future__ import annotations

from pathlib import Path

from . import common

MODES = Path(__file__).resolve().parent / "modes"


def run(exe: str, out: Path, bless: bool = False) -> dict:
    source = (MODES / "arena.ovr").read_text(encoding="utf-8") + "\n" + \
        (MODES / "arena_tests.ovr").read_text(encoding="utf-8")
    path = common.write_temp(source, "arena+tests.ovr", out / "interact")
    result = common.run_tests(exe, path, timeout=120)
    rests_on: dict[str, list[str]] = {}
    for r in result.results:
        for a in r.assumptions:
            if a.get("evidence") in ("unknown", "contradicted", "assumed"):
                rests_on.setdefault(f"{a['id']} ({a['evidence']})", []).append(r.name)
    return {
        "file": str(path),
        "summary": result.summary,
        "rests_on": rests_on,
        "failures": [f"{r.name}: {r.message}" for r in result.failed],
    }
