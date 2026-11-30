"""Compiler and output measurements for a release, before and after a change.

For every program it records the best and median wall time of
`overrust compile` (separate processes), the peak working set of one
compile (Windows: GetProcessMemoryInfo on the finished process), the
element count, and a hash of the Workshop output (so a byte-identical
output shows as the same hash). It also records the size of the
release executable.

    python bench/measure.py --exe target/release/overrust.exe --out bench/results/v0.2.0-measure.json
    python bench/measure.py --compare a.json b.json

Programs: examples, the golden test programs, the verification mode,
King of the Hill, the generated 100/1000-rule workloads and the
87,000-element stress program.
"""

import argparse
import ctypes
import glob
import hashlib
import json
import os
import statistics
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def programs():
    pats = [
        "examples/*.ovr",
        "examples/zone/main.ovr",
        "crates/overrust-compiler/tests/cases/*.ovr",
        "crates/overrust-compiler/tests/behaviour/*.ovr",
        "verify/verify.ovr",
        "verify/events.ovr",
        "bench/modes/koth/koth.ovr",
        "bench/gen/rules100/main.ovr",
        "bench/gen/rules1000/main.ovr",
        "bench/gen/big.ovr",
    ]
    out = []
    for p in pats:
        for f in sorted(glob.glob(os.path.join(ROOT, p))):
            rel = os.path.relpath(f, ROOT).replace("\\", "/")
            if ".err." in rel:
                continue
            out.append(rel)
    return out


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


def peak_memory(cmd):
    """Peak working set in bytes of `cmd` (None off Windows)."""
    p = subprocess.Popen(cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    out, err = p.communicate()
    if os.name != "nt":
        return None, out
    pmc = PMC()
    pmc.cb = ctypes.sizeof(PMC)
    h = int(p._handle)
    ok = ctypes.windll.psapi.GetProcessMemoryInfo(h, ctypes.byref(pmc), pmc.cb)
    return (pmc.PeakWorkingSetSize if ok else None), out


def measure(exe, runs):
    res = {"exe_bytes": os.path.getsize(exe), "programs": {}}
    for prog in programs():
        cmd = [exe, "compile", prog, "-q"]
        times = []
        out = b""
        for _ in range(runs):
            t = time.perf_counter()
            r = subprocess.run(cmd, cwd=ROOT, capture_output=True)
            times.append(time.perf_counter() - t)
            out = r.stdout
            if r.returncode != 0:
                break
        mem, _ = peak_memory(cmd)
        stats = subprocess.run([exe, "stats", prog, "-q"], cwd=ROOT, capture_output=True, text=True)
        elements = None
        for line in stats.stdout.splitlines():
            if line.startswith("elements"):
                elements = int(line.split()[1])
        res["programs"][prog] = {
            "ok": r.returncode == 0,
            "best_ms": round(min(times) * 1000, 2),
            "median_ms": round(statistics.median(times) * 1000, 2),
            "peak_ws_kb": mem // 1024 if mem else None,
            "elements": elements,
            "sha": hashlib.sha256(out).hexdigest()[:16],
        }
        print(f"{prog:60} {res['programs'][prog]}", file=sys.stderr)
    return res


def compare(a, b):
    A, B = json.load(open(a)), json.load(open(b))
    print(f"executable: {A['exe_bytes']:,} -> {B['exe_bytes']:,} bytes")
    print(f"{'program':58} {'best ms':>15} {'peak KB':>15} {'elements':>13} same output")
    for p, x in A["programs"].items():
        y = B["programs"].get(p)
        if not y:
            continue
        print(
            f"{p:58} {x['best_ms']:>7}->{y['best_ms']:<7} {x['peak_ws_kb']:>7}->{y['peak_ws_kb']:<7}"
            f" {x['elements']}->{y['elements']:<6} {'yes' if x['sha'] == y['sha'] else 'NO'}"
        )


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", default=os.path.join(ROOT, "target/release/overrust.exe"))
    ap.add_argument("--runs", type=int, default=15)
    ap.add_argument("--out")
    ap.add_argument("--compare", nargs=2)
    a = ap.parse_args()
    if a.compare:
        compare(*a.compare)
        return
    res = measure(a.exe, a.runs)
    if a.out:
        with open(os.path.join(ROOT, a.out), "w") as f:
            json.dump(res, f, indent=1)


if __name__ == "__main__":
    main()
