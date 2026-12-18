"""What the checks share: cases, findings, and compiling with the reasons a build may not."""

import collections
import re
import threading
from dataclasses import dataclass, field
from typing import Callable, Optional

from owtext import parse
from tool import Starved, Work, crashed, first_error

FLAGS = [(), ("--no-opt",), ("--goal", "size"), ("--goal", "speed"), ("--goal", "5"), ("--portable",),
         ("--experimental", "all"), ("--experimental", "all", "--no-opt"),
         ("--experimental", "all", "--goal", "size"), ("--experimental", "all", "--goal", "speed")]

LOCK = threading.Lock()


@dataclass
class Finding:
    """One thing a build did wrong. `signature` groups findings with one cause, as far as is known."""
    kind: str
    signature: str
    message: str
    files: dict
    command: str = ""
    detail: str = ""
    shows: Optional[Callable] = None        # shows(files): still there? For the reducer.
    note: bool = False                      # recorded, but does not fail the build
    known: Optional[str] = None             # the id in corpus.py of a defect already known, if it is one


@dataclass
class Case:
    check: str
    id: str
    run: Callable                           # run(ctx) -> list of Finding


@dataclass
class Context:
    exe: object
    sim: object
    baseline: object
    repo: str
    deep: bool
    counts: collections.Counter = field(default_factory=collections.Counter)
    notes: dict = field(default_factory=dict)       # facts a check lists, with no verdict
    confirmed: set = field(default_factory=set)     # the commands a hang was confirmed for

    def patient(self, what, run):
        """`run(limit)`, and once more with three times the limit if it ran out of time, so that a busy
        machine is not taken for a hang. One confirmation a command is enough; they cost the most."""
        try:
            r = run(self.exe.limit)
        except Starved:
            return run(self.exe.limit * 3)
        if r.timed_out and what not in self.confirmed:
            r = run(self.exe.limit * 3)
            if r.timed_out:
                self.confirmed.add(what)
        return r

    def count(self, what, n=1):
        with LOCK:
            self.counts[what] += n


def pick_flags(seed, plain=2):
    """Default flags for most seeds, every other set in turn for the rest."""
    return () if seed % plain == 0 else FLAGS[1 + (seed // plain) % (len(FLAGS) - 1)]


def broken(result):
    """How a command failed as a command: `hang`, `crash`, or None."""
    return "hang" if result.timed_out else "crash" if crashed(result) else None


def command_of(result):
    return "overrust " + " ".join(result.args)


def compile_files(ctx, work, flags=(), quiet=True):
    """Compile main.ovr of a work folder. Returns (text or None, Finding or None)."""
    r = ctx.patient("compile", lambda limit: ctx.exe.compile(
        work.path, *flags, *(["-q", "--no-analysis"] if quiet else []), limit=limit))
    return verdict(ctx, r, work.files, flags)


def verdict(ctx, r, files, flags=()):
    how = broken(r)
    if how:
        return None, Finding(how, f"{how}: compile", f"`{command_of(r)}` {said(r)}", files, command_of(r),
                             r.err[-2000:], lambda f: broken(again(ctx, f, flags)) == how)
    if r.code != 0:
        code, text = first_error(r) or ("?", r.err.strip()[:200])
        big = re.search(r"uses (\d+) elements, over the Workshop limit of 32768", text) if code == "E0501" else None
        if big and int(big.group(1)) > 32768:   # the generator made it too big: rightly refused
            return None, Finding("refused", "too big for the Workshop (E0501), rightly refused", f"{code}: {text}",
                                 files, command_of(r), "", None, True)
        return None, Finding("refused", f"refused {code}", f"{code}: {text}", files, command_of(r),
                             r.err[:3000], refusal_stays(ctx, code, flags))
    return r.out, None


def said(r):
    return f"was still running after {r.seconds:.0f} s" if r.timed_out else f"ended with {r.code}"


def again(ctx, files, flags=(), exe=None):
    with Work(files) as w:
        return (exe or ctx.exe).compile(w.path, *flags, "-q", "--no-analysis", limit=3)


def refusal_stays(ctx, code, flags):
    """For the reducer: the same refusal, of a program the inlined form or the baseline accepts. Without
    that second half it would happily cut a program down to a real mistake."""
    from gen import inline

    def shows(files):
        r = again(ctx, files, flags)
        if r.timed_out or r.code == 0 or (first_error(r) or ("",))[0] != code:
            return False
        if ctx.baseline and again(ctx, files, flags, ctx.baseline).code == 0:
            return True
        other = inline(files)
        return other != files and again(ctx, other, flags).code == 0
    return shows


def read(ow):
    """Parse a compiled text; one this harness cannot read is an error of the harness, said as such."""
    text = parse(ow)
    if not text.rules:
        raise ValueError("the compiled text has no rules")
    return text
