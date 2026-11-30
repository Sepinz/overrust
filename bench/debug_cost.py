"""What the debugger and tracer cost, and what they cost runs without them.

    python bench/debug_cost.py OLD_EXE NEW_EXE

OLD_EXE is a build without the debugger (v0.4.0), NEW_EXE one with it.
Separate processes, best and median of several runs:

* `compile` and `simulate` with both (the debugger's hooks must cost
  nothing when no debugger is attached);
* with NEW_EXE only: `trace --summary` (every action observed), a full
  `trace` (peak memory with the default entry limit), and a scripted
  `debug` session that jumps near the end of the run and steps back
  (each step back replays the run from the start).
"""

import ctypes
import os
import statistics
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PROGRAMS = [
    "bench/modes/koth/koth.ovr",
    "verify/verify.ovr",
    "examples/streaks.ovr",
]
SECONDS = "600"


class PMC(ctypes.Structure):
    _fields_ = [
        ("cb", ctypes.c_ulong),
        ("PageFaultCount", ctypes.c_ulong),
        ("PeakWorkingSetSize", ctypes.c_size_t),
        ("WorkingSetSize", ctypes.c_size_t),
        ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
        ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
        ("PagefileUsage", ctypes.c_size_t),
        ("PeakPagefileUsage", ctypes.c_size_t),
    ]


def run(cmd, stdin=None):
    """(seconds, peak working set in bytes or None, stdout)."""
    t = time.perf_counter()
    p = subprocess.Popen(cmd, cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         stderr=subprocess.PIPE)
    out, err = p.communicate(stdin)
    dt = time.perf_counter() - t
    if p.returncode not in (0, 1):
        sys.exit(f"{cmd} failed ({p.returncode}): {err.decode(errors='replace')}")
    mem = None
    if os.name == "nt":
        pmc = PMC()
        pmc.cb = ctypes.sizeof(PMC)
        if ctypes.windll.psapi.GetProcessMemoryInfo(int(p._handle), ctypes.byref(pmc), pmc.cb):
            mem = pmc.PeakWorkingSetSize
    return dt, mem, out.decode(errors="replace")


def timed(cmd, runs, stdin=None):
    times, mems, out = [], [], ""
    for _ in range(runs):
        dt, mem, out = run(cmd, stdin)
        times.append(dt * 1000)
        if mem:
            mems.append(mem)
    peak = max(mems) // 1024 if mems else None
    return min(times), statistics.median(times), peak, out


def fmt(best, median):
    return f"{best:.1f} / {median:.1f} ms"


def main():
    old, new = sys.argv[1], sys.argv[2]
    print("## Runs without a debugger (best / median)\n")
    print("| Program | command | v0.4.0 | v0.5.0 |")
    print("|---|---|---|---|")
    for prog in PROGRAMS:
        for cmd, runs in ((["compile", prog, "-o", os.devnull], 15),
                          (["simulate", prog, "--seconds", SECONDS], 9)):
            a = timed([old] + cmd, runs)
            b = timed([new] + cmd, runs)
            print(f"| `{prog}` | `{cmd[0]}` | {fmt(a[0], a[1])} | {fmt(b[0], b[1])} |")

    print(f"\n## Observing a run ({SECONDS} s of game, v0.5.0)\n")
    print("| Program | `simulate` | `trace --summary` | `trace` (peak memory) | debug: goto + 3 x back |")
    print("|---|---|---|---|---|")
    for prog in PROGRAMS:
        sim = timed([new, "simulate", prog, "--seconds", SECONDS], 5)
        summ = timed([new, "trace", prog, "--seconds", SECONDS, "--summary", "--message-format", "json"], 5)
        actions = int(summ[3].split('"actions":', 1)[1].split(",", 1)[0].split("}", 1)[0])
        full = timed([new, "trace", prog, "--seconds", SECONDS], 3)
        target = max(actions - 10, 1)
        script = f"goto {target}\nback\nback\nback\nquit\n".encode()
        dbg = timed([new, "debug", prog, "--seconds", SECONDS, "--commands", "-"], 3, script)
        print(f"| `{prog}` ({actions:,} actions) | {fmt(sim[0], sim[1])} | {fmt(summ[0], summ[1])} "
              f"| {fmt(full[0], full[1])} ({full[2]:,} KB) | {fmt(dbg[0], dbg[1])} ({dbg[2]:,} KB) |")


if __name__ == "__main__":
    main()
