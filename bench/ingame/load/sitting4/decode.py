"""Decode the load parts of the next sitting against predictions.json.

    python -I bench/ingame/load/sitting4/decode.py results.txt

Input as for ../validate/decode.py: each paste's screen lines after a `paste: Z1-order` (or
`paste: Z2-calls`) line. The rules are those of PREDICTIONS.md section 3, written before any data; the
parser, the pairing, the t-intervals, the scale kappa and the margin are imported from ../validate3.
"""
from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("decode_v3", HERE.parent / "validate3" / "decode.py")
D3 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(D3)
D1 = D3.D1
PRED = json.loads((HERE / "predictions.json").read_text(encoding="utf-8"))
TICK = 62.5
NULL_BAND = 0.25  # X:operand: |D| under a quarter of the short-circuit figure reads as "both evaluated"


def exp(name: str, id_: str) -> dict:
    p = next(p for p in PRED["pastes"] if Path(p["file"]).stem == name)
    return next(e for e in p["experiments"] if e["id"] == id_)


def say(r: dict | None, unit: str = "") -> str:
    return f"{r['mean']:8.3f} [{r['lo']:.3f}, {r['hi']:.3f}] {unit}" if r else ""


def order(rows: dict, kappa: dict) -> list[tuple[str, str]]:
    out = []
    row = D3.usable(rows, "X:condorder")
    if row is None:
        out.append(("X:condorder", "INCONCLUSIVE (guard stop or under 3 pairs)"))
    else:
        d = D3.ratio(row, kappa)
        sign = ("condition-order SAVES load in game" if d["hi"] < 0 else
                "condition-order COSTS load in game" if d["lo"] > 0 else "no saving shown")
        e = exp("Z1-order", "X:condorder")
        reg = D3.judge(D3.ratio(row, kappa, e["registered"]))
        fit = D3.judge(D3.ratio(row, kappa, e["fitted"]["load"]))
        out.append(("X:condorder", f"{say(d, 'load, scaled')}: {sign}; registered units' saving: {reg}; "
                                   f"fitted table's: {fit}"))
    row = D3.usable(rows, "X:operand")
    if row is None:
        out.append(("X:operand", "INCONCLUSIVE (guard stop or under 3 pairs)"))
    else:
        s = PRED["if_short_circuit"]["X:operand"]["registered"]
        r = D3.ratio(row, kappa, s)
        if r["lo"] >= D3.MARGIN[0] and r["hi"] <= D3.MARGIN[1]:
            v = "the game STOPS an And at a false left operand (A21 holds in values), at the predicted size"
        elif r["lo"] > NULL_BAND:
            v = "the game stops an And at a false left operand (A21 holds), size outside the margin"
        elif -NULL_BAND <= r["lo"] and r["hi"] <= NULL_BAND:
            v = "the game EVALUATES BOTH operands (A21 false in values): operand order saves nothing"
        else:
            v = "not resolved"
        out.append(("X:operand", f"{say(r, 'of the short-circuit saving')}: {v}"))
    return out


def calls(rows: dict, kappa: dict) -> list[tuple[str, str]]:
    out, got = [], {}
    vp = PRED["value_price"]
    for e in exp("Z2-calls", "F3:call1500"), exp("Z2-calls", "F3:call3000"):
        row = D3.usable(rows, e["id"])
        if row is None:
            out.append((e["id"], "INCONCLUSIVE (guard stop or under 3 pairs)"))
            continue
        got[e["id"]] = row
        k = e["calls_per_s"] / 1000
        p = D3.ratio(row, kappa, k)
        reg = D3.judge(D3.ratio(row, kappa, e["registered"]))
        out.append((e["id"], f"{say(p, 'load per 1000 calls a second')} = "
                             f"{p['mean'] / vp:.2f} [{p['lo'] / vp:.2f}, {p['hi'] / vp:.2f}] values a call; "
                             f"a call as one registered action (4 values): {reg}"))
    if len(got) == 2:
        a, b = got["F3:call1500"], got["F3:call3000"]
        m = b["mean"] - 2 * a["mean"]
        se = (b["se"] ** 2 + 4 * a["se"] ** 2) ** 0.5
        lin = D3.interval(m, se, min(a["df"], b["df"]))
        v = "linear in the dose" if lin["lo"] <= 0 <= lin["hi"] else "NOT linear in the dose"
        out.append(("F3 linearity", f"{say(lin, 'load, D3000 - 2 x D1500, unscaled')}: {v}"))
    return out


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print(__doc__)
        return 2
    names = {Path(p["file"]).stem for p in PRED["pastes"]}
    data = D1.parse(Path(argv[0]), {e["id"] for p in PRED["pastes"] for e in p["experiments"]})
    for name, rows in data.items():
        if name not in names:
            raise SystemExit(f"paste {name}: not one of {', '.join(sorted(names))}")
        D1.intervals(rows, set())
        kappa = D3.scale(D3.usable(rows, "P:value"))
        bad = ([] if D3.null_ok(D3.usable(rows, "F3-AA"), 12) else ["F3-AA too wide or too far from 0"]) + \
            ([] if kappa else ["P:value failed"])
        print(f"\n## {name}: " + ("INCONCLUSIVE: " + "; ".join(bad) if bad else "valid"))
        if bad:
            continue
        print(f"{'kappa':15} {say(kappa)}")
        for k, v in (order if name == "Z1-order" else calls)(rows, kappa):
            print(f"{k:15} {v}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
