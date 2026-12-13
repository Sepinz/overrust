"""Decode a sitting of the third validation set against predictions.json.

    python bench/ingame/load/validate3/decode.py results.txt

Input as for ../validate/decode.py (its parser, pairing and t-intervals are imported): each paste's
screen lines after a `paste: Y1-entities` line. The rules are those of PREDICTIONS.md section 3,
written before any data; power.py runs this same code on simulated sittings.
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
PRED = json.loads((HERE / "predictions.json").read_text(encoding="utf-8"))

MARGIN = (0.75, 1.33)           # the fixed accuracy margin, on measured / predicted
AA_LIMIT = {12: 2.0, 6: 3.0}    # load: |F3-AA| plus its half-width, by block length
# P:value's figure in the five pastes that read it (12-01, 12-12 and three of 12-13), and its s.e.
PV = [12.6, 11.8, 11.75, 12.85, 12.57]
PV_REF = sum(PV) / len(PV)
PV_SE = math.sqrt(sum((x - PV_REF) ** 2 for x in PV) / (len(PV) - 1) / len(PV))
SHARE_MIN = 0.5                 # of P:value's timed work, the lower end of its interval
TIMED_WORK = 120 / 125          # the timed loop's ticks in 2 s against a steady loop's
STAND, STAND_LIMIT = 120, 2.0   # effects standing in W:stand120; load
DISTANCES = 5 * 40 * 62.5 / 1000                  # thousand `Distance Between` a second in W:c_distance, if every tick
DISTANCE_PER_CALL = 12.6                          # 1.01 load per thousand: 6.9 and 5.9 for 100 a tick, 3.05 for 50
SPLIT_LITERAL = -(0.0661 - 0.0429) * 250          # the split fit's literal against its read
SPLIT_CLOCK = 0.3187 * 11 * 40 * 62.5 / 1000      # its clock surcharge
CLOCK_MIN = 0.2                                   # of it: two large loads may differ by their own scale
ENTITY = ("W:effect4", "W:effect2", "W:hud12", "W:mixed", "W:eff_dh")
CONDITION = ("W:c_clock", "W:c_global", "W:c_position")


def interval(m: float, se: float, df: int) -> dict:
    h = D1.t95(df) * se
    return {"mean": m, "se": se, "df": df, "lo": m - h, "hi": m + h}


def ratio(row: dict, by: dict, f: float = 1.0) -> dict:
    """row / (by x f), both with their errors (first order)."""
    m = row["mean"] / by["mean"] / f
    se = math.hypot(row["se"] / by["mean"], row["mean"] * by["se"] / by["mean"] ** 2) / abs(f)
    return interval(m, se, min(row["df"], by["df"]))


def pooled(rows: dict, name: str) -> dict | None:
    """The three runs of a Y3 test as one set of pairs; None under 9 valid pairs or on a guard stop."""
    runs = [rows[k] for k in sorted(rows) if k.startswith(name + ".")]
    d = [x for r in runs for x in r["diffs"]]
    if len(d) < 9 or any(r["stopped"] for r in runs):
        return None
    m = sum(d) / len(d)
    return interval(m, math.sqrt(sum((x - m) ** 2 for x in d) / (len(d) - 1) / len(d)), len(d) - 1)


def judge(r: dict) -> str:
    """A ratio measured / predicted against the margin."""
    if r["lo"] >= MARGIN[0] and r["hi"] <= MARGIN[1]:
        return "supported"
    return "FALSIFIED" if r["hi"] < MARGIN[0] or r["lo"] > MARGIN[1] else "not contradicted"


def scale(pv: dict | None) -> dict | None:
    """kappa = P:value here / its mean in earlier sittings, with both errors."""
    if pv is None or pv["lo"] <= 0:
        return None
    return ratio(pv, {"mean": PV_REF, "se": PV_SE, "df": 99})


def usable(rows: dict, k: str) -> dict | None:
    r = rows.get(k)
    return None if not r or "mean" not in r or r["stopped"] or len(r["diffs"]) < 3 else r


def null_ok(aa: dict | None, block: int) -> bool:
    return aa is not None and abs(aa["mean"]) + (aa["hi"] - aa["lo"]) / 2 < AA_LIMIT[block]


def decide(name: str, rows: dict) -> tuple[dict[str, tuple[str, dict | None, str]], list[str]]:
    """{test: (verdict, interval, unit)} of one paste, and why it is inconclusive, if it is."""
    p = next(p for p in PRED["pastes"] if Path(p["file"]).stem == name)
    f = {e["id"]: e["fitted"]["load"] for e in p["experiments"]}
    return split(rows) if p["block"] == 6 else steady(name, rows, f)


def steady(name: str, rows: dict, f: dict) -> tuple[dict, list[str]]:
    D1.intervals(rows, set())
    kappa = scale(usable(rows, "P:value"))
    bad = ([] if null_ok(usable(rows, "F3-AA"), 12) else ["F3-AA too wide or too far from 0"]) + \
        ([] if kappa else ["P:value failed"])
    ids = [k for k in f if k not in ("P:value", "F3-AA")] + (["clock - global"] if name.startswith("Y2") else [])
    if bad:
        return {k: ("INCONCLUSIVE", None, "") for k in ids}, bad
    out = {"kappa": ("", kappa, "")}
    for k in ids:
        row = usable(rows, k)
        if k == "clock - global":
            out[k] = clock_against_global(rows, kappa)
        elif row is None:
            out[k] = ("INCONCLUSIVE", None, "")
        elif k in ENTITY + CONDITION:
            r = ratio(row, kappa, f[k])
            out[k] = (judge(r), r, "of the predicted load")
        elif k == "W:stand120":
            r = ratio(row, kappa)
            say = (f"standing effects cost nothing resolved, under {STAND_LIMIT:g} for {STAND}" if max(-r["lo"], r["hi"]) < STAND_LIMIT
                   else "standing effects COST LOAD, which the table lacks" if r["lo"] > 0 else "not resolved")
            out[k] = (say, r, f"load for {STAND}")
        elif k == "W:c_distance":
            r = ratio(row, kappa, DISTANCES)
            say = ("unchanged distances cost load" if r["lo"] > 0 else "no cost resolved")
            out[k] = (f"{say}; one price a call: {judge(ratio(row, kappa, DISTANCE_PER_CALL))}", r,
                      "load per 1000 Distance Between a second, if checked every tick")
        elif k == "W:literal":
            r = ratio(row, kappa, SPLIT_LITERAL)
            say = "a literal costs less than a read" if r["lo"] > 0 else "a literal costs more" if r["hi"] < 0 else "no difference resolved"
            out[k] = (f"{say}; the split's figure: {judge(r)}", r, "of the split's figure")
        else:  # W:barhud4: no price to test, so the price it implies
            r = ratio(row, kappa)
            out[k] = ("priced", interval((r["mean"] - f[k]) / 0.25, r["se"] / 0.25, r["df"]), "load per 1000 pairs a second")
    return out, []


def clock_against_global(rows: dict, kappa: dict) -> tuple[str, dict | None, str]:
    a, b = usable(rows, "W:c_clock"), usable(rows, "W:c_global")
    if not a or not b:
        return "INCONCLUSIVE", None, ""
    d = interval(a["mean"] - b["mean"], math.hypot(a["se"], b["se"]), min(a["df"], b["df"]))
    r = ratio(d, kappa, SPLIT_CLOCK)
    say = "a clock read costs more" if r["lo"] > CLOCK_MIN else "a clock read costs less" if r["hi"] < 0 else "no difference resolved"
    return f"{say}; the split's figure: {judge(r)}", r, "of the split's figure"


def split(rows: dict) -> tuple[dict, list[str]]:
    pv, aa, timing = (pooled(rows, k) for k in ("P:value", "F3-AA", "W:timing"))
    kappa = scale(pv)
    ids, bad = ("W:eff_cd", "W:eff_rm"), []
    if not null_ok(aa, 6):
        bad.append("F3-AA too wide or too far from 0")
    if kappa is None or timing is None:
        bad.append("P:value or W:timing failed")
        return {k: ("INCONCLUSIVE", None, "") for k in ids}, bad
    share = ratio(timing, pv, TIMED_WORK)
    if share["lo"] < SHARE_MIN:
        bad.append(f"the sampled 2 s held {share['mean']:.2f} [{share['lo']:.2f}, {share['hi']:.2f}] of the timed work")
    out = {"kappa": ("", kappa, ""), "share": ("", share, "of the timed work seen")}
    if bad:
        return {**out, **{k: ("INCONCLUSIVE", None, "") for k in ids}}, bad
    # The timed P:value over its usual figure holds both the sitting's scale and the share seen.
    seen = ratio(timing, {"mean": PV_REF, "se": PV_SE, "df": 99}, TIMED_WORK)
    h = PRED["split"]
    cd, rm = pooled(rows, "W:eff_cd"), pooled(rows, "W:eff_rm")
    out["W:eff_cd"] = out["W:eff_rm"] = ("INCONCLUSIVE", None, "")
    if cd:
        r = ratio(cd, seen, h["all in the create"])
        more = "the create costs more" if r["lo"] > 0 else "the destroy costs more" if r["hi"] < 0 else "neither costs more"
        out["W:eff_cd"] = (f"{more}; the table's rule, all in the create: {judge(r)}", r, "of the all-in-the-create figure")
    if rm:
        r = ratio(rm, seen, h["rate"])
        say = "a destroy that removes costs more" if r["lo"] > 0 else "a destroy that finds nothing costs more" if r["hi"] < 0 \
            else "no difference resolved"
        out["W:eff_rm"] = (say, r, "load per 1000 removals a second")
    return out, []


def overall(got: dict[str, str], ids: tuple[str, ...]) -> str:
    v = [got.get(k, "INCONCLUSIVE") for k in ids]
    if "FALSIFIED" in v:
        return "FALSIFIED by " + ", ".join(k for k, s in zip(ids, v) if s == "FALSIFIED")
    if all(s == "supported" for s in v):
        return f"supported on independent data, to within {MARGIN[0]} to {MARGIN[1]} times"
    return "not contradicted" if "INCONCLUSIVE" not in v else "inconclusive"


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print(__doc__)
        return 2
    names = {Path(p["file"]).stem for p in PRED["pastes"]}
    data = D1.parse(Path(argv[0]), {e["id"] for p in PRED["pastes"] for e in p["experiments"]})
    got: dict[str, str] = {}
    for name, rows in data.items():
        if name not in names:
            raise SystemExit(f"paste {name}: not one of {', '.join(sorted(names))}")
        out, bad = decide(name, rows)
        print(f"\n## {name}: " + ("INCONCLUSIVE: " + "; ".join(bad) if bad else "valid"))
        for k, (verdict, r, unit) in out.items():
            got[k] = verdict
            num = f"{r['mean']:8.3f} [{r['lo']:.3f}, {r['hi']:.3f}] {unit}" if r else ""
            print(f"{k:15} {num}{': ' if r and verdict else ''}{verdict}")
    print("\n## Entity prices: " + overall(got, ENTITY))
    print("## Condition price (one for every node): " + overall(got, CONDITION))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
