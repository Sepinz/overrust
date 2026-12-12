"""Full-precision simulation results from `overrust simulate --json` (schema 1).

The printed `simulate` output rounds numbers to two decimals, so comparing it as text can turn
a 32-bit rounding difference into a false "differs" (erratum E2). This module reads the JSON
output and compares global variables numerically.

The tool is the phase3/main build named by P3_SIMJSON. It is used only for judging behaviour,
never for timing (timed comparisons use the published rc.4 release).
"""
from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path

SIMJSON = Path(os.environ.get("P3_SIMJSON", "C:/OverRust-durable/bench-tools/overrust-simjson-3bee01c.exe"))
# compare's own tolerance is about 1e-5. The game treats values within 1/65536 as equal for
# its comparisons; 1e-5 relative is stricter than that and far wider than 32-bit rounding.
REL_TOL = 1e-5


def simulate_json(ow: Path, seconds: int = 20, scenario: str | None = None, limit: int = 0) -> dict:
    cmd = [str(SIMJSON), "simulate", str(ow), "--no-opt", "--seconds", str(seconds), "--json",
           "--limit", str(limit)]
    if scenario:
        cmd += ["--scenario", scenario]
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", timeout=600)
    if r.returncode != 0:
        return {"rc": r.returncode}
    out = json.loads(r.stdout)
    if out.get("schema") != 1:
        raise RuntimeError(f"unexpected simulate --json schema {out.get('schema')!r}")
    out["rc"] = 0
    return out


def coerce(v):
    """The game's Null/False/0 and True/1 coercions; vectors and lists element-wise."""
    if v is None or v is False:
        return 0.0
    if v is True:
        return 1.0
    if isinstance(v, list):
        return [coerce(x) for x in v]
    return v


def close(a, b, rel: float = REL_TOL) -> bool:
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(a - b) <= rel * max(1.0, abs(a), abs(b))
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(close(x, y, rel) for x, y in zip(a, b))
    return a == b


def globals_compare(ref: dict, got: dict) -> dict:
    """Compare shared globals by name: exact, within tolerance, or differing.

    Returns the names in each class (at most 10 listed) and the largest absolute difference
    among those within tolerance.
    """
    rg = {g["name"]: g for g in ref.get("globals", [])}
    gg = {g["name"]: g for g in got.get("globals", [])}
    shared = sorted(set(rg) & set(gg))
    exact, within, coerced, differ = [], [], [], []
    for n in shared:
        a, b = rg[n]["value"], gg[n]["value"]
        if a == b:
            exact.append(n)
        elif close(a, b):
            within.append(n)
        elif close(coerce(a), coerce(b)):
            coerced.append(n)
        else:
            differ.append(n)
    return {"shared": len(shared), "exact": len(exact), "within_tolerance": within[:10],
            "same_up_to_coercion": coerced[:10], "differ": differ[:10], "n_differ": len(differ),
            "text_differs": sorted(n for n in shared if rg[n]["text"] != gg[n]["text"])[:10],
            "only_ref": sorted(set(rg) - set(gg))[:10], "only_got": sorted(set(gg) - set(rg))[:10]}
