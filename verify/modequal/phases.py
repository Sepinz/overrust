"""Simulated work of a mode by phase: warmup, active play and the full session, each with explicit bounds.

`cost --seconds N` reports a mean over 0..N. A short run of a mode with a warmup measures the warmup only
(Lightline at 10 s: its 15 s warmup), and a long run blends play with the pauses and the quiet after the match.
This runs `cost` once per phase boundary and differences the cumulative totals, so each figure covers one
stated window:

    python -I phases.py --overrust BIN --mode main.ovr --bounds 15,255,521 [--scenarios skirmish,full]

The first bound ends the warmup, the second ends active play (the first round's clock), and the last ends the
session. Every row names its window in seconds. Work is the registered measure, actions + 0.25 x (values +
condition values), on-change-strict, per second of the window. The fitted load (fitted-2026-12-13, opt-in,
experimental, NOT validated on independent data) is shown beside it as a point only; its intervals do not
carry over to a differenced window.
"""

import argparse
import json
import subprocess
import sys

MODEL = "on-change-strict"
WEIGHT = 0.25
FITTED = "fitted-2026-12-13"
NAMES = ("warmup", "active play", "full session")


def units(w):
    return w["action"] + WEIGHT * (w["value"] + w["condition_value"])


def run_cost(binary, mode, scenario, seconds, timeout):
    cmd = [binary, "cost", mode, "--json", "--scenario", scenario, "--seconds", str(seconds), "--prices", FITTED]
    out = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, check=False)
    if out.returncode != 0:
        raise SystemExit(f"cost failed ({out.returncode}): {' '.join(cmd)}\n{out.stderr[-2000:]}")
    s = json.loads(out.stdout)["scenarios"][0]
    if s.get("clipped", {}).get("clipped"):
        raise SystemExit(f"{scenario} at {seconds} s was clipped by a simulator cap: no rate")
    t = s["seconds"]
    load = (s.get("load_estimate") or {}).get("models", {}).get(MODEL, {}).get("load")
    return {"seconds": t, "work": units(s["per_second"][MODEL]) * t,
            "load": None if load is None else load * t, "waiting": s.get("waiting") or []}


def windows(points):
    """points: cumulative totals at 0 < b1 < b2 < b3. Returns warmup, play and session windows."""
    zero = {"seconds": 0.0, "work": 0.0, "load": 0.0}
    spans = [(zero, points[0]), (points[0], points[1]), (zero, points[2])]
    rows = []
    for name, (a, b) in zip(NAMES, spans):
        dt = b["seconds"] - a["seconds"]
        load = None if a["load"] is None or b["load"] is None else (b["load"] - a["load"]) / dt
        rows.append({"phase": name, "from": round(a["seconds"], 3), "to": round(b["seconds"], 3),
                     "work_per_s": round((b["work"] - a["work"]) / dt, 1),
                     "fitted_load": None if load is None else round(load, 2)})
    return rows


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--overrust", required=True)
    ap.add_argument("--mode", required=True)
    ap.add_argument("--bounds", required=True, help="end of warmup, end of active play, end of session (s)")
    ap.add_argument("--scenarios", default="skirmish,duel,full,brawl,bots")
    ap.add_argument("--timeout", type=int, default=600)
    ap.add_argument("--json", action="store_true")
    a = ap.parse_args(argv)
    bounds = [float(x) for x in a.bounds.split(",")]
    if len(bounds) != 3 or not 0 < bounds[0] < bounds[1] <= bounds[2]:
        raise SystemExit("--bounds wants three increasing seconds: warmup end, play end, session end")
    out = []
    for sc in a.scenarios.split(","):
        pts = [run_cost(a.overrust, a.mode, sc, b, a.timeout) for b in bounds]
        out.append({"scenario": sc, "rows": windows(pts),
                    "waiting_at_bounds": [p["waiting"] for p in pts]})
    if a.json:
        print(json.dumps({"bounds": bounds, "model": MODEL, "fitted": FITTED, "scenarios": out}, indent=1))
        return 0
    print(f"| Scenario | Phase | Window (s) | Work/s (registered, {MODEL}) | Fitted load ({FITTED}, secondary) |")
    print("|---|---|---|---|---|")
    for s in out:
        for r in s["rows"]:
            fl = "-" if r["fitted_load"] is None else f"{r['fitted_load']:.2f}"
            print(f"| {s['scenario']} | {r['phase']} | {r['from']:g} to {r['to']:g} | {r['work_per_s']:.1f} | {fl} |")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
