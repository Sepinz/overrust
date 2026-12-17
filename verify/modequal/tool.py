"""Running the compiler for modequal: every process has a time limit and dies whole when it runs out
(proc.py, copied unchanged from verify/qual), and every command is recorded so that each number in the
report can name the command that produced it."""

import os
import shutil
import subprocess
import threading
import time
from dataclasses import dataclass, field

from proc import Child

LIMIT = 120.0               # seconds one command may take before it is killed


@dataclass
class Result:
    cmd: str                # the command's id in the report, `c12`
    code: int
    out: str
    err: str
    timed_out: bool
    seconds: float

    @property
    def ok(self):
        return self.code == 0 and not self.timed_out


@dataclass
class Command:
    id: str
    argv: list
    cwd: str
    seconds: float = 0.0
    code: int = None
    timed_out: bool = False
    stdin: str = None       # what was given on standard input, named (not its bytes)


class LowDisk(Exception):
    """Less free disk than the run was told to keep."""


@dataclass
class Runner:
    """One compiler binary, the folder commands are shown relative to, and the record of commands."""
    exe: str
    root: str               # commands are shown with paths relative to this folder where they are inside it
    limit: float = LIMIT
    min_disk_gb: float = 5.0
    disk_path: str = "."
    commands: list = field(default_factory=list)
    _lock: threading.Lock = field(default_factory=threading.Lock)
    _last_disk: float = 0.0

    def check_disk(self, force=False):
        now = time.monotonic()
        if not force and now - self._last_disk < 60:
            return
        self._last_disk = now
        free = shutil.disk_usage(self.disk_path).free / 2 ** 30
        if free < self.min_disk_gb:
            raise LowDisk(f"{free:.1f} GB free where the output goes, under the {self.min_disk_gb:g} GB kept")

    def show(self, argv, cwd=None):
        """A command as it can be typed again from `root`."""
        parts = []
        for i, a in enumerate(argv):
            a = str(a)
            if os.path.isabs(a) and i > 0:
                a = rel(a, self.root)
            parts.append(a)
        text = " ".join(quote(p) for p in parts)
        if cwd and os.path.normcase(os.path.abspath(cwd)) != os.path.normcase(os.path.abspath(self.root)):
            text = f"(in {rel(cwd, self.root)}) {text}"
        return text

    def run(self, args, cwd=None, limit=None, stdin=None, stdin_name=None, exe=None):
        """Run `exe args` (the runner's binary unless another is named) to its end or its limit."""
        self.check_disk()
        argv = [exe or self.exe, *[str(a) for a in args]]
        with self._lock:
            c = Command(f"c{len(self.commands) + 1}", argv, cwd or self.root,
                        stdin=stdin_name if stdin is not None else None)
            self.commands.append(c)
        code, out, err, late, seconds = execute(argv, cwd or self.root, limit or self.limit, stdin)
        c.seconds, c.code, c.timed_out = seconds, code, late
        return Result(c.id, code, out, err, late, seconds)

    def line(self, cmd_id):
        """The command with this id, as text."""
        c = self.commands[int(cmd_id[1:]) - 1]
        exe = c.argv[0]
        name = "overrust" if os.path.normcase(exe) == os.path.normcase(self.exe) else rel(exe, self.root)
        text = self.show([name, *c.argv[1:]], c.cwd)
        return text + (f" < {c.stdin}" if c.stdin else "")

    def table(self):
        return [{"id": c.id, "command": self.line(c.id), "exit": c.code, "timed_out": c.timed_out,
                 "seconds": round(c.seconds, 3)} for c in self.commands]


def execute(argv, cwd, limit, stdin=None):
    """(exit code, stdout, stderr, timed out, seconds). Output is decoded as UTF-8."""
    start = time.perf_counter()
    env = {**os.environ, "NO_COLOR": "1"}
    p = Child(argv, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
              stdin=subprocess.PIPE if stdin is not None else subprocess.DEVNULL)
    try:
        try:
            out, err = p.communicate(stdin.encode("utf-8") if stdin is not None else None, timeout=limit)
            late = False
        except subprocess.TimeoutExpired:
            p.kill_tree()
            out, err = p.communicate()
            late = True
    finally:
        p.end()
        for pipe in (p.stdin, p.stdout, p.stderr):
            if pipe:
                pipe.close()
    return (p.returncode, out.decode("utf-8", "replace"), err.decode("utf-8", "replace"), late,
            time.perf_counter() - start)


def quote(p):
    """A word of a command, quoted where a shell would split or expand it."""
    return f'"{p}"' if not p or any(c in p for c in " \"'*?&|<>;()$`") else p


def rel(path, root):
    """`path` relative to `root` with forward slashes when it is inside it, else absolute."""
    a, r = os.path.abspath(path), os.path.abspath(root)
    try:
        p = os.path.relpath(a, r)
    except ValueError:              # another drive
        return a.replace("\\", "/")
    return a.replace("\\", "/") if p.startswith("..") else p.replace("\\", "/")
