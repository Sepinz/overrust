"""Challenge `--goal size`'s work budget (M3-a) with budget_cases.py.

    python -I budget.py --overrust BIN --out DIR [--scaling] [--only a,b] [--long 180]

For each case, built under the default goal (the reference) and `--goal size`:
* compile time and the compiler's peak working set (Windows), `check` of each build, elements and subroutines;
* `compare` of the two builds in every world (all,bots) over --long seconds;
* work (registered units: action + 0.25 x (value + condition value), on-change-strict) per scenario from
  `cost --json` at 60 s (the budget's window) and at --long s; the rate after the window is
  (W_long x long - W_60 x 60) / (long - 60);
* the budget as src/budget.rs states it, cap = W_ref + max(0.006 W_ref, 1) summed over the scenarios, and
  whether the size build is over it in the window, after the window, or in any one scenario.

All of it is simulated work. It is not server load measured in game; the price of a call there is unmeasured
(sheet row Z2).
"""

import argparse
import ctypes
import json
import subprocess
import sys
import time
from ctypes import wintypes
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import budget_cases as BC  # noqa: E402

GOALS = {"default": [], "size": ["--goal", "size"]}
MODEL = "on-change-strict"
CLIPPED = set()


class PMC(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD),
                ("PeakWorkingSetSize", ctypes.c_size_t), ("WorkingSetSize", ctypes.c_size_t),
                ("QuotaPeakPagedPoolUsage", ctypes.c_size_t), ("QuotaPagedPoolUsage", ctypes.c_size_t),
                ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t), ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
                ("PagefileUsage", ctypes.c_size_t), ("PeakPagefileUsage", ctypes.c_size_t)]


def peak_mb(proc):
    if sys.platform != "win32":
        return None
    pmc = PMC()
    pmc.cb = ctypes.sizeof(PMC)
    ok = ctypes.windll.psapi.GetProcessMemoryInfo(wintypes.HANDLE(int(proc._handle)), ctypes.byref(pmc), pmc.cb)
    return round(pmc.PeakWorkingSetSize / 2**20, 1) if ok else None


def run(cmd, timeout, mem=False):
    t = time.perf_counter()
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        out, err = p.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        p.kill()
        p.communicate()
        return None, time.perf_counter() - t, None
    mb = peak_mb(p) if mem else None
    return subprocess.CompletedProcess(cmd, p.returncode, out, err), time.perf_counter() - t, mb


def units(w):
    return w["action"] + 0.25 * (w["value"] + w["condition_value"])


def work(binary, build, seconds, timeout):
    p, _, _ = run([binary, "cost", str(build), "--json", "--seconds", str(seconds)], timeout)
    if p is None or p.returncode != 0:
        return None
    d = json.loads(p.stdout)
    w = {s["name"]: units(s["per_second"][MODEL]) for s in d["scenarios"] if s.get("per_second")}
    if d.get("clipped"):
        CLIPPED.add(str(build))
    return w


def one(binary, name, kind, text, out, long_s, timeout, src=None):
    d = out / name
    d.mkdir(parents=True, exist_ok=True)
    if src is None:
        src = d / f"case.{kind}"
        src.write_text(text, encoding="utf-8", newline="\n")
    row = {"case": name, "goals": {}}
    for g, flags in GOALS.items():
        build = d / f"{g}.ow"
        p, dt, mb = run([binary, "compile", str(src), "-o", str(build), *flags], timeout, mem=True)
        r = {"compile_s": round(dt, 2), "peak_mb": mb}
        if p is None or p.returncode != 0 or not build.exists():
            r["error"] = "timeout" if p is None else p.stderr.strip()[-500:]
            row["goals"][g] = r
            continue
        r["warnings"] = sorted({ln.split(":")[0] for ln in p.stderr.splitlines() if ln.startswith(("warning[", "error["))})
        c, _, _ = run([binary, "check", str(build)], timeout)
        r["check_build"] = "ok" if c and c.returncode == 0 else (c.stderr.strip()[-300:] if c else "timeout")
        s, _, _ = run([binary, "stats", str(build), "--json"], timeout)
        if s and s.returncode == 0:
            js = json.loads(s.stdout)
            r["elements"] = js["elements"]["total"]
            r["subroutines"] = (js.get("subroutines") or {}).get("used")
        r["w60"] = work(binary, build, 60, timeout)
        r["wlong"] = work(binary, build, long_s, timeout)
        r["clipped"] = str(build) in CLIPPED
        row["goals"][g] = r
    ref, size = row["goals"].get("default", {}), row["goals"].get("size", {})
    if "error" in ref or "error" in size:
        return row
    p, _, _ = run([binary, "compare", str(ref and d / "default.ow"), str(d / "size.ow"), "--scenario", "all,bots",
                   "--seconds", str(long_s)], timeout)
    row["compare"] = "timeout" if p is None else ("same" if p.returncode == 0 else (p.stdout + p.stderr).strip()[-600:])
    if ref.get("w60") and size.get("w60"):
        w_ref = sum(ref["w60"].values())
        cap = w_ref + max(0.006 * w_ref, 1.0)
        late = {}
        for g, r in ((x, row["goals"][x]) for x in GOALS):
            late[g] = {k: (r["wlong"][k] * long_s - r["w60"][k] * 60) / (long_s - 60) for k in r["w60"]}
        lref = sum(late["default"].values())
        row["budget"] = {
            "w_ref_60": round(w_ref, 1), "cap_60": round(cap, 1), "w_size_60": round(sum(size["w60"].values()), 1),
            "over_in_window": sum(size["w60"].values()) > cap + 1e-6,
            "w_ref_late": round(lref, 1), "w_size_late": round(sum(late["size"].values()), 1),
            "late_cap": round(lref + max(0.006 * lref, 1.0), 1),
            "over_after_window": sum(late["size"].values()) > lref + max(0.006 * lref, 1.0) + 1e-6,
            "scenarios_over": [k for k in ref["w60"] if size["w60"][k] > ref["w60"][k] + max(0.006 * ref["w60"][k], 1 / 3) + 1e-6],
        }
    return row


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--overrust", required=True)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--long", type=int, default=180)
    ap.add_argument("--timeout", type=int, default=900)
    ap.add_argument("--scaling", action="store_true")
    ap.add_argument("--only", default="")
    a = ap.parse_args(argv)
    todo = dict(BC.cases())
    if a.scaling:
        todo.update(BC.scaling())
    if a.only:
        todo = {k: v for k, v in todo.items() if k in a.only.split(",")}
    a.out.mkdir(parents=True, exist_ok=True)
    rows = []
    for name, (kind, text) in todo.items():
        row = one(a.overrust, name, kind, text, a.out, a.long, a.timeout)
        rows.append(row)
        g = row["goals"]
        b = row.get("budget", {})
        print(f"{name}: " + "; ".join(
            f"{k} {v.get('elements', '?')} el {v.get('subroutines', '?')} subs {v.get('compile_s')} s "
            f"{v.get('peak_mb')} MB check {v.get('check_build', v.get('error', '?'))[:60]}" for k, v in g.items())
            + f" | compare {str(row.get('compare', '-'))[:80]}"
            + (f" | W60 ref {b['w_ref_60']} size {b['w_size_60']} cap {b['cap_60']} | after ref {b['w_ref_late']} "
               f"size {b['w_size_late']} cap {b['late_cap']} | over: window {b['over_in_window']} after "
               f"{b['over_after_window']} scen {b['scenarios_over']}" if b else ""), flush=True)
        (a.out / "results.json").write_text(json.dumps(rows, indent=1), encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
