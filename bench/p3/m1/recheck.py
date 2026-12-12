#!/usr/bin/env python3
"""Recomputations after the independent review of the M1 qualification (2026-12-12).

  python bench/p3/m1/recheck.py --m1 EXE

1. **Elements as written.** `bench/wsstats.py`, the baseline's counter, on the saved outputs:
   - qualify.py's rc.4 and M1 outputs;
   - T1's default and size outputs.

   This is needed because `overrust stats X.ow` compiles the Workshop text again, through the
   optimiser, and drops the variable declarations, so it is not the as-written count.
2. **Declared globals** per corpus output, kept as rows.
3. **Corpus work and calls** (PLAN step 4): `overrust cost --json` with M1, default against
   `--goal size`, units on-change-strict as registered. The scenario sets are checked to match.
4. **Timing.** Per-program paired ratios (M1 over rc.4, per round, median over rounds), with a
   bootstrap 95% interval of the geometric mean, and the size goal's cost against M1's own default.
5. **Memory.** Peak commit (peak_job), the baseline's headline metric, alongside the working set.

Output: `evidence/phase3-bench/m1-d6e1813-recheck.json`. Only aggregates are printed.
"""
from __future__ import annotations

import argparse
import json
import math
import random
import re
import statistics as st
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import common as C  # noqa: E402
import workloads3 as W  # noqa: E402

EV = C.EVIDENCE


def ws_elements(p: Path) -> int | None:
    try:
        return C.wsstats.summary(C.wsstats.analyse_file(p))["elements"]
    except Exception:  # noqa: BLE001
        return None


def globals_of(p: Path) -> int:
    t = p.read_text(encoding="utf-8", errors="replace")
    m = re.search(r"variables\s*\{(.*?)\n\}", t, re.S)
    g = re.search(r"global\s*:(.*?)(?=player\s*:|$)", m.group(1), re.S) if m else None
    return len(re.findall(r"\d+\s*:", g.group(1))) if g else 0


def boot_gm(ratios: list[float], n: int = 10000) -> tuple[float, float, float]:
    rng = random.Random(1)
    logs = [math.log(r) for r in ratios]
    gm = math.exp(sum(logs) / len(logs))
    bs = sorted(math.exp(sum(rng.choice(logs) for _ in logs) / len(logs)) for _ in range(n))
    return gm, bs[int(0.025 * n)], bs[int(0.975 * n) - 1]


def elements_part(out: dict) -> None:
    q = EV / "pass-m1-d6e1813" / "outputs"
    ok = {(r["cfg"], r["wl"]) for r in map(json.loads, open(EV / "pass-m1-d6e1813" / "qual.jsonl", encoding="utf-8"))
          if r["rc_rc4"] == 0 and r["rc_m1"] == 0}
    res = {}
    for cfg in sorted(p.name for p in (q / "rc4").iterdir()):
        a = b = n = 0
        for f in (q / "rc4" / cfg).glob("*.ow"):
            g = q / "m1" / cfg / f.name
            if (cfg, f.stem) not in ok:
                continue
            ea, eb = ws_elements(f), ws_elements(g)
            if ea is None or eb is None:
                continue
            a, b, n = a + ea, b + eb, n + 1
        res[cfg] = {"n": n, "rc4": a, "m1": b, "change": round(b / a - 1, 5) if a else None}
    out["ws_elements_qualify"] = res
    rows = []
    for cfg in ("or-opy", "or-opy-size"):
        for f in (q / "rc4" / cfg).glob("*.ow"):
            g = q / "m1" / cfg / f.name
            if (cfg, f.stem) in ok:
                rows.append({"cfg": cfg, "wl": f.stem, "rc4": globals_of(f), "m1": globals_of(g)})
    (EV / "m1-d6e1813-globals.jsonl").write_text("\n".join(map(json.dumps, rows)) + "\n")
    out["globals"] = {c: {"rc4": sum(r["rc4"] for r in rows if r["cfg"] == c),
                          "m1": sum(r["m1"] for r in rows if r["cfg"] == c)} for c in ("or-opy", "or-opy-size")}
    for ho in ("phase3-heldout", "phase3-heldout2"):
        d = Path("C:/OverRust-durable/evidence") / ho / "t1-m1-d6e1813" / "out"
        if not d.exists():
            continue
        a = b = 0
        for f in d.glob("*.default.ow"):
            s = f.with_name(f.name.replace(".default.", ".size."))
            ea, eb = ws_elements(f), ws_elements(s)
            if ea is None or eb is None:
                continue
            a, b = a + ea, b + eb
        out[f"t1_ws_{ho}"] = {"default": a, "size": b, "change": round(b / a - 1, 5) if a else None}


def work_part(out: dict, m1: Path) -> None:
    def cost(src: Path, size: bool):
        r = subprocess.run([str(m1), "cost", str(src), "-q", "--json"] + (["--goal", "size"] if size else []),
                           capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=900,
                           cwd=src.parent)
        if r.returncode != 0:
            return None
        return C.work_figures(json.loads(r.stdout))

    rows = []
    for w in W.corpus():
        src = w.source("opy", "")
        if src is None:
            continue
        a, b = cost(src, False), cost(src, True)
        if a and b:
            if a["scenarios"] != b["scenarios"]:
                raise SystemExit(f"{w.name}: scenario sets differ between goals")
            rows.append({"wl": w.name, "w_d": a["units"], "w_s": b["units"], "c_d": a["calls"], "c_s": b["calls"],
                         "clip_d": a["clipped"], "clip_s": b["clipped"]})
    (EV / "m1-d6e1813-corpus-work.jsonl").write_text("\n".join(map(json.dumps, rows)) + "\n")
    # Work figures of a clipped run are lower bounds (fidelity gap 7): leave them out of the totals.
    # The M1 build d6e1813 predates the flag, so its rows count as unknown, not as unclipped.
    clipped = [r["wl"] for r in rows if r["clip_d"] or r["clip_s"]]
    used = [r for r in rows if r["wl"] not in clipped]
    per = [r["w_s"] / r["w_d"] - 1 for r in used if r["w_d"] > 0]
    wd_sum = sum(r["w_d"] for r in used)
    out["corpus_work"] = {"n": len(rows), "n_used": len(used), "clipped_excluded": clipped,
                          "clip_state_unknown": [r["wl"] for r in rows if r["clip_d"] is None or r["clip_s"] is None],
                          "change": round(sum(r["w_s"] for r in used) / wd_sum - 1, 5) if wd_sum else None,
                          "max_program": round(max(per), 5) if per else None,
                          "calls_default": round(sum(r["c_d"] for r in used), 1),
                          "calls_size": round(sum(r["c_s"] for r in used), 1)}


def timing_part(out: dict) -> None:
    td = EV / "pass-m1-d6e1813-time"
    for f in ("time-time.jsonl", "time-corpus.jsonl"):
        rows = [r for r in map(json.loads, open(td / f, encoding="utf-8")) if r.get("kind") == "wall" and r["round"] >= 0]
        by = defaultdict(dict)
        for r in rows:
            by[(r["cfg"], r["wl"])][r["round"]] = r["ms"]
        res = {}
        pairs = [("rc4:or", "m1:or"), ("rc4:or-size", "m1:or-size"), ("rc4:or-opy", "m1:or-opy"),
                 ("rc4:or-opy-size", "m1:or-opy-size"), ("m1:or-opy", "m1:or-opy-size"), ("m1:or", "m1:or-size"),
                 ("rc4:or-opy", "rc4:or-opy-size"), ("rc4:or-opy", "opy"), ("m1:or-opy", "opy"),
                 ("rc4:or-opy", "wk-nc"), ("m1:or-opy", "wk-nc"), ("rc4:or-opy", "ostw"), ("m1:or-opy", "ostw")]
        for a, b in pairs:
            wls = sorted({w for (c, w) in by if c == a} & {w for (c, w) in by if c == b})
            ratios = []
            for w in wls:
                rr = [by[(b, w)][k] / by[(a, w)][k] for k in by[(a, w)] if k in by[(b, w)]]
                if rr:
                    ratios.append(st.median(rr))
            if ratios:
                gm, lo, hi = boot_gm(ratios)
                res[f"{b} / {a}"] = {"n": len(ratios), "geomean": round(gm, 3), "ci95": [round(lo, 3), round(hi, 3)]}
            if ratios and a.startswith(("rc4", "m1")) and b.startswith(("rc4", "m1")):
                tot_a = sum(st.median(by[(a, w)].values()) for w in wls)
                tot_b = sum(st.median(by[(b, w)].values()) for w in wls)
                res[f"{b} / {a}"]["total_ms"] = [round(tot_a), round(tot_b)]
        busy = [r.get("busy_max", 0) for r in rows]
        res["busy_max_timed_rounds"] = max(busy)
        out[f"timing_{f[:-6]}"] = res


def mem_part(out: dict) -> None:
    td = EV / "pass-m1-d6e1813-time"
    rows = [r for r in map(json.loads, open(td / "mem.jsonl", encoding="utf-8")) if r.get("kind") == "mem"]
    by = defaultdict(list)
    for r in rows:
        by[(r["cfg"], r["wl"])].append(r)
    res = {}
    for c in ("or", "or-size", "or-opy"):
        for metric in ("peak_job", "peak_ws"):
            ws = [w for (cc, w) in by if cc == f"rc4:{c}" and (f"m1:{c}", w) in by]
            rat = [(st.median(x[metric] for x in by[(f"m1:{c}", w)]) / st.median(x[metric] for x in by[(f"rc4:{c}", w)]), w)
                   for w in ws]
            mx = max(rat)
            res[f"{c}/{metric}"] = {"median_ratio": round(st.median(r for r, _ in rat), 3), "max_ratio": round(mx[0], 3),
                                    "max_at": mx[1],
                                    "max_mib_m1": round(max(max(x[metric] for x in by[(f"m1:{c}", w)]) for w in ws) / 2**20, 1)}
    out["memory_workloads"] = res


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--m1", required=True, type=Path)
    a = ap.parse_args()
    out: dict = {}
    elements_part(out)
    timing_part(out)
    mem_part(out)
    work_part(out, a.m1)
    (EV / "m1-d6e1813-recheck.json").write_text(json.dumps(out, indent=1), encoding="utf-8")
    print(json.dumps(out, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
