"""Decode a validation sitting against the pre-registered predictions (predictions.json).

    python bench/ingame/load/validate/decode.py results.txt

Input: the screen lines of each paste, transcribed as for verify/load/decode.py, each paste's
lines after a `paste: V1-actions` line (P:value and F3-AA appear in every paste):

    paste: V1-actions
    P:value n=3200 | 23.4 36.2 36.0 23.1 | 23.0 35.9 36.5 23.7 | d 12.9
    V:act_vm | 30.1 31.0 30.8 30.2 | 30.0 30.9 31.1 30.3 | d 0.8

An entry is a number, `-` (not run) or `x` (a block you marked as disturbed: its pair is
dropped); `d STOPPED` is a guard stop. `#` starts a note. verify/load/decode.py cannot read
these ids (parse.py knows only experiments.py's), so this script applies the same method:
pairs (A,B), (B,A), (A,B), (B,A) of A B B A A B B A; a t-interval on the pairs; the pooled s of
the paste's noise group when it has 6 residuals or more, the experiment's own s (df k - 1) when
that is over twice the pooled s or there is no pool. The verdicts are the rules of
PREDICTIONS.md, written here before any data.
"""
from __future__ import annotations

import json
import math
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
PAIRS = [(0, 1), (3, 2), (4, 5), (7, 6)]
T95 = {1: 12.706, 2: 4.303, 3: 3.182, 4: 2.776, 5: 2.571, 6: 2.447, 7: 2.365, 8: 2.306, 9: 2.262, 10: 2.228,
       12: 2.179, 15: 2.131, 20: 2.086, 30: 2.042}
BAND = math.exp(1.96 * 0.124)  # the table's session band, x/÷ 1.27


def t95(df: int) -> float:
    return T95.get(df) or T95[max(k for k in T95 if k <= df)]


def parse(path: Path, known: set[str]) -> dict[str, dict[str, dict]]:
    out: dict[str, dict[str, dict]] = {}
    paste = None
    for no, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        if line.lower().startswith("paste:"):
            paste = line.split(":", 1)[1].strip()
            out.setdefault(paste, {})
            continue
        cells = [c.strip() for c in line.split("|")]
        ident = cells[0].split()[0] if cells[0] else ""
        if ident not in known:
            continue
        if paste is None or len(cells) != 4 or not cells[3].startswith("d"):
            raise SystemExit(f"line {no}: want `id | 4 entries | 4 entries | d X` after a `paste:` line")
        vals = (cells[1] + " " + cells[2]).replace("−", "-").split()
        if len(vals) != 8:
            raise SystemExit(f"line {no}: {len(vals)} entries, want 8")
        v = [None if s in ("-", "x", "?") else float(s) for s in vals]
        diffs = [v[b] - v[a] for a, b in PAIRS if v[a] is not None and v[b] is not None]
        out[paste][ident] = {"diffs": diffs, "stopped": "STOP" in cells[3].upper()}
    return out


def intervals(rows: dict[str, dict], bots: set[str]) -> None:
    """Fill mean, se, df, lo, hi, noisy for each experiment of one paste."""
    for group in (False, True):
        members = [k for k in rows if (k in bots) == group and len(rows[k]["diffs"]) >= 2]
        res = [d - sum(rows[k]["diffs"]) / len(rows[k]["diffs"]) for k in members for d in rows[k]["diffs"]]
        dfp = sum(len(rows[k]["diffs"]) - 1 for k in members)
        sp = math.sqrt(sum(r * r for r in res) / dfp) if dfp >= 6 else None
        for k in members:
            d = rows[k]["diffs"]
            n, m = len(d), sum(d) / len(d)
            s = math.sqrt(sum((x - m) ** 2 for x in d) / (n - 1))
            use_own = sp is None or s > 2 * sp
            ss, df = (s, n - 1) if use_own else (sp, dfp)
            half = t95(df) * ss / math.sqrt(n)
            rows[k].update(mean=m, se=ss / math.sqrt(n), df=df, lo=m - half, hi=m + half, noisy=use_own and sp is not None)


def window(c: float, lo: float, hi: float, r: float) -> tuple[float, float]:
    return min(lo, c - r), max(hi, c + r)


def judge(e: dict, row: dict, r: float, kappa: float) -> dict:
    f, g = e["fitted"], e["registered"]
    fw = window(kappa * f["load"], kappa * min(f["low"], f["bound_low"]), kappa * max(f["high"], f["bound_high"]), r)
    rw = window(kappa * g["load"], kappa * g["low"], kappa * g["high"], r)
    m = row["mean"]
    inf, inr = fw[0] <= m <= fw[1], rw[0] <= m <= rw[1]
    verdict = ("fitted supported" if inf and not inr else "registered supported" if inr and not inf else
               "both consistent: not discriminating" if inf else "neither model")
    falsified = row["hi"] < fw[0] or row["lo"] > fw[1]
    return {"fw": fw, "rw": rw, "verdict": verdict,
            "fitted": ("FALSIFIED (CI outside the fitted window, " + ("above" if row["lo"] > fw[1] else "below") + ")")
            if falsified else "not falsified"}


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print(__doc__)
        return 2
    pred = json.loads((HERE / "predictions.json").read_text(encoding="utf-8"))
    by_paste = {Path(p["file"]).stem: p for p in pred["pastes"]}
    known = {e["id"] for p in pred["pastes"] for e in p["experiments"]}
    data = parse(Path(argv[0]), known)
    found: dict[str, tuple] = {}
    for name, rows in data.items():
        p = by_paste.get(name)
        if p is None:
            raise SystemExit(f"paste {name}: not in predictions.json ({', '.join(by_paste)})")
        exps = {e["id"]: e for e in p["experiments"]}
        bots = {k for k, e in exps.items() if e.get("bots")}
        intervals(rows, bots)
        print(f"\n## {name}")
        aa, pv = rows.get("F3-AA"), rows.get("P:value")
        bad = []
        if not aa or "mean" not in aa or aa["stopped"]:
            bad.append("F3-AA not run")
        elif aa["lo"] > 0 or aa["hi"] < 0:
            bad.append(f"F3-AA {aa['mean']:+.2f} [{aa['lo']:+.2f}, {aa['hi']:+.2f}] excludes 0")
        kappa = 1.0
        if not pv or "mean" not in pv or pv["stopped"] or pv["lo"] <= 0:
            bad.append("P:value failed (not run, stopped, or its CI reaches 0)")
        else:
            kappa = pv["mean"] / exps["P:value"]["fitted"]["load"]
            if not (1 / BAND <= kappa <= BAND):
                print(f"P:value scale {kappa:.2f} is outside the table's session band (x/÷{BAND:.2f}): "
                      "the scaled verdicts are primary for this paste")
        print(f"controls: P:value scale kappa = {kappa:.3f}; " + ("INCONCLUSIVE paste: " + "; ".join(bad) if bad else
                                                                    "valid (F3-AA includes 0, P:value positive)"))
        for k, e in exps.items():
            if k in ("P:value", "F3-AA"):
                continue
            row = rows.get(k)
            r = pred["resolution"]["bots" if e.get("bots") else "loops"]
            if not row or "mean" not in row or row["stopped"] or len(row["diffs"]) < 3:
                print(f"{k:16} INCONCLUSIVE: " + ("guard stop" if row and row["stopped"] else "fewer than 3 pairs"))
                continue
            a, b = judge(e, row, r, 1.0), judge(e, row, r, kappa)
            print(f"{k:16} {row['mean']:+7.2f} [{row['lo']:+.2f}, {row['hi']:+.2f}] df {row['df']}"
                  f"{' noisy' if row['noisy'] else ''} | fitted {e['fitted']['load']:+.2f} window "
                  f"[{a['fw'][0]:+.2f}, {a['fw'][1]:+.2f}] | registered {e['registered']['load']:+.2f} window "
                  f"[{a['rw'][0]:+.2f}, {a['rw'][1]:+.2f}] | {a['verdict']}; fitted {a['fitted']}"
                  f" | scaled: {b['verdict']}; fitted {b['fitted']}" + ("  (paste inconclusive)" if bad else ""))
            found[k] = (row, kappa, not bad)
    derived(found, pred)
    return 0


def combo(found: dict, terms: list[tuple[str, float]]) -> str:
    if not all(k in found and found[k][2] for k, _ in terms):
        return "not available (a term is missing or its paste is inconclusive)"
    m = sum(c * found[k][0]["mean"] / found[k][1] for k, c in terms)
    se = math.sqrt(sum((c * found[k][0]["se"] / found[k][1]) ** 2 for k, c in terms))
    df = min(found[k][0]["df"] for k, _ in terms)
    h = t95(df) * se
    return f"{m:+.2f} [{m - h:+.2f}, {m + h:+.2f}] (scaled by each paste's P:value): " + \
        ("includes 0: linear" if m - h <= 0 <= m + h else "excludes 0: NOT linear")


def derived(found: dict, pred: dict) -> None:
    lam = 0.06393984251998087 * 62.5 / 1000  # load per value a tick
    print("\n## Pre-registered derived results")
    print("dose, actions: lit3000 - 3 x lit1000 = " + combo(found, [("V:act_lit3000", 1), ("V:act_lit1000", -3)]))
    print("dose, HUD text: hud9 - 9/4 x hud4 = " + combo(found, [("V:hud9", 1), ("V:hud4", -2.25)]))
    if all(k in found and found[k][2] for k in ("V:act_vm", "V:act_rm")):
        # In values an action (one action-side value = 1, P:value's read/add mix):
        # vm = r_action + (r_read - r_add) / 2 and rm = r_action - r_add. With reads and adds priced
        # alike (both 1), each gives r_action: vm, and rm + 1. vm - rm = (r_read + r_add) / 2 = 1
        # whatever the split, so vm - rm - 1 is an additivity check, not a third equation.
        def per_action(k: str, n: int) -> tuple[float, float, int]:
            row, kap = found[k][0], found[k][1]
            return row["mean"] / kap / (n * lam), row["se"] / kap / (n * lam), row["df"]
        (vm, sv, dv), (rm, sr, dr) = per_action("V:act_vm", 1792), per_action("V:act_rm", 1344)
        for label, m, se, df in (("r_action from vm", vm, sv, dv), ("r_action from rm (+1)", rm + 1, sr, dr),
                                 ("additivity vm - rm - 1", vm - rm - 1, math.hypot(sv, sr), min(dv, dr))):
            h = t95(df) * se
            print(f"{label}: {m:+.2f} [{m - h:+.2f}, {m + h:+.2f}] values (fit: action -0.15 [-0.54, +0.24]; "
                  f"registered: 4)")
    by_id = {e["id"]: e for p in pred["pastes"] for e in p["experiments"]}
    for k in ("V:cx_tables", "V:cx_logic", "V:cx_players"):
        if k in found and found[k][2]:
            d, f, g = found[k][0]["mean"] / found[k][1], by_id[k]["fitted"]["load"], by_id[k]["registered"]["load"]
            print(f"composite {k}: D/kappa {d:+.2f}; fitted {f:+.2f} (off by {d - f:+.2f}), registered {g:+.2f} "
                  f"(off by {d - g:+.2f}): {'fitted' if abs(d - f) < abs(d - g) else 'registered'} closer")
    for k in ("V:iwt4", "V:effect4", "V:icon4", "V:beam4"):
        if k in found and "V:hud4" in found and found[k][2] and found["V:hud4"][2]:
            ratio = (found[k][0]["mean"] / found[k][1]) / (found["V:hud4"][0]["mean"] / found["V:hud4"][1])
            print(f"kind ratio {k} / V:hud4 = {ratio:.2f} (scaled by each paste's P:value)")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
