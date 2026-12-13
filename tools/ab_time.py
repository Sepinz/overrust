#!/usr/bin/env python3
"""Interleaved A/B timing (CPU time of the process by default, CPU=0 for wall;
STRICT=1 discards rounds with a cargo/rustc running): ab_time.py ROUNDS EXE_A EXE_B -- ARGS...
Each round runs A then B (order alternating); prints median and spread
(min..max, and IQR) of wall time per binary and the median of per-round
B/A ratios.  Rounds during which a cargo/rustc process ran are discarded."""
import subprocess, sys, time, ctypes, statistics as st
from ctypes import wintypes as wt

def cpu(args):
    """Run; return (wall, cpu seconds of the process: user+kernel)."""
    t = time.perf_counter()
    p = subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    p.wait()
    wall = time.perf_counter() - t
    c, e, k, u = (wt.FILETIME() for _ in range(4))
    ctypes.windll.kernel32.GetProcessTimes(wt.HANDLE(int(p._handle)), ctypes.byref(c), ctypes.byref(e), ctypes.byref(k), ctypes.byref(u))
    f = lambda x: ((x.dwHighDateTime << 32) | x.dwLowDateTime) / 1e7
    return wall, f(k) + f(u)

def busy():
    o = subprocess.run(["tasklist"], capture_output=True, text=True).stdout.lower()
    return any(x in o for x in ("cargo.exe", "rustc.exe"))

import os
USE_CPU = os.environ.get("CPU", "1") == "1"
rounds, a, b = int(sys.argv[1]), sys.argv[2], sys.argv[3]
args = sys.argv[sys.argv.index("--") + 1:]
ta, tb, dropped = [], [], 0
for r in range(rounds * 2):
    if len(ta) >= rounds: break
    pair = [(a, ta), (b, tb)] if r % 2 == 0 else [(b, tb), (a, ta)]
    bz = busy(); res = []
    for exe, _ in pair:
        w, c = cpu([exe] + args); res.append(c if USE_CPU else w)
    if (bz or busy()) and os.environ.get("STRICT"):
        dropped += 1; continue
    for (_, lst), v in zip(pair, res): lst.append(v)
def desc(x):
    q = st.quantiles(x, n=4) if len(x) > 3 else [min(x)] * 3
    return f"median {1000*st.median(x):7.1f} ms  min {1000*min(x):7.1f} max {1000*max(x):7.1f} IQR {1000*(q[2]-q[0]):5.1f}"
print("A", desc(ta)); print("B", desc(tb))
rat = [y / x for x, y in zip(ta, tb)]
q=st.quantiles(rat,n=4) if len(rat)>3 else [0,0,0]
print(f"ratio IQR {q[0]:.3f}..{q[2]:.3f}")
print(f"B/A ratio median {st.median(rat):.3f} (min {min(rat):.3f} max {max(rat):.3f}); n={len(ta)} dropped={dropped}")
