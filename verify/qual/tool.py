"""Running the compiler: every process has a time limit, and nothing else talks to the binary."""

import json
import os
import re
import subprocess
import tempfile
import time
from collections import namedtuple

from proc import Child

Result = namedtuple("Result", "code out err timed_out seconds args cpu", defaults=[None])

CRASH = re.compile(r"panicked at|internal (compiler )?error|stack overflow|RUST_BACKTRACE", re.I)
ERROR = re.compile(r"error\[(E\d+)\]: ([^\n]*)")


def run(args, cwd, limit, stdin=None):
    """Run one process to its end or to `limit` seconds. Output is bytes decoded as UTF-8."""
    start = time.perf_counter()
    env = {**os.environ, "NO_COLOR": "1"}
    p = Child(args, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
              stdin=subprocess.PIPE if stdin is not None else subprocess.DEVNULL)
    try:
        try:
            out, err = p.communicate(stdin, timeout=limit)
            late = False
        except subprocess.TimeoutExpired:
            p.kill_tree()                   # all of it: a grandchild would hold the pipes open
            out, err = p.communicate()
            late = True
    finally:
        p.end()
        for pipe in (p.stdin, p.stdout, p.stderr):
            if pipe:
                pipe.close()
    return Result(p.returncode, out.decode("utf-8", "replace"), err.decode("utf-8", "replace"), late,
                  time.perf_counter() - start, [str(a) for a in args[1:]], p.cpu)


def first_error(r):
    """(code, message) of the first error in a result, or None."""
    m = ERROR.search(r.err) or ERROR.search(r.out)
    return (m.group(1), m.group(2)) if m else None


def crashed(r):
    """A panic, an internal error or a death by signal; a refusal exits with 1 and is not a crash."""
    if r.timed_out:
        return False
    return bool(CRASH.search(r.err)) or r.code not in (0, 1, 2)


class Starved(Exception):
    """Out of time without having computed: it waited, for a busy disk or for ever. That is no endless
    compile, and which of the two it is cannot be told here, so it is an error of the run, not a finding."""


BUSY = 0.1                  # of its time, for a process that ran out of it to count as computing


def judged(r):
    if r.timed_out and r.cpu is not None and r.cpu < BUSY * r.seconds:
        raise Starved(f"{r.args[0]} used {r.cpu:.1f} s of processor time in {r.seconds:.0f} s: it was waiting. "
                      "If it happens again on a quiet machine, it is a deadlock")
    return r


class Build:
    """One compiler binary."""

    FORCED = ("compile", "test", "check", "stats", "explain")    # the verbs that take `--flags`

    def __init__(self, exe, limit, extra=()):
        self.exe = os.path.abspath(exe)
        self.limit = limit
        self.extra = tuple(extra)
        self.name = os.path.splitext(os.path.basename(exe))[0]

    def __call__(self, *args, cwd, limit=None, stdin=None):
        # `--flags` go last, so they win over a case's own choice (the compiler takes the last one given).
        forced = self.extra if args and args[0] in self.FORCED else ()
        return judged(run([self.exe, *args, *forced], cwd, limit or self.limit, stdin))

    def compile(self, cwd, *flags, file="main.ovr", limit=None):
        return self("compile", file, *flags, cwd=cwd, limit=limit)


def messages_of(build, cwd, *flags, limit=None):
    """(Result, messages) of `check`: every one, or where the build has no `--all-diagnostics`, those it
    shows. The messages are dicts."""
    args = ("check", "main.ovr", *flags, "--message-format", "json")
    r = build(*args, "--all-diagnostics", cwd=cwd, limit=limit)
    if "unknown option `--all-diagnostics`" in r.err:
        r = build(*args, cwd=cwd, limit=limit)
    return r, [json.loads(x) for x in r.err.splitlines() if x.startswith("{")]


class Work:
    """A folder for one program, removed when done."""

    def __init__(self, files=None):
        self.files = dict(files or {})

    def __enter__(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="orqual-", ignore_cleanup_errors=True)
        self.path = self.root = self._tmp.name
        self.put(self.files)
        return self

    def put(self, files):
        for name, text in files.items():
            target = os.path.join(self.path, name)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            with open(target, "w", encoding="utf-8", newline="\n") as f:
                f.write(text)

    def __exit__(self, *exc):
        self._tmp.cleanup()


GLOBAL_LINE = re.compile(r"^    (\w+) = (.*)$")


def number(text):
    try:
        v = float(text)
    except ValueError:
        return text
    return int(v) if v == int(v) else v


def final_globals(out):
    """The final globals `simulate` prints, or None when the report has none."""
    _, found, rest = out.partition("global variables at the end:\n")
    if not found:
        return None
    values = {}
    for line in rest.splitlines():
        m = GLOBAL_LINE.match(line)
        if not m:
            break
        values[m.group(1)] = number(m.group(2))
    return values


def simulate(sim, cwd, ow, seconds, scenario="bots"):
    """Run Workshop text exactly as written; no scenario is the default world of four players. Returns (globals or None, Result, clipped)."""
    with open(os.path.join(cwd, "run.ow"), "w", encoding="utf-8", newline="\n") as f:
        f.write(ow)
    r = sim("simulate", "run.ow", "--no-opt", "-q", "--no-analysis", "--seconds", str(seconds),
            *(("--scenario", scenario) if scenario else ()), cwd=cwd)
    return final_globals(r.out), r, "WARNING: clipped" in r.out
