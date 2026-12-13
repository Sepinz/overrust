"""Check 7: the same program gives the same bytes: run after run, in another folder, from another working
directory, by a relative or an absolute path, and to standard output or to a file.

The messages must be the same in order too, and the source map. A path the user typed may show in them,
so they are compared only between runs that typed the same one."""

import os

import c_live
import gen
from core import Case, Finding, command_of, pick_flags, verdict
from shapes import shape
from tool import Work, messages_of

SEEDS = 600_000
RUNS = 4


def cases(ctx, seeds, start=0):
    for seed in range(start, start + seeds):
        for mode in (*gen.MODES, "shape", "live"):
            yield Case("determinism", f"{mode}/{seed}", lambda c, m=mode, s=seed: run(c, m, s))


def source(mode, seed):
    if mode == "shape":
        s = shape(seed + SEEDS)
        return {"main.ovr": s.files["main.ovr"] + "\n".join(x for t in s.tests for x in t) + "\n"}
    if mode == "live":
        return c_live.program(seed + SEEDS)[0]
    # A rule without a title and one with a title twice, for the names the compiler makes up.
    return gen.generate(seed + SEEDS, mode, seed % 2 == 0).text(["rule {", "    acc = cfg;", "}"] * 2)


def run(ctx, mode, seed):
    files, flags = source(mode, seed), pick_flags(seed)
    quiet = (*flags, "-q", "--no-analysis")
    with Work(files) as w, Work({f"a b/{n}": t for n, t in files.items()}) as other:
        first = ctx.patient("compile", lambda limit: ctx.exe.compile(w.path, *quiet, limit=limit))
        if first.timed_out:
            return [verdict(ctx, first, files, flags)[1]]
        said = messages_of(ctx.exe, w.path, *flags)[1]
        maps, found = [], []
        for i in range(RUNS if ctx.deep else 2):
            r = ctx.exe.compile(w.path, *quiet, "-o", "o.ow", "--source-map", "o.map")
            found += differ("from one run to the next", first, r, files, read(w.path, "o.ow"))
            maps.append(read(w.path, "o.map"))
            if messages_of(ctx.exe, w.path, *flags)[1] != said:
                found.append(Finding("determinism", "the messages change from one run to the next", mode, files,
                                     "overrust check main.ovr"))
        if len(set(maps)) > 1:
            found.append(Finding("determinism", "the source map changes from one run to the next", mode, files,
                                 command_of(r)))
        for what, cwd, path in (("in another folder", os.path.join(other.path, "a b"), "main.ovr"),
                                ("from another working directory", other.path, os.path.join("a b", "main.ovr")),
                                ("by an absolute path", w.path, os.path.join(other.path, "a b", "main.ovr"))):
            found += differ(what, first, ctx.exe.compile(cwd, *quiet, file=path), files)
    ctx.count("determinism: programs compiled again, " + ("compiled" if first.code == 0 else "refused"))
    return found[:1]


def read(folder, name):
    try:
        with open(os.path.join(folder, name), encoding="utf-8") as f:
            return f.read()
    except FileNotFoundError:
        return None                 # refused: `differ` compares the exit codes


def differ(what, first, r, files, text=None):
    out = r.out if text is None else text
    if r.code == first.code and (r.code != 0 or out == first.out):
        return []
    return [Finding("determinism", f"the output changes {what}", f"exit codes {first.code} and {r.code}", files,
                    command_of(r), f"first:\n{first.out}\n\nthen:\n{out}")]
