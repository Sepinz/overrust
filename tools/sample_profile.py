#!/usr/bin/env python3
"""A flat sampling profiler for Windows, no admin needed.

  sample_profile.py --exe overrust.exe --runs N -- ARGS...

Starts the program N times, suspends its threads every ~1 ms, reads RIP, and
symbolises with addr2line (the exe needs debug info: `cargo build --profile
bench`).  Prints self time by function (the innermost frame of inlined code)
and, separately, by the outermost non-inlined function.  Flat only: no call
stacks, so "inclusive" figures come from the inline chains only.
"""
import argparse, collections, ctypes, ctypes.wintypes as wt, os, struct, subprocess, sys, time

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
winmm = ctypes.WinDLL("winmm")
TH32CS_SNAPTHREAD = 4
TH32CS_SNAPMODULE = 8
THREAD_ALL = 0x1F03FF
CONTEXT_CONTROL = 0x100001


class THREADENTRY32(ctypes.Structure):
    _fields_ = [("dwSize", wt.DWORD), ("cntUsage", wt.DWORD), ("th32ThreadID", wt.DWORD),
                ("th32OwnerProcessID", wt.DWORD), ("tpBasePri", wt.LONG), ("tpDeltaPri", wt.LONG),
                ("dwFlags", wt.DWORD)]


class MODULEENTRY32(ctypes.Structure):
    _fields_ = [("dwSize", wt.DWORD), ("th32ModuleID", wt.DWORD), ("th32ProcessID", wt.DWORD),
                ("GlblcntUsage", wt.DWORD), ("ProccntUsage", wt.DWORD),
                ("modBaseAddr", ctypes.c_void_p), ("modBaseSize", wt.DWORD), ("hModule", ctypes.c_void_p),
                ("szModule", ctypes.c_char * 256), ("szExePath", ctypes.c_char * 260)]


class CONTEXT(ctypes.Structure):
    _pack_ = 16
    _fields_ = [("P1Home", ctypes.c_uint64)] * 6 + [
        ("ContextFlags", wt.DWORD), ("MxCsr", wt.DWORD),
        ("SegCs", wt.WORD), ("SegDs", wt.WORD), ("SegEs", wt.WORD), ("SegFs", wt.WORD),
        ("SegGs", wt.WORD), ("SegSs", wt.WORD), ("EFlags", wt.DWORD),
        ("Dr0", ctypes.c_uint64), ("Dr1", ctypes.c_uint64), ("Dr2", ctypes.c_uint64),
        ("Dr3", ctypes.c_uint64), ("Dr6", ctypes.c_uint64), ("Dr7", ctypes.c_uint64),
        ("Rax", ctypes.c_uint64), ("Rcx", ctypes.c_uint64), ("Rdx", ctypes.c_uint64),
        ("Rbx", ctypes.c_uint64), ("Rsp", ctypes.c_uint64), ("Rbp", ctypes.c_uint64),
        ("Rsi", ctypes.c_uint64), ("Rdi", ctypes.c_uint64)] + [(f"R{i}", ctypes.c_uint64) for i in range(8, 16)] + [
        ("Rip", ctypes.c_uint64), ("Pad", ctypes.c_uint8 * 512), ("VectorRegister", ctypes.c_uint8 * 416),
        ("VectorControl", ctypes.c_uint64), ("DebugControl", ctypes.c_uint64),
        ("LastBranchToRip", ctypes.c_uint64), ("LastBranchFromRip", ctypes.c_uint64),
        ("LastExceptionToRip", ctypes.c_uint64), ("LastExceptionFromRip", ctypes.c_uint64)]


k32.OpenThread.restype = wt.HANDLE
k32.CreateToolhelp32Snapshot.restype = wt.HANDLE
k32.OpenProcess.restype = wt.HANDLE
VP = ctypes.c_void_p
k32.Module32First.argtypes = k32.Module32Next.argtypes = [VP, VP]
k32.Thread32First.argtypes = k32.Thread32Next.argtypes = [VP, VP]
k32.CloseHandle.argtypes = [VP]
k32.SuspendThread.argtypes = k32.ResumeThread.argtypes = [VP]
k32.SuspendThread.restype = k32.ResumeThread.restype = wt.DWORD
k32.GetThreadContext.argtypes = [VP, VP]


def threads(pid):
    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)
    te = THREADENTRY32()
    te.dwSize = ctypes.sizeof(te)
    out = []
    ok = k32.Thread32First(snap, ctypes.byref(te))
    while ok:
        if te.th32OwnerProcessID == pid:
            out.append(te.th32ThreadID)
        ok = k32.Thread32Next(snap, ctypes.byref(te))
    k32.CloseHandle(snap)
    return out


def main_base(pid):
    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid)
    me = MODULEENTRY32()
    me.dwSize = ctypes.sizeof(me)
    base = None
    if k32.Module32First(snap, ctypes.byref(me)):
        base = me.modBaseAddr
    k32.CloseHandle(snap)
    return base


def image_base(exe):
    d = open(exe, "rb").read(4096)
    pe = struct.unpack_from("<I", d, 0x3C)[0]
    return struct.unpack_from("<Q", d, pe + 24 + 24)[0]


def sample(exe, args, runs, samples, interval_ms):
    winmm.timeBeginPeriod(1)
    ctx = CONTEXT()
    ctx.ContextFlags = CONTEXT_CONTROL
    total_runs = 0
    for _ in range(runs):
        p = subprocess.Popen([exe] + args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        base = None
        handles = {}
        tl, n = [], 0
        while p.poll() is None:
            if base is None:
                base = main_base(p.pid)
                if base is None:
                    continue
            if not tl or n % 25 == 0:
                tl = threads(p.pid)
            n += 1
            for tid in tl:
                if tid not in handles:
                    handles[tid] = k32.OpenThread(THREAD_ALL, False, tid)
                hth = handles[tid]
                if hth and k32.SuspendThread(hth) != 0xFFFFFFFF:
                    if k32.GetThreadContext(hth, ctypes.byref(ctx)):
                        samples[(tid != min(handles))].append(ctx.Rip - base)
                    k32.ResumeThread(hth)
            if interval_ms > 0:
                time.sleep(interval_ms / 1000)
        for hth in handles.values():
            k32.CloseHandle(hth)
        total_runs += 1
    return total_runs


def symbolise(exe, addrs):
    import tempfile
    ib = image_base(exe)
    uniq = sorted(set(addrs))
    inp = "\n".join(hex(ib + a) for a in uniq)
    r = subprocess.run(["addr2line", "-e", exe, "-f", "-C", "-i", "-a"], input=inp.encode(), capture_output=True)
    lines = r.stdout.decode(errors="replace").splitlines()
    res = {}
    cur = None
    i = 0
    # format: 0xADDR, then pairs (func, file:line) per inline frame
    while i < len(lines):
        if lines[i].startswith("0x"):
            cur = int(lines[i], 16) - ib
            res[cur] = []
            i += 1
        else:
            res[cur].append((lines[i], lines[i + 1] if i + 1 < len(lines) else ""))
            i += 2
    return res


def nm_table(exe):
    import bisect
    r = subprocess.run(["nm", "-C", "-n", exe], capture_output=True)
    addrs, names = [], []
    ib = image_base(exe)
    for line in r.stdout.decode(errors="replace").splitlines():
        parts = line.split(" ", 2)
        if len(parts) == 3 and parts[1] in ("t", "T"):
            addrs.append(int(parts[0], 16) - ib)
            names.append(parts[2])
    return lambda a: names[bisect.bisect_right(addrs, a) - 1] if addrs and a >= addrs[0] else "??"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", required=True)
    ap.add_argument("--runs", type=int, default=5)
    ap.add_argument("--interval", type=float, default=1.0)
    ap.add_argument("--top", type=int, default=40)
    ap.add_argument("--drop", type=int, default=0, help="drop the N most frequent raw addresses (threads parked in a wait show one address again and again)")
    ap.add_argument("rest", nargs=argparse.REMAINDER)
    a = ap.parse_args()
    args = [x for x in a.rest if x != "--"]
    samples = collections.defaultdict(list)
    sample(a.exe, args, a.runs, samples, a.interval)
    allv = samples[False] + samples[True]
    imgsz = os.path.getsize(a.exe)
    outside = sum(1 for x in allv if not (0 <= x < 0x10000000))
    print(f"{outside} samples outside the image (waits in the OS, other DLLs): dropped")
    allv = [x for x in allv if 0 <= x < 0x10000000]
    sym = symbolise(a.exe, allv)
    n = len(allv)
    print(f"{n} samples ({len(samples[False])} main thread, {len(samples[True])} other)")
    selfc = collections.Counter()
    outer = collections.Counter()
    incl = collections.Counter()
    lines = collections.Counter()
    for addr in allv:
        fr = sym.get(addr) or [("??", "")]
        selfc[fr[0][0]] += 1
        outer[fr[-1][0]] += 1
        lines[fr[0][1]] += 1
        for f in {x[0] for x in fr}:
            incl[f] += 1
    if a.drop:
        bad = {k for k, _ in collections.Counter(allv).most_common(a.drop)}
        print('dropped addresses', [hex(k + image_base(a.exe)) for k in bad])
        allv = [x for x in allv if x not in bad]
    look = nm_table(a.exe)
    print('top raw addrs', [(hex(k + image_base(a.exe)), v) for k, v in collections.Counter(allv).most_common(8)])
    nmc = collections.Counter(look(x) for x in allv)
    for title, c in (("SELF by nm symbol (nearest preceding fn symbol; unaffected by DWARF inlining)", nmc), ("SELF (innermost inline frame)", selfc), ("OUTER (outermost non-inlined fn)", outer),
                     ("INCLUSIVE over inline chains", incl), ("SELF by line", lines)):
        print("\n==", title)
        for f, v in c.most_common(a.top):
            print(f"{100 * v / n:5.1f}%  {v:6d}  {f[:150]}")


if __name__ == "__main__":
    main()
