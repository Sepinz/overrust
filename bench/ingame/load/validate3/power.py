"""Power of every decision rule of the third validation set, by simulation through decode.py itself.

    python bench/ingame/load/validate3/power.py [--sims 2000]

Noise, from the validation sitting of 2026-12-13: the pair differences of 16 s blocks (6 samples kept)
have an s.d. of 0.73 in its three pastes; a block that keeps n samples gets 0.73 x sqrt(6 / n). On top,
each paste has a scale common to all its rows (s.d. 12.4%, which kappa removes) and each test one of its
own (s.d. 4%, the spread of P:value between pastes; 12.4% in the column `apart`, where a class
does not share the sitting's scale with P:value and kappa cannot remove it). Writes nothing.
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

sys.dont_write_bytecode = True
import numpy as np  # noqa: E402

import decode as D  # noqa: E402

PAIR_SD = 0.73
KEPT = {12: 4, 6: 1}
PASTES = {Path(p["file"]).stem: p for p in D.PRED["pastes"]}
BLOCK_PAIRS = [(0, 1), (3, 2), (4, 5), (7, 6)]


def sitting(rng, name: str, truth: dict[str, float], own: float) -> dict:
    """Rows of one paste whose tests have the true loads `truth` (by id without the round)."""
    p = PASTES[name]
    sd = PAIR_SD * np.sqrt(6 / KEPT[p["block"]])
    common = np.exp(rng.normal(0, 0.124))
    mine = {}
    rows = {}
    for e in p["experiments"]:
        base = e["id"].split(".")[0]
        s = mine.setdefault(base, common * np.exp(rng.normal(0, 0.0 if base in ("P:value", "W:timing") else own)))
        d = truth.get(base, 0.0) * s + rng.normal(0, sd, 4)
        rows[e["id"]] = {"diffs": [float(x) for x in d], "stopped": False}
    return rows


def rate(name: str, truth: dict, want, sims: int, own: float, seed: int = 1) -> float:
    rng = np.random.default_rng(seed)
    return float(np.mean([want(D.decide(name, sitting(rng, name, truth, own))[0]) for _ in range(sims)]))


def fitted(name: str) -> dict[str, float]:
    t = {e["id"].split(".")[0]: e["fitted"]["load"] for e in PASTES[name]["experiments"]}
    return {**t, "P:value": D.PV_REF}


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--sims", type=int, default=2000)
    n = ap.parse_args().sims

    def line(label: str, name: str, truth: dict, want) -> None:
        a, b = (rate(name, {**fitted(name), **truth}, want, n, own) for own in (0.04, 0.124))
        print(f"| {label} | {a:.0%} | {b:.0%} |")

    head = "| truth and verdict | power | apart |\n|---|---|---|"
    f1, f2 = fitted("Y1-entities"), fitted("Y2-conditions")
    print(f"P:value reference {D.PV_REF:.2f}, s.e. {D.PV_SE:.2f}; split's figures: literal {D.SPLIT_LITERAL:.2f}, clock "
          f"{D.SPLIT_CLOCK:.2f}\n\n### Validity\n\n" + head)
    for name in PASTES:
        line(f"{name}: valid", name, {}, lambda o: "INCONCLUSIVE" not in [v[0] for v in o.values()])
    print("\n### Y1: each entity test\n\n" + head)
    for k in D.ENTITY:
        for x, v in ((1, "supported"), (0.8, "supported"), (1.2, "supported"), (0.6, "FALSIFIED"), (1.6, "FALSIFIED")):
            line(f"{k}, price x{x}: {v}", "Y1-entities", {k: f1[k] * x}, lambda o, k=k, v=v: o[k][0] == v)
    for x in (1, 0.8, 1.2, 0.6, 1.6):
        truth = {k: f1[k] * x for k in D.ENTITY}
        line(f"all five, prices x{x}: supported", "Y1-entities", truth, lambda o: all(o[k][0] == "supported" for k in D.ENTITY))
        line(f"all five, prices x{x}: any falsified", "Y1-entities", truth, lambda o: any(o[k][0] == "FALSIFIED" for k in D.ENTITY))
    for x in (0, 2, 3, 5):
        line(f"W:stand120, true cost {x}: reported as a cost", "Y1-entities", {"W:stand120": x}, lambda o: "COST" in o["W:stand120"][0])
    line("W:stand120, true cost 0: reported as under 2", "Y1-entities", {"W:stand120": 0}, lambda o: "nothing" in o["W:stand120"][0])
    print("\n### Y2: each condition and value test\n\n" + head)
    like = {"W:c_clock": 17.7, "W:c_global": 8.9, "W:c_position": 8.5}  # the split fit's prices
    for k in D.CONDITION:
        line(f"{k}, the table's one price: supported", "Y2-conditions", {}, lambda o, k=k: o[k][0] == "supported")
        line(f"{k}, the split's price ({like[k]:g} against {f2[k]:.1f}): falsified", "Y2-conditions", like,
             lambda o, k=k: o[k][0] == "FALSIFIED")
    for x in (0, 0.5, 1):
        line(f"clock - global, {x} x the split's figure: a clock read costs more", "Y2-conditions",
             {"W:c_global": 8.9, "W:c_clock": 8.9 + x * D.SPLIT_CLOCK}, lambda o: "costs more" in o["clock - global"][0])
        line(f"W:literal, {x} x the split's figure: a literal costs less", "Y2-conditions", {"W:literal": x * D.SPLIT_LITERAL},
             lambda o: "costs less" in o["W:literal"][0])
    line("W:literal, the split's figure: supported", "Y2-conditions", {"W:literal": D.SPLIT_LITERAL},
         lambda o: o["W:literal"][0].endswith("supported"))
    line("clock - global, the split's figure: supported", "Y2-conditions", like, lambda o: o["clock - global"][0].endswith("supported"))
    for label, x in (("nothing", 0.0), ("one price a call", D.DISTANCE_PER_CALL), ("one price a node, 0.12", 6.9)):
        line(f"W:c_distance costs {label}: cost found", "Y2-conditions", {"W:c_distance": x}, lambda o: "distances cost" in o["W:c_distance"][0])
        line(f"W:c_distance costs {label}: one price a call supported", "Y2-conditions", {"W:c_distance": x},
             lambda o: o["W:c_distance"][0].endswith("supported"))
    print("\n### Y3: create against destroy, by the share of the timed work the sample sees\n\n" + head)
    h = D.PRED["split"]
    for a in (1, 0.8, 0.6, 0.45):
        def y3(cd: float, rm: float, a=a) -> dict:
            return {"W:timing": a * D.PV_REF * D.TIMED_WORK, "W:eff_cd": a * cd, "W:eff_rm": a * rm}
        line(f"share {a}: inconclusive", "Y3-create-destroy", y3(h["all in the create"], 0), lambda o: o["W:eff_cd"][0] == "INCONCLUSIVE")
        line(f"share {a}, all in the create: supported", "Y3-create-destroy", y3(h["all in the create"], 0),
             lambda o: o["W:eff_cd"][0].endswith(": supported"))
        line(f"share {a}, all in the removal: create rule falsified", "Y3-create-destroy",
             y3(h["all in the removal"], -h["all in the removal"]), lambda o: "FALSIFIED" in o["W:eff_cd"][0])
        line(f"share {a}, half and half: create rule falsified", "Y3-create-destroy",
             y3((h["all in the create"] + h["all in the removal"]) / 2, 5), lambda o: "FALSIFIED" in o["W:eff_cd"][0])
        line(f"share {a}, half in the removal: eff_rm finds it", "Y3-create-destroy", y3(0, 5), lambda o: "removes costs more" in o["W:eff_rm"][0])


if __name__ == "__main__":
    main()
