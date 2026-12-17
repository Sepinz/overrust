"""Child processes that cannot outlive the harness.

An endless compile is one of the things this harness looks for, so a child must die with everything it
started when its time is up, when an exception or Ctrl+C ends the run, and when the harness itself is
killed from outside.

Windows: each child runs in a Job Object of its own that kills its processes when its last handle
closes. It is created suspended and resumed once it is in the job, so nothing it starts can escape. The
harness is in an outer job of the same kind, which its children are born into: that covers a child not
yet in its own job, and lists every process the harness started that is still alive.
POSIX: each child leads a session of its own and the whole group is killed. A small watchdog process
holds the read end of a pipe whose write end only the harness has; when that closes, however the
harness ended, it kills the groups still listed."""

import os
import signal
import subprocess
import sys
import threading
import time

WINDOWS = os.name == "nt"
_lock = threading.Lock()
_live = set()
MEMORY = 2048 * 2 ** 20     # bytes one child may commit; `set_memory` changes it, 0 is no cap


def set_memory(megabytes):
    """The cap on each child's memory from now on. The harness itself has none."""
    global MEMORY
    MEMORY = int(megabytes) * 2 ** 20
_stopping = threading.Event()


class Stopped(Exception):
    """The run is being ended: no new process starts."""


if WINDOWS:
    import ctypes
    from ctypes import wintypes as w

    _k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    _ntdll = ctypes.WinDLL("ntdll")

    class _Basic(ctypes.Structure):
        _fields_ = [("PerProcessUserTimeLimit", ctypes.c_int64), ("PerJobUserTimeLimit", ctypes.c_int64),
                    ("LimitFlags", w.DWORD), ("MinimumWorkingSetSize", ctypes.c_size_t),
                    ("MaximumWorkingSetSize", ctypes.c_size_t), ("ActiveProcessLimit", w.DWORD),
                    ("Affinity", ctypes.c_size_t), ("PriorityClass", w.DWORD), ("SchedulingClass", w.DWORD)]

    class _Extended(ctypes.Structure):
        _fields_ = [("Basic", _Basic), ("IoInfo", ctypes.c_uint64 * 6), ("ProcessMemoryLimit", ctypes.c_size_t),
                    ("JobMemoryLimit", ctypes.c_size_t), ("PeakProcessMemoryUsed", ctypes.c_size_t),
                    ("PeakJobMemoryUsed", ctypes.c_size_t)]

    MOST = 4096

    class _Pids(ctypes.Structure):
        _fields_ = [("Assigned", w.DWORD), ("InList", w.DWORD), ("Ids", ctypes.c_size_t * MOST)]

    _LIMITS, _PIDS, _KILL_ON_CLOSE, _SUSPENDED, _MEMORY = 9, 3, 0x2000, 0x4, 0x100
    _QUERY, _SYNCHRONIZE, _RUNNING = 0x1000, 0x100000, 0x102
    _k32.CreateJobObjectW.restype = w.HANDLE
    _k32.CreateJobObjectW.argtypes = [ctypes.c_void_p, w.LPCWSTR]
    _k32.SetInformationJobObject.argtypes = [w.HANDLE, ctypes.c_int, ctypes.c_void_p, w.DWORD]
    _k32.QueryInformationJobObject.argtypes = [w.HANDLE, ctypes.c_int, ctypes.c_void_p, w.DWORD, ctypes.c_void_p]
    _k32.AssignProcessToJobObject.argtypes = [w.HANDLE, w.HANDLE]
    _k32.TerminateJobObject.argtypes = [w.HANDLE, w.UINT]
    _k32.CloseHandle.argtypes = [w.HANDLE]
    _k32.GetCurrentProcess.restype = w.HANDLE
    _k32.OpenProcess.restype = w.HANDLE
    _k32.OpenProcess.argtypes = [w.DWORD, w.BOOL, w.DWORD]
    _k32.WaitForSingleObject.argtypes = [w.HANDLE, w.DWORD]
    _k32.QueryFullProcessImageNameW.argtypes = [w.HANDLE, w.DWORD, w.LPWSTR, ctypes.POINTER(w.DWORD)]
    _k32.GetProcessTimes.argtypes = [w.HANDLE] + [ctypes.c_void_p] * 4
    _ntdll.NtResumeProcess.argtypes = [w.HANDLE]
    _outer = None

    def _need(ok, what):
        if not ok:
            raise OSError(ctypes.get_last_error(), f"{what} failed: no process is started that could be left behind")
        return ok

    def _job(memory=0):
        job = _need(_k32.CreateJobObjectW(None, None), "CreateJobObject")
        info = _Extended()
        info.Basic.LimitFlags = _KILL_ON_CLOSE | (_MEMORY if memory else 0)
        info.ProcessMemoryLimit = memory
        _need(_k32.SetInformationJobObject(job, _LIMITS, ctypes.byref(info), ctypes.sizeof(info)),
              "SetInformationJobObject")
        return job

    def _enclose():
        """Put the harness itself in a job. The handle is never closed: the system does it at the end."""
        global _outer
        with _lock:
            if _outer is None:
                job = _job()
                _need(_k32.AssignProcessToJobObject(job, _k32.GetCurrentProcess()), "AssignProcessToJobObject")
                _outer = job

    def alive(pid):
        h = _k32.OpenProcess(_QUERY | _SYNCHRONIZE, False, pid)
        if not h:
            return False
        try:
            return _k32.WaitForSingleObject(h, 0) == _RUNNING
        finally:
            _k32.CloseHandle(h)

    def _image(pid):
        h = _k32.OpenProcess(_QUERY, False, pid)
        if not h:
            return ""
        try:
            size = w.DWORD(32768)
            name = ctypes.create_unicode_buffer(size.value)
            return name.value if _k32.QueryFullProcessImageNameW(h, 0, name, ctypes.byref(size)) else ""
        finally:
            _k32.CloseHandle(h)

    def started():
        """(pid, program) of every process the harness started, at any depth, that is alive."""
        if _outer is None:
            return []
        pids = _Pids()
        _need(_k32.QueryInformationJobObject(_outer, _PIDS, ctypes.byref(pids), ctypes.sizeof(pids), None),
              "QueryInformationJobObject")
        return [(p, _image(p)) for p in pids.Ids[:pids.InList] if p != os.getpid() and alive(p)]
else:
    _groups, _watch = {}, None
    _WATCHDOG = """import os, signal, sys
live = set()
for line in sys.stdin:
    (live.add if line[0] == "+" else live.discard)(int(line[1:]))
for pid in live:
    try:
        os.killpg(pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass
"""

    def _enclose():
        global _watch
        with _lock:
            if _watch is None:
                _watch = subprocess.Popen([sys.executable, "-I", "-c", _WATCHDOG], stdin=subprocess.PIPE, text=True,
                                          start_new_session=True)

    def _note(sign, pid):
        with _lock:
            _watch.stdin.write(f"{sign}{pid}\n")
            _watch.stdin.flush()

    def alive(pid):
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return False
        return True

    def started():
        out = []
        for pid, exe in list(_groups.items()):
            try:
                os.killpg(pid, 0)
                out.append((pid, exe))
            except ProcessLookupError:
                _groups.pop(pid, None)
        return out


class Child(subprocess.Popen):
    """A process and all it starts, as one thing. `end()` kills whatever of it is left."""

    def __init__(self, args, **more):
        if _stopping.is_set():
            raise Stopped
        _enclose()
        self._box = self.cpu = None
        if WINDOWS:
            box = _job(MEMORY)
            try:
                super().__init__(args, creationflags=_SUSPENDED, **more)
            except BaseException:
                _k32.CloseHandle(box)
                raise
            self._box = box
            try:
                _need(_k32.AssignProcessToJobObject(box, int(self._handle)), "AssignProcessToJobObject")
                if _ntdll.NtResumeProcess(int(self._handle)):
                    raise OSError("NtResumeProcess failed")
            except BaseException:
                self.kill()
                self.end()
                raise
        else:
            cap = MEMORY

            def limit():
                if cap:
                    import resource
                    resource.setrlimit(resource.RLIMIT_AS, (cap, cap))
            super().__init__(args, start_new_session=True, preexec_fn=limit, **more)
            _groups[self.pid] = args[0]
            _note("+", self.pid)
        with _lock:
            _live.add(self)
        if _stopping.is_set():              # `stop_all` may have looked just before this one was listed
            self.end()
            raise Stopped

    def _used(self):
        """Seconds of processor time of the child itself, read once it ended, or None where unknown."""
        if not WINDOWS:
            return None
        times = [ctypes.c_uint64() for _ in range(4)]
        ok = _k32.GetProcessTimes(int(self._handle), *map(ctypes.byref, times))
        return (times[2].value + times[3].value) / 1e7 if ok else None

    def end(self):
        """Kill the whole tree and wait for it. Safe to call again, and from another thread."""
        self.kill_tree()
        with _lock:
            _live.discard(self)
            box, self._box = self._box, None
        self.wait()
        if self.cpu is None:
            self.cpu = self._used()
        if WINDOWS and box:
            _k32.CloseHandle(box)

    def kill_tree(self):
        if WINDOWS:
            with _lock:                     # not while another thread closes the handle
                if self._box:
                    _k32.TerminateJobObject(self._box, 1)
        else:
            try:
                os.killpg(self.pid, signal.SIGKILL)
            except (ProcessLookupError, PermissionError):
                pass
            if self.pid in _groups:
                _note("-", self.pid)


def stop_all():
    """End the run: kill every child and let none start."""
    _stopping.set()
    with _lock:
        live = list(_live)
    for c in live:
        c.kill_tree()


def survivors(programs, patience=3):
    """The processes of these programs that the harness started and that are still alive after a moment:
    a killed process may take one to go. Each is killed; that there was one is for the caller to report."""
    names = {os.path.normcase(os.path.realpath(p)) for p in programs}
    end = time.monotonic() + patience
    while True:
        left = [(pid, exe) for pid, exe in started() if os.path.normcase(os.path.realpath(exe)) in names]
        if not left or time.monotonic() > end:
            break
        time.sleep(0.05)
    stop = signal.SIGTERM if WINDOWS else signal.SIGKILL
    for pid, _ in left:
        try:
            os.kill(pid, stop) if WINDOWS else os.killpg(pid, stop)
        except OSError:
            pass                            # it went by itself just now
    return left
