"""Fidelity gap 7: a work figure from a clipped run must be marked, so totals can leave it out.

`overrust cost --json` prints a top-level `clipped` (clip-report, phase3/main 40ee608). A build
from before that has no such field: its state is unknown (None), not "not clipped".

Run: python -I bench/p3/regress/test_workfig.py
"""
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from common import work_figures  # noqa: E402


def scen(name: str, action: float, value: float, cond: float, calls: float) -> dict:
    p = {"action": action, "value": value, "condition_value": cond, "call_subroutine": calls}
    return {"name": name, "per_second": {"on-change-strict": p}}


def main() -> int:
    two = [scen("a", 10, 4, 4, 1), scen("b", 2, 0, 0, 3)]
    f = work_figures({"clipped": False, "scenarios": two})
    assert f == {"scenarios": ("a", "b"), "units": 14.0, "calls": 4.0, "clipped": False}, f
    assert work_figures({"clipped": True, "scenarios": two})["clipped"] is True
    assert work_figures({"scenarios": two})["clipped"] is None
    try:
        work_figures({"clipped": "yes", "scenarios": two})
    except ValueError:
        pass
    else:
        raise AssertionError("a non-boolean clipped must be refused")
    print("ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
