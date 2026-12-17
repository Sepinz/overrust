#!/usr/bin/env python3
"""Part A of bench/p3/m1/PLAN.md: T1 (`--goal size` against the default goal) on HO-1.

  HO_SET=1 python bench/p3/m1/t1.py --m1 C:/OverRust-durable/bench-tools/overrust-m1-<commit>.exe

`HO_SET=2` runs the same procedure on HO-2. Per PREREG-HO2.md that is a supplement and does
not change the T1 verdict.

The script writes per-program numbers to evidence (outside Git) and prints only aggregates.
Programs are handled as black boxes: they are compiled and measured, never printed.
"""
from __future__ import annotations

import argparse
import json
import math
import os
import random
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "heldout"))
sys.path.insert(0, str(HERE.parent))
import run_ho  # noqa: E402  (manifest(), FROZEN/SPENT checks; HO_SET picks the set)
from common import work_figures  # noqa: E402

RC4 = Path("C:/OverRust-durable/bench-tools/overrust-rc4.exe")
SIZE = ["--goal", "size"]  # --size-extra appends to it (untargeted figures only)


def sh(argv: list[str], timeout: int = 900) -> subprocess.CompletedProcess:
    return subprocess.run(argv, capture_output=True, text=True, encoding="utf-8", errors="replace",
                          timeout=timeout)


_OPT: dict[str, bool] = {}


def opt(exe: Path, src: Path) -> list[str]:
    """From rc.5 on, `stats` and `cost` count Workshop text as written unless `--optimise` is given;
    the registered measure is the compiled program, so Workshop-text inputs need the flag where the
    build has it (found 2026-12-17: without it every build from rc.5 on measured 0%)."""
    if src.suffix.lower() in (".opy", ".ovr"):
        return []
    key = str(exe)
    if key not in _OPT:
        _OPT[key] = "--optimise" in sh([str(exe), "help", "stats"]).stdout
    return ["--optimise"] if _OPT[key] else []


def elements(exe: Path, src: Path, size: bool) -> int | None:
    r = sh([str(exe), "stats", str(src), "-q"] + opt(exe, src) + (SIZE if size else []))
    if r.returncode != 0:
        return None
    for line in r.stdout.splitlines():
        if line.startswith("elements"):
            return int(line.split()[1])
    return None


def work(exe: Path, src: Path, size: bool) -> dict | None:
    """common.work_figures of one run, or None if `cost` failed."""
    r = sh([str(exe), "cost", str(src), "-q", "--json"] + opt(exe, src) + (SIZE if size else []))
    if r.returncode != 0:
        return None
    return work_figures(json.loads(r.stdout))


def compile_to(exe: Path, src: Path, size: bool, dst: Path) -> bool:
    r = sh([str(exe), "compile", str(src), "-q", "-o", str(dst)] + (SIZE if size else []))
    return r.returncode == 0 and dst.exists()


def wsstats(exe: Path, ow: Path) -> int | None:
    return elements(exe, ow, False)


def same(exe: Path, a: Path, b: Path) -> tuple[bool, str]:
    r = sh([str(exe), "compare", str(a), str(b), "--seconds", "20"], timeout=1200)
    first = ((r.stdout + r.stderr).strip().splitlines() or [""])[0]
    return r.returncode == 0 and first.startswith("same behaviour"), first[:120]


def boot(rows: list[dict], key_a: str, key_b: str, groups: str | None, n: int = 10000) -> tuple[float, float]:
    rng = random.Random(1)
    units = {}
    for r in rows:
        units.setdefault(r[groups] if groups else r["id"], []).append(r)
    keys = list(units)
    vals = []
    for _ in range(n):
        pick = [x for k in (rng.choice(keys) for _ in keys) for x in units[k]]
        a = sum(x[key_a] for x in pick)
        b = sum(x[key_b] for x in pick)
        vals.append(b / a - 1)
    vals.sort()
    return vals[int(0.025 * n)], vals[int(0.975 * n) - 1]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--m1", required=True, type=Path)
    ap.add_argument("--size-extra", default="", help="e.g. '--experimental const-forms,skip-if,pack-strings'")
    a = ap.parse_args()
    SIZE.extend(a.size_extra.split())
    tag = a.m1.stem.replace("overrust-", "") + ("-x" if a.size_extra else "")
    ev = run_ho.EVID / f"t1-{tag}"
    (ev / "out").mkdir(parents=True, exist_ok=True)
    progs = [p for p in run_ho.manifest() if not p["spent"]]
    rows, fails = [], {"default": 0, "size": 0, "both": 0}
    for p in progs:
        d_ow, s_ow = ev / "out" / f"{p['id']}.default.ow", ev / "out" / f"{p['id']}.size.ow"
        okd, oks = compile_to(a.m1, p["src"], False, d_ow), compile_to(a.m1, p["src"], True, s_ow)
        if not (okd and oks):
            fails["both" if not (okd or oks) else ("default" if not okd else "size")] += 1
            continue
        ed, es = elements(a.m1, p["src"], False), elements(a.m1, p["src"], True)
        wd, ws = work(a.m1, p["src"], False), work(a.m1, p["src"], True)
        same_rc4, line_rc4 = same(RC4, d_ow, s_ow)
        same_m1, line_m1 = same(a.m1, d_ow, s_ow)
        rows.append({"id": p["id"], "stratum": p["stratum"], "repo": p["repo"],
                     "el_d": ed, "el_s": es, "ws_d": wsstats(RC4, d_ow), "ws_s": wsstats(RC4, s_ow),
                     "w_d": wd["units"] if wd else None, "w_s": ws["units"] if ws else None,
                     "calls_d": wd["calls"] if wd else None, "calls_s": ws["calls"] if ws else None,
                     "clip_d": wd["clipped"] if wd else None, "clip_s": ws["clipped"] if ws else None,
                     "same_rc4": same_rc4, "same_m1": same_m1, "cmp_rc4": line_rc4, "cmp_m1": line_m1})
    (ev / "rows.jsonl").write_text("\n".join(json.dumps(r) for r in rows) + "\n", encoding="utf-8")
    ok = [r for r in rows if None not in (r["el_d"], r["el_s"], r["w_d"], r["w_s"])]
    el = 1 - sum(r["el_s"] for r in ok) / sum(r["el_d"] for r in ok)
    # Work figures of a clipped run are lower bounds (fidelity gap 7): leave them out of work totals.
    clipped = [r["id"] for r in ok if r["clip_d"] or r["clip_s"]]
    clip_unknown = [r["id"] for r in ok if r["clip_d"] is None or r["clip_s"] is None]
    okw = [r for r in ok if r["id"] not in clipped]
    wd_sum = sum(r["w_d"] for r in okw)
    wk = sum(r["w_s"] for r in okw) / wd_sum - 1 if wd_sum else None
    per = [r["w_s"] / r["w_d"] - 1 for r in okw if r["w_d"] > 0]
    gm = math.exp(sum(math.log(r["el_s"] / r["el_d"]) for r in ok) / len(ok)) - 1
    larger = sum(1 for r in ok if r["el_s"] > r["el_d"])
    ws_dir = sum(1 for r in ok if r["ws_d"] and r["ws_s"] and (r["ws_s"] - r["ws_d"]) * (r["el_s"] - r["el_d"]) < 0)
    summary = {
        "set": os.environ.get("HO_SET", "1"), "build": tag, "programs": len(progs), "measured": len(ok),
        "compile_failures": fails, "by_stratum": {s: sum(1 for r in ok if r["stratum"] == s) for s in ("O", "W")},
        "repos": len({r["repo"] for r in ok}),
        "elements_saving": round(el, 5),
        "elements_ci_programs": [round(-x, 5) for x in reversed(boot(ok, "el_d", "el_s", None))],
        "elements_ci_repos": [round(-x, 5) for x in reversed(boot(ok, "el_d", "el_s", "repo"))],
        "elements_geomean_change": round(gm, 5),
        "work_clipped_excluded": clipped, "work_clip_state_unknown": clip_unknown,
        "work_change": round(wk, 5) if wk is not None else None,
        "work_ci_programs": [round(x, 5) for x in boot(okw, "w_d", "w_s", None)] if wd_sum else None,
        "work_ci_repos": [round(x, 5) for x in boot(okw, "w_d", "w_s", "repo")] if wd_sum else None,
        "work_max_program": round(max(per), 5) if per else None,
        "programs_larger_under_size": larger, "wsstats_direction_disagreements": ws_dir,
        "behaviour_same_rc4": sum(r["same_rc4"] for r in ok), "behaviour_same_m1": sum(r["same_m1"] for r in ok),
        "simulators_disagree": sum(r["same_rc4"] != r["same_m1"] for r in ok),
        "calls_per_second_size": round(sum(r["calls_s"] for r in okw), 2),
    }
    # A work figure counts only if the build said it was not clipped (fidelity gap 7).
    summary["T1"] = {"i_elements": el >= 0.035,
                     "ii_work": wk is not None and wk <= 0.006 and (max(per) if per else 0) <= 0.05,
                     "ii_work_clip_checked": not clip_unknown,
                     "iii_behaviour": summary["behaviour_same_rc4"] == len(ok),
                     "no_program_larger": larger == 0}
    summary["T1"]["met"] = all(summary["T1"].values())
    (ev / "summary.json").write_text(json.dumps(summary, indent=1), encoding="utf-8")
    print(json.dumps(summary, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
