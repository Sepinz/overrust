"""Decode a sitting of the second validation set against predictions.json.

    python bench/ingame/load/validate2/decode.py results.txt

Input as for ../validate/decode.py: each paste's screen lines after a `paste: W1-doses` line. The
pairing, the intervals and the windows are that script's, imported. The verdicts are the rules of
PREDICTIONS.md section 3, written before any data.
"""
from __future__ import annotations

import importlib.util
import json
import math
import sys
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("decode_v1", HERE.parent / "validate" / "decode.py")
D1 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(D1)

BAND = D1.BAND
PRIMARY = ("W:hud6", "W:hud12", "W:effect2", "W:mixed", "W:eff_dh")
BARS = ("W:barhud4", "W:bariwt4")
SPLITS = {"W:eff_cd": "effect", "W:beam_cd": "beam"}


def pooled(rows: dict, name: str) -> dict | None:
    """The three runs of a W3 test as one set of pairs; None under 9 valid pairs or on a guard stop."""
    runs = [rows[k] for k in sorted(rows) if k.startswith(name + ".")]
    d = [x for r in runs for x in r["diffs"]]
    if len(d) < 9 or any(r["stopped"] for r in runs):
        return None
    m = sum(d) / len(d)
    se = math.sqrt(sum((x - m) ** 2 for x in d) / (len(d) - 1) / len(d))
    h = D1.t95(len(d) - 1) * se
    return {"mean": m, "se": se, "lo": m - h, "hi": m + h, "df": len(d) - 1}


def window(f: dict, r: float, kappa: float = 1.0) -> tuple[float, float]:
    return D1.window(kappa * f["load"], kappa * min(f["low"], f["bound_low"]),
                     kappa * max(f["high"], f["bound_high"]), r)


def verdict(row: dict, e: dict, r: float, kappa: float) -> str:
    w, g = window(e["fitted"], r, kappa), e["registered"]
    rw = D1.window(kappa * g["load"], kappa * g["low"], kappa * g["high"], r)
    inside, reg = w[0] <= row["mean"] <= w[1], rw[0] <= row["mean"] <= rw[1]
    if row["hi"] < w[0] or row["lo"] > w[1]:
        v = "FALSIFIED"
    elif inside:
        v = "not discriminating" if reg else "supported"
    else:
        v = "outside, not falsified"
    return f"{v}; window [{w[0]:+.2f}, {w[1]:+.2f}]; registered {'inside' if reg else 'outside'}"


def show(name: str, row: dict) -> str:
    return f"{name:14} {row['mean']:+7.2f} [{row['lo']:+.2f}, {row['hi']:+.2f}]"


def validity(name: str, rows: dict, exps: dict) -> tuple[list[str], float]:
    bad = []
    aa, pv = rows.get("F3-AA"), rows.get("P:value")
    if not aa or "mean" not in aa or aa["stopped"]:
        bad.append("F3-AA not run")
    elif aa["lo"] > 0 or aa["hi"] < 0:
        bad.append("F3-AA excludes 0")
    if not pv or "mean" not in pv or pv["stopped"] or pv["lo"] <= 0:
        bad.append("P:value failed")
        return bad, 1.0
    return bad, pv["mean"] / exps["P:value"]["fitted"]["load"]


def steady(rows: dict, exps: dict, p: dict, kappa: float, bad: bool, got: dict) -> None:
    scale = kappa if not 1 / BAND <= kappa <= BAND else 1.0
    for k, e in exps.items():
        if k in ("P:value", "F3-AA"):
            continue
        row = rows.get(k)
        if bad or not row or "mean" not in row or row["stopped"] or len(row["diffs"]) < 3:
            got[k] = "INCONCLUSIVE"
            print(f"{k:14} INCONCLUSIVE")
            continue
        if k in BARS:
            like = {x: 4 * 62.5 / 1000 * PRED["prices"]["hud"] * s + e["fitted"]["load"] for x, s in
                    (("load", 1.0), ("low", 0.638), ("high", 1.362))}  # the HUD pair's session interval
            w = D1.window(like["load"], like["low"], like["high"], p["resolution"])
            price = [(x / kappa - e["fitted"]["load"]) / 0.25 for x in (row["mean"], row["lo"], row["hi"])]
            side = "above" if row["lo"] > w[1] else "below" if row["hi"] < w[0] else \
                "like a HUD text" if w[0] <= row["mean"] <= w[1] else "unclear against"
            got[k] = side
            print(f"{show(k, row)} pair price {price[0]:.1f} [{price[1]:.1f}, {price[2]:.1f}] (scaled); {side} "
                  f"(HUD text window [{w[0]:+.2f}, {w[1]:+.2f}])")
            continue
        got[k] = verdict(row, e, p["resolution"], scale)
        print(f"{show(k, row)} fitted {e['fitted']['load']:+.2f}: {got[k]}"
              + (f" (scaled by kappa {kappa:.2f})" if scale != 1 else ""))
    a, b = rows.get("W:hud6"), rows.get("W:hud12")
    if a and b and not bad and "mean" in a and "mean" in b:
        m, se = b["mean"] - 2 * a["mean"], math.hypot(b["se"], 2 * a["se"])
        h = D1.t95(min(a["df"], b["df"])) * se
        print(f"HUD linearity: hud12 - 2 x hud6 = {m:+.2f} [{m - h:+.2f}, {m + h:+.2f}]: "
              + ("linear within the resolution" if abs(m) <= h else "NOT linear"))


def split(rows: dict, exps: dict, p: dict, bad: bool) -> None:
    r = p["resolution"] / math.sqrt(3)
    for name, kind in SPLITS.items():
        row = None if bad else pooled(rows, name)
        if row is None:
            print(f"{name:14} INCONCLUSIVE")
            continue
        h, f = PRED["split"][kind], exps[name + ".1"]["fitted"]
        w = window(f, r)
        diff = row["mean"] / h["rate"]
        pair = PRED["prices"][kind]
        say = ("the create costs more than the destroy" if row["lo"] > 0 else
               "the destroy costs more than the create" if row["hi"] < 0 else "not separated")
        fals = "; the table's rule (all in the create) is FALSIFIED" if row["hi"] < w[0] or row["lo"] > w[1] else \
            "; the table's rule (all in the create) stands" if w[0] <= row["mean"] <= w[1] else ""
        print(f"{show(name, row)} {say}{fals}; create {(pair + diff) / 2:.0f}, destroy {(pair - diff) / 2:.0f} "
              f"per 1000/s (with the fitted pair {pair:.0f})")
    row = None if bad else pooled(rows, "W:eff_rm")
    if row is None:
        print(f"{'W:eff_rm':14} INCONCLUSIVE")
        return
    say = ("a destroy that removes an effect costs more than one that finds nothing" if row["lo"] > 0 else
           "a destroy that finds nothing costs more (unexpected)" if row["hi"] < 0 else "no difference resolved")
    print(f"{show('W:eff_rm', row)} {say}; removal {row['mean'] / PRED['split']['effect']['rate']:.0f} per 1000/s")


PRED = json.loads((HERE / "predictions.json").read_text(encoding="utf-8"))


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print(__doc__)
        return 2
    pastes = {Path(p["file"]).stem: p for p in PRED["pastes"]}
    data = D1.parse(Path(argv[0]), {e["id"] for p in PRED["pastes"] for e in p["experiments"]})
    got: dict[str, str] = {}
    for name, rows in data.items():
        if name not in pastes:
            raise SystemExit(f"paste {name}: not one of {', '.join(pastes)}")
        p = pastes[name]
        exps = {e["id"]: e for e in p["experiments"]}
        D1.intervals(rows, set())
        bad, kappa = validity(name, rows, exps)
        print(f"\n## {name}: kappa {kappa:.3f}; " + ("INCONCLUSIVE: " + "; ".join(bad) if bad else "valid"))
        if p["block"] == 6:
            split(rows, exps, p, bool(bad))
        else:
            steady(rows, exps, p, kappa, bool(bad), got)
    states = [got.get(k, "INCONCLUSIVE") for k in PRIMARY]
    print("\n## The table: " + ("NOT validated, falsified: " + ", ".join(
        k for k, s in zip(PRIMARY, states) if s.startswith("FALSIFIED")) if any(s.startswith("FALSIFIED") for s in states)
        else "supported on independent data" if all(s.startswith("supported") for s in states) else "inconclusive"))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
