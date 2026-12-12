"""Shared machinery for the Phase III benchmark (bench/p3/METHODOLOGY.md).

Process timing with output hashing, job-object memory, P-core pinning, CPU-load
sampling, environment capture and the raw-sample writer. Windows only.
"""
from __future__ import annotations

import ctypes
import datetime as dt
import hashlib
import json
import os
import platform
import re
import subprocess
import sys
import threading
import time
from ctypes import wintypes
from pathlib import Path

P3 = Path(__file__).resolve().parent
BENCH = P3.parent
ROOT = BENCH.parent
sys.path.insert(0, str(BENCH))

import wsstats  # noqa: E402  (bench/wsstats.py)

EVIDENCE = Path(os.environ.get("P3_EVIDENCE", "C:/OverRust-durable/evidence/phase3-bench"))
TIMEOUT_S = 120

# ------------------------------------------------------------------ Win32

_k32 = ctypes.WinDLL("kernel32", use_last_error=True)
_psapi = ctypes.WinDLL("psapi", use_last_error=True)


class PROCESS_MEMORY_COUNTERS(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD),
                ("PeakWorkingSetSize", ctypes.c_size_t), ("WorkingSetSize", ctypes.c_size_t),
                ("QuotaPeakPagedPoolUsage", ctypes.c_size_t), ("QuotaPagedPoolUsage", ctypes.c_size_t),
                ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t), ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
                ("PagefileUsage", ctypes.c_size_t), ("PeakPagefileUsage", ctypes.c_size_t)]


class IO_COUNTERS(ctypes.Structure):
    _fields_ = [(n, ctypes.c_ulonglong) for n in ("r", "w", "o", "rb", "wb", "ob")]


class JOBOBJECT_BASIC_LIMIT_INFORMATION(ctypes.Structure):
    _fields_ = [("PerProcessUserTimeLimit", ctypes.c_longlong), ("PerJobUserTimeLimit", ctypes.c_longlong),
                ("LimitFlags", wintypes.DWORD), ("MinimumWorkingSetSize", ctypes.c_size_t),
                ("MaximumWorkingSetSize", ctypes.c_size_t), ("ActiveProcessLimit", wintypes.DWORD),
                ("Affinity", ctypes.c_size_t), ("PriorityClass", wintypes.DWORD),
                ("SchedulingClass", wintypes.DWORD)]


class JOBOBJECT_EXTENDED_LIMIT_INFORMATION(ctypes.Structure):
    _fields_ = [("BasicLimitInformation", JOBOBJECT_BASIC_LIMIT_INFORMATION), ("IoInfo", IO_COUNTERS),
                ("ProcessMemoryLimit", ctypes.c_size_t), ("JobMemoryLimit", ctypes.c_size_t),
                ("PeakProcessMemoryUsed", ctypes.c_size_t), ("PeakJobMemoryUsed", ctypes.c_size_t)]


class FILETIME(ctypes.Structure):
    _fields_ = [("lo", wintypes.DWORD), ("hi", wintypes.DWORD)]


_k32.CreateJobObjectW.restype = wintypes.HANDLE
_k32.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
_k32.QueryInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p,
                                           wintypes.DWORD, ctypes.c_void_p]
_k32.SetInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
_k32.TerminateJobObject.argtypes = [wintypes.HANDLE, wintypes.UINT]
_k32.CloseHandle.argtypes = [wintypes.HANDLE]
JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE = 0x2000


def new_job():
    """A job whose processes all die when it is closed (no orphaned grandchildren)."""
    job = _k32.CreateJobObjectW(None, None)
    if not job:
        raise OSError("CreateJobObjectW failed")
    info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION()
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    if not _k32.SetInformationJobObject(job, 9, ctypes.byref(info), ctypes.sizeof(info)):
        raise OSError("SetInformationJobObject failed")
    return job
_k32.GetCurrentProcess.restype = wintypes.HANDLE
_k32.SetProcessAffinityMask.argtypes = [wintypes.HANDLE, ctypes.c_size_t]
_k32.GetLogicalProcessorInformationEx.argtypes = [ctypes.c_int, ctypes.c_void_p, ctypes.POINTER(wintypes.DWORD)]
_psapi.GetProcessMemoryInfo.argtypes = [wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD]


class SPPI(ctypes.Structure):  # SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION
    _fields_ = [("Idle", ctypes.c_longlong), ("Kernel", ctypes.c_longlong), ("User", ctypes.c_longlong),
                ("Dpc", ctypes.c_longlong), ("Interrupt", ctypes.c_longlong), ("Count", ctypes.c_ulong)]


def _per_core_times() -> list[tuple[int, int]]:
    n = os.cpu_count() or 1
    buf = (SPPI * n)()
    got = ctypes.c_ulong()
    st = ctypes.windll.ntdll.NtQuerySystemInformation(8, ctypes.byref(buf), ctypes.sizeof(buf), ctypes.byref(got))
    if st != 0:
        raise OSError(f"NtQuerySystemInformation: {st:#x}")
    return [(c.Idle, c.Kernel + c.User) for c in buf[: got.value // ctypes.sizeof(SPPI)]]


def core_busy(mask: int, window_s: float = 1.0) -> dict:
    """Busy fraction per logical CPU in `mask` over `window_s`: the mean and the busiest one."""
    a = _per_core_times()
    time.sleep(window_s)
    b = _per_core_times()
    vals = []
    for i, ((i0, t0), (i1, t1)) in enumerate(zip(a, b)):
        if mask >> i & 1 and t1 > t0:
            vals.append(max(0.0, 1.0 - (i1 - i0) / (t1 - t0)))
    return {"mean": sum(vals) / len(vals) if vals else 0.0, "max": max(vals, default=0.0)}


def _ft(f: FILETIME) -> int:
    return (f.hi << 32) | f.lo


def cpu_busy(window_s: float = 0.2) -> float:
    """System-wide busy fraction over `window_s` (GetSystemTimes)."""
    def snap():
        i, k, u = FILETIME(), FILETIME(), FILETIME()
        _k32.GetSystemTimes(ctypes.byref(i), ctypes.byref(k), ctypes.byref(u))
        return _ft(i), _ft(k), _ft(u)
    i0, k0, u0 = snap()
    time.sleep(window_s)
    i1, k1, u1 = snap()
    total = (k1 - k0) + (u1 - u0)  # kernel time includes idle
    return 0.0 if total <= 0 else max(0.0, 1.0 - (i1 - i0) / total)


def core_masks() -> dict:
    """Affinity masks of the P-cores and E-cores (group 0) from EfficiencyClass."""
    n = wintypes.DWORD(0)
    _k32.GetLogicalProcessorInformationEx(0, None, ctypes.byref(n))  # RelationProcessorCore
    buf = ctypes.create_string_buffer(n.value)
    if not _k32.GetLogicalProcessorInformationEx(0, buf, ctypes.byref(n)):
        raise OSError(ctypes.get_last_error(), "GetLogicalProcessorInformationEx")
    raw, off, by_class = buf.raw, 0, {}
    while off < n.value:
        size = int.from_bytes(raw[off + 4:off + 8], "little")
        eff = raw[off + 9]
        mask = int.from_bytes(raw[off + 32:off + 40], "little")
        by_class[eff] = by_class.get(eff, 0) | mask
        off += size
    hi = max(by_class)
    p = by_class[hi]
    e = 0
    for k, v in by_class.items():
        if k != hi:
            e |= v
    return {"p_mask": p, "e_mask": e, "classes": {str(k): hex(v) for k, v in sorted(by_class.items())}}


def pin_to_p_cores() -> int:
    m = core_masks()["p_mask"]
    if not _k32.SetProcessAffinityMask(_k32.GetCurrentProcess(), m):
        raise OSError(ctypes.get_last_error(), "SetProcessAffinityMask")
    return m


# ------------------------------------------------------------------ running

class Run:
    __slots__ = ("rc", "ms", "sha", "nbytes", "err", "peak_ws", "peak_job", "in_job")

    def __init__(self):
        self.rc = None
        self.ms = None
        self.sha = None
        self.nbytes = 0
        self.err = ""
        self.peak_ws = None
        self.peak_job = None
        self.in_job = False


def timed(cmd: list[str], cwd: Path, *, memory: bool = False, stdin_bytes: bytes | None = None,
          env: dict | None = None, timeout: int = TIMEOUT_S) -> Run:
    """Run once. stdout is streamed into SHA-256 (never stored); stderr keeps its tail.

    Wall time is from just before process creation to the end of `wait()`; the stdout
    reader runs on a thread so a large output never blocks the child.
    With `memory`, the process runs in a job object and peak memory is recorded
    (job assignment happens right after creation, so very early allocations may be missed;
    the same for every tool).
    """
    r = Run()
    h = hashlib.sha256()
    err_tail = bytearray()
    # Every timed run is in a kill-on-close job (same cost for every tool), so a timeout
    # takes the whole process tree down and the job's peak commit is available.
    job = new_job()
    t0 = time.perf_counter_ns()
    p = subprocess.Popen(cmd, cwd=cwd, stdin=subprocess.PIPE if stdin_bytes is not None else subprocess.DEVNULL,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env)
    r.in_job = bool(_k32.AssignProcessToJobObject(job, int(p._handle)))  # type: ignore[attr-defined]

    def pump_out():
        while True:
            b = p.stdout.read(65536)
            if not b:
                break
            h.update(b)
            r.nbytes += len(b)

    def pump_err():
        while True:
            b = p.stderr.read(65536)
            if not b:
                break
            err_tail.extend(b)
            del err_tail[:-4000]

    ts = [threading.Thread(target=pump_out, daemon=True), threading.Thread(target=pump_err, daemon=True)]
    for t in ts:
        t.start()
    if stdin_bytes is not None:
        try:
            p.stdin.write(stdin_bytes)
            p.stdin.close()
        except OSError:
            pass
    try:
        r.rc = p.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        _k32.TerminateJobObject(job, 1)
        p.kill()
        r.rc = "timeout"
        p.wait()
    r.ms = (time.perf_counter_ns() - t0) / 1e6
    if r.rc == "timeout":
        for t in ts:
            t.join(timeout=10)
    else:
        for t in ts:
            t.join(timeout=60)
    if memory:
        pmc = PROCESS_MEMORY_COUNTERS()
        pmc.cb = ctypes.sizeof(pmc)
        _psapi.GetProcessMemoryInfo(int(p._handle), ctypes.byref(pmc), pmc.cb)  # type: ignore[attr-defined]
        info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION()
        ok = _k32.QueryInformationJobObject(job, 9, ctypes.byref(info), ctypes.sizeof(info), None)
        r.peak_ws = pmc.PeakWorkingSetSize
        r.peak_job = info.PeakJobMemoryUsed if (ok and r.in_job) else None
    _k32.CloseHandle(job)
    r.sha = h.hexdigest()
    r.err = bytes(err_tail).decode("utf-8", "replace")
    return r


def sh(cmd: list[str], cwd: Path | None = None, timeout: int = 600, env: dict | None = None) -> subprocess.CompletedProcess:
    """Untimed helper run. A timeout is returned as exit code -999 (never raised), so one slow
    analysis cannot stop a phase; callers record it."""
    try:
        return subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=timeout, env=env)
    except subprocess.TimeoutExpired:
        return subprocess.CompletedProcess(cmd, -999, "", f"timeout after {timeout} s")


def sha256_file(p: Path) -> str:
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()


def sha256_tree(d: Path) -> str:
    """Order-independent hash of every file (relative path + content) under `d`."""
    h = hashlib.sha256()
    for f in sorted(x for x in Path(d).rglob("*") if x.is_file()):
        h.update(str(f.relative_to(d)).replace("\\", "/").encode())
        h.update(hashlib.sha256(f.read_bytes()).digest())
    return h.hexdigest()


# ------------------------------------------------------------------ samples

class Sink:
    """Append-only JSONL writer for raw samples; flushes every line."""

    def __init__(self, path: Path):
        path.parent.mkdir(parents=True, exist_ok=True)
        self.f = open(path, "a", encoding="utf-8", newline="\n")

    def put(self, **rec) -> None:
        rec.setdefault("t", dt.datetime.now().isoformat(timespec="milliseconds"))
        self.f.write(json.dumps(rec, separators=(",", ":")) + "\n")
        self.f.flush()

    def close(self) -> None:
        self.f.close()


def redact(s: str) -> str:
    home = str(Path.home())
    return s.replace(home, "~").replace(home.replace("\\", "/"), "~")


# ------------------------------------------------------------------ environment

def _ps(cmd: str) -> str:
    return sh(["powershell", "-NoProfile", "-Command", cmd]).stdout.strip()


def environment() -> dict:
    power = sh(["powercfg", "/getactivescheme"]).stdout.strip()
    m = re.search(r"\((.*)\)", power)
    mp = _ps("try { $s = Get-MpComputerStatus; '' + $s.RealTimeProtectionEnabled + '|' + $s.AMProductVersion } catch { 'unavailable' }")
    return {
        "date": dt.datetime.now().isoformat(timespec="seconds"),
        "cpu": _ps("(Get-CimInstance Win32_Processor | Select-Object -First 1).Name"),
        "cores": _ps("$p = Get-CimInstance Win32_Processor | Select-Object -First 1; '' + $p.NumberOfCores + ' cores / ' + $p.NumberOfLogicalProcessors + ' threads'"),
        "max_mhz": _ps("(Get-CimInstance Win32_Processor | Select-Object -First 1).MaxClockSpeed"),
        "ram_gb": _ps("[math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)"),
        "os": f"{platform.system()} {platform.release()} ({platform.version()})",
        "power_plan": m.group(1) if m else power,
        "defender_realtime": mp,
        "python": platform.python_version(),
        "core_masks": core_masks(),
        "uptime_h": round(_uptime_h(), 2),
    }


def _uptime_h() -> float:
    _k32.GetTickCount64.restype = ctypes.c_ulonglong
    return _k32.GetTickCount64() / 3.6e6


def work_figures(d: dict) -> dict:
    """Work units and calls per second from `overrust cost --json`, with its clipped flag.

    Units as registered: on-change-strict, action + 0.25 * (value + condition_value), summed
    over scenarios. `clipped` is True when a tick budget or the action cap cut the run short, so
    the work is a lower bound (fidelity gap 7); None when the build predates the flag.
    """
    clipped = d.get("clipped")
    if clipped is not None and not isinstance(clipped, bool):
        raise ValueError(f"unexpected clipped value {clipped!r}")
    units = calls = 0.0
    for s in d["scenarios"]:
        p = s["per_second"]["on-change-strict"]
        units += p["action"] + 0.25 * (p["value"] + p["condition_value"])
        calls += p["call_subroutine"]
    return {"scenarios": tuple(s["name"] for s in d["scenarios"]), "units": units, "calls": calls,
            "clipped": clipped}
