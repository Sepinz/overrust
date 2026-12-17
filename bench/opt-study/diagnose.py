#!/usr/bin/env python3
"""Black-box diagnosis of measure.py's behaviour differences, for the corpus
too: for each program it compiles the default build, round-trips it, and
for each prototype that changes it, reports only the KIND of the first
difference against the round trip (stop reason, number of effects, the
catalog name of the first differing effect's action, or that a variable
differs) and whether the round trip itself behaves as the compiled text.
No program text, name or value is printed; programs get an anonymous index.

  python -I diagnose.py --overrust RC5 --study EXE --scratch DIR [--sets corpus]
"""
from __future__ import annotations

import argparse
import json
import shutil
import sys
from collections import Counter
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import measure as M  # noqa: E402

VARIANTS = ["dead-vars", "dead-vars-chase", "zero-vars", "const-settings", "inline-subs"]


def simj(exe, f, world):
    argv = [exe, "simulate", str(f), "--json", "-q"]
    if world != "default":
        argv += ["--scenario", world]
    r = M.run(argv)
    return json.loads(r.stdout) if r and r.returncode == 0 else None


def first_diff(a, b) -> str:
    if a is None or b is None:
        return "no-run"
    if json.dumps(a["stop"]) != json.dumps(b["stop"]):
        return "stop"
    ea, eb = a["effects"], b["effects"]
    for x, y in zip(ea, eb):
        if (x["tick"], x["action"], json.dumps(x["args"], sort_keys=True)) != \
           (y["tick"], y["action"], json.dumps(y["args"], sort_keys=True)):
            same_action = x["action"] == y["action"]
            return f"effect:{x['action']}" + ("(args)" if same_action else f"->{y['action']}")
    if len(ea) != len(eb) or a["effects_total"] != b["effects_total"]:
        return "effect-count"
    ga = {g["name"]: g["value"] for g in a["globals"]}
    gb = {g["name"]: g["value"] for g in b["globals"]}
    if any(ga.get(k) != v for k, v in gb.items()):
        return "global-value"
    pa = {(p["player"], x["name"]): x["value"] for p in a["player_variables"] for x in p["variables"]}
    pb = {(p["player"], x["name"]): x["value"] for p in b["player_variables"] for x in p["variables"]}
    if any(pa.get(k) != v for k, v in pb.items()):
        return "player-value"
    return "same"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--overrust", required=True)
    ap.add_argument("--study", required=True)
    ap.add_argument("--scratch", required=True)
    ap.add_argument("--sets", default="corpus")
    a = ap.parse_args()
    exe, study = str(Path(a.overrust).resolve()), str(Path(a.study).resolve())
    progs = {}
    for s in a.sets.split(","):
        progs.update({"public": M.public_files, "workloads": M.workload_files, "corpus": M.corpus_files}[s]())
    w = Path(a.scratch)
    w.mkdir(parents=True, exist_ok=True)
    tally = Counter()
    try:
        for i, (k, f) in enumerate(sorted(progs.items())):
            ow, rt = w / "d.ow", w / "rt.ow"
            r = M.run([exe, "compile", str(f), "-q", "-o", str(ow)], cwd=f.parent)
            if r is None or r.returncode != 0:
                continue
            M.run([study, "proto", "roundtrip", str(ow), str(rt)])
            ident = ow.read_bytes() == rt.read_bytes()
            sa = M.summary(M.stats(exe, ow, []))
            sb = M.summary(M.stats(exe, rt, []))
            rt_diff = [first_diff(simj(exe, ow, x), simj(exe, rt, x)) for x in M.WORLDS] if not ident else []
            line = {"i": i, "rt_identical": ident, "rt_elements_delta": sb["elements"] - sa["elements"],
                    "rt_behaviour": sorted(set(rt_diff)) if rt_diff else ["same"]}
            base = None
            for v in VARIANTS:
                out = w / "p.ow"
                rep = json.loads(M.run([study, "proto", v, str(rt), str(out)]).stdout)
                if not rep:
                    continue
                if base is None:
                    base = {x: simj(exe, rt, x) for x in M.WORLDS}
                d = sorted({first_diff(base[x], simj(exe, out, x)) for x in M.WORLDS})
                if d != ["same"]:
                    line[v] = d
                    line[v + ":stop"] = sorted({json.dumps((base[x] or {}).get("stop")) + " / "
                                                + json.dumps((base[x] or {}).get("clipped", {}).get("cap"))
                                                for x in M.WORLDS})
                    line[v + ":kinds"] = {k: n for k, n in rep.items() if ":kind:" in k}
                    tally.update(f"{v}:{x}" for x in d)
            if not ident or any(v in line for v in VARIANTS):
                print(json.dumps(line), flush=True)
    finally:
        shutil.rmtree(w, ignore_errors=True)
    print(json.dumps(dict(tally)))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
