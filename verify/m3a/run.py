"""Run the M3-a adversarial cases against one compiler.

    python -I run.py --overrust BIN --out DIR [--goals default,size,no-opt] [--scaling] [--seconds 10]

For each case: write the Workshop text, `check` it, compile it under each goal (timed), read elements,
actions, rules and subroutines with `stats`, and `compare` the original text with each build in every world
(all,bots). A build that behaves differently is a FAIL with compare's first difference. Work per second
(registered units, on-change-strict) comes from `cost --seconds N` on each build, with the window stated.
"""

import argparse
import json
import re
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import cases as C  # noqa: E402

GOALS = {"default": [], "size": ["--goal", "size"], "no-opt": ["--no-opt"], "speed": ["--goal", "speed"]}
MODEL = "on-change-strict"


def run(cmd, timeout):
    t = time.perf_counter()
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, check=False)
    except subprocess.TimeoutExpired:
        return None, timeout, "timeout"
    return p, time.perf_counter() - t, None


def units(w):
    return w["action"] + 0.25 * (w["value"] + w["condition_value"])


def one(binary, name, text, out, goals, seconds, timeout):
    d = out / name
    d.mkdir(parents=True, exist_ok=True)
    src = d / "case.ow"
    src.write_text(text, encoding="utf-8", newline="\n")
    row = {"case": name, "goals": {}}
    p, _, err = run([binary, "check", str(src)], timeout)
    row["check"] = "timeout" if err else ("ok" if p.returncode == 0 else p.stderr.strip()[-400:])
    if row["check"] != "ok":
        return row
    for g in goals:
        build = d / f"{g}.ow"
        p, dt, err = run([binary, "compile", str(src), "-o", str(build), *GOALS[g]], timeout)
        r = {"compile_s": round(dt, 3)}
        if err or p.returncode != 0 or not build.exists():
            r["error"] = err or p.stderr.strip()[-600:]
            row["goals"][g] = r
            continue
        defs = re.findall(r"event\s*\{\s*Subroutine;\s*(\w+);", build.read_text(encoding="utf-8"))
        dup = sorted({x for x in defs if defs.count(x) > 1})
        if dup:
            r["duplicate_subroutine_rules"] = dup  # the game refuses this at import
        p, _, err = run([binary, "stats", str(build), "--json"], timeout)
        if not err and p.returncode == 0:
            s = json.loads(p.stdout)
            r.update(elements=s["elements"]["total"], rules=s["rules"], actions=s["actions"],
                     subroutines=s.get("subroutines", s.get("variables", {}).get("subroutines")))
        p, _, err = run([binary, "compare", str(src), str(build), "--scenario", "all,bots",
                         "--seconds", str(seconds)], timeout)
        r["compare"] = "timeout" if err else ("same" if p.returncode == 0 else
                                              (p.stdout + p.stderr).strip()[-900:])
        p, _, err = run([binary, "cost", str(build), "--json", "--seconds", str(seconds)], timeout)
        if not err and p.returncode == 0:
            sc = json.loads(p.stdout)["scenarios"]
            r["work_per_s"] = {x["name"]: round(units(x["per_second"][MODEL]), 1) for x in sc}
            r["work_window_s"] = [0, seconds]
        row["goals"][g] = r
    return row


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--overrust", required=True)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--goals", default="default,size,no-opt")
    ap.add_argument("--seconds", type=int, default=10)
    ap.add_argument("--timeout", type=int, default=300)
    ap.add_argument("--scaling", action="store_true")
    ap.add_argument("--only", default="")
    a = ap.parse_args(argv)
    goals = a.goals.split(",")
    todo = dict(C.cases())
    if a.scaling:
        todo.update(C.scaling())
    if a.only:
        todo = {k: v for k, v in todo.items() if k in a.only.split(",")}
    a.out.mkdir(parents=True, exist_ok=True)
    rows = []
    for name, text in todo.items():
        row = one(a.overrust, name, text, a.out, goals, a.seconds, a.timeout)
        rows.append(row)
        bad = [g for g, r in row["goals"].items() if r.get("compare") != "same" or r.get("duplicate_subroutine_rules")]
        print(f"{name}: check {row['check'] if row['check'] == 'ok' else 'FAILED'}; "
              + "; ".join(f"{g} {r.get('elements', '?')} el {(r.get('subroutines') or {}).get('used', '?')} subs "
                          f"{r.get('compile_s')} s {'same' if r.get('compare') == 'same' else 'DIFFERS'}"
                          for g, r in row["goals"].items())
              + (f"  <-- {bad}" if bad else ""), flush=True)
    (a.out / "results.json").write_text(json.dumps(rows, indent=1), encoding="utf-8")
    fails = sum(1 for r in rows for g in r["goals"].values()
                if g.get("compare") != "same" or g.get("duplicate_subroutine_rules"))
    print(f"{len(rows)} cases, {fails} builds differ or failed")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
