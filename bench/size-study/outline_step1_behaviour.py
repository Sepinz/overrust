#!/usr/bin/env python3
"""Does `--goal size` (with outline) do what the default goal does, in the
simulator? Runs `overrust simulate --json` for each program under both
goals in four worlds and compares in memory: the effects (tick, action,
arguments), the final global and player variables, and the stop reason.
Prints counts only: no output of a program is printed, written or kept, and
the licensed corpus is passed by path.

Limitation: `simulate --scenario NAME` also sets the scenarios the default
goal's profile-guided decisions use (hoisting), so in the four named worlds
the default build is not the shipped default (which profiles skirmish, full
and brawl). The fifth world, the default one (no `--scenario`), runs the
shipped default build on both sides. Compiling once and simulating the
compiled text in each world would avoid this, but writes a licensed program's
compiled output to disk, which the black-box rule does not allow.

  PYTHONDONTWRITEBYTECODE=1 python outline_step1_behaviour.py --overrust EXE [--seconds 10]
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import outline_step1 as o  # noqa: E402

WORLDS = [None, "duel", "skirmish", "full", "brawl"]  # None: the default world


def key(j: dict):
    """What a program did, without where in the source or the wording."""
    fx = [(e["tick"], e["action"], json.dumps(e["args"], sort_keys=True)) for e in j["effects"]]
    return (fx, j["effects_total"], json.dumps(j["globals"], sort_keys=True),
            json.dumps(j["player_variables"], sort_keys=True), json.dumps(j["stop"], sort_keys=True))


def run(exe: str, f: Path, flags: list[str], world: str, seconds: str):
    world_flags = ["--scenario", world] if world else []
    r = subprocess.run([exe, "simulate", str(f), "-q", "--json", "--limit", "100000000", *world_flags,
                        "--seconds", seconds, *flags], capture_output=True, cwd=f.parent, timeout=900)
    if r.returncode != 0:
        return None
    try:
        return json.loads(r.stdout)
    except json.JSONDecodeError:
        return None


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--overrust", required=True)
    ap.add_argument("--seconds", default="10")
    ap.add_argument("-j", type=int, default=4)
    a = ap.parse_args()
    progs = o.programs()

    def one(k):
        _, f = progs[k]
        verdicts = []
        for w in WORLDS:
            x = run(a.overrust, f, [], w, a.seconds)
            y = run(a.overrust, f, ["--goal", "size"], w, a.seconds)
            if x is None or y is None:
                verdicts.append("no-run")
            elif x["stop"] != y["stop"]:
                verdicts.append("stop")
            else:
                verdicts.append("same" if key(x) == key(y) else "differ")
        return k, verdicts

    with ThreadPoolExecutor(a.j) as ex:
        res = dict(ex.map(one, progs))
    for s in ["workloads", "corpus", "examples", "size-examples"]:
        rows = [v for k, v in res.items() if progs[k][0] == s]
        ran = [v for v in rows if "no-run" not in v]
        print(f"{s}: {len(rows)} programs, {len(ran)} ran in all {len(WORLDS)} worlds; "
              f"same in every world: {sum(all(x == 'same' for x in v) for v in ran)}; "
              f"differ: {sum('differ' in v for v in ran)}; stopped differently: {sum('stop' in v for v in ran)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
