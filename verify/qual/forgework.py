"""What the feature checks share: their cases, fitting a program to its resource pressure, running its
tests, and naming a failure that one feature alone explains as a known defect."""

import json
import re
import threading

import forge
from core import Case, Finding, broken, command_of
from tool import Work, first_error, simulate

ROWS = {}                   # (strength, seed, experimental): rows
FITTED = {}                 # (seed, row): the largest filler count that compiles
LOCK = threading.Lock()
SETTLE = 3                  # seconds of simulation after which the mode's outputs are settled
LIMIT = re.compile(r"too many |out of (global|player) variables|over the Workshop limit|Workshop allows")
SKIP = re.compile(r"^(_|fill|pfill|bulk$|fills$|n_el$)")  # compiler names, fillers, element counts


def experimental(ctx):
    """The experimental passes of the build, each a level of `flags` in deep runs."""
    r = ctx.exe("--experimental", "help", cwd=ctx.repo)
    return tuple(re.findall(r"^    ([a-z0-9-]+) ", r.out + r.err, re.M))


def cases(check, ctx, seeds, start, run):
    """One case per row of the covering array: pairwise in fast runs, 3-wise with every experimental pass
    alone as a flag level in deep runs. `seeds` caps the number of rows."""
    key = (3 if ctx.deep else 2, start, experimental(ctx) if ctx.deep else ())
    with LOCK:
        if key not in ROWS:
            ROWS[key] = forge.rows(*key)
    for i, row in enumerate(ROWS[key][:seeds]):
        yield Case(check, f"{start}/{i}", lambda c, row=row, i=i: run(c, forge.program(row, start * 100000 + i)))


def compile_mode(ctx, p, fill=None, flags=None, exe=None, tests=False):
    with Work(p.files(tests, fill)) as w:
        return (exe or ctx.exe).compile(w.path, *(p.flags if flags is None else flags), "-q", "--no-analysis")


def fit(ctx, p):
    """Set `p.filler` to the margin below the most fillers the mode compiles with. False when even none
    does (then the case is not about pressure)."""
    kind = p.row["pressure"]
    if kind == "none":
        return True
    key = (p.seed, tuple(sorted((k, v) for k, v in p.row.items() if k not in ("margin", "test"))))
    with LOCK:
        best = FITTED.get(key)
    if best is None:
        ok = lambda n: compile_mode(ctx, p, n).code == 0
        if not ok(0):
            return False
        lo, hi = 0, 160 if kind != "elements" else 1000
        if kind == "elements":
            while ok(hi):
                lo, hi = hi, hi * 2
                if hi > 64000:
                    return False
        elif ok(hi):
            return False                # no limit met: nothing to press against
        while hi - lo > 1:
            mid = (lo + hi) // 2
            lo, hi = (mid, hi) if ok(mid) else (lo, mid)
        best = lo
        with LOCK:
            FITTED[key] = best
        ctx.count(f"forge: fitted {kind}")
    p.filler = max(0, best - p.row["margin"])
    return True


def tests(ctx, p, files=None, flags=None):
    """(Result, {test name: (result, message)}) of `overrust test`."""
    with Work(files or p.files()) as w:
        r = ctx.patient("test", lambda limit: ctx.exe("test", "main.ovr", *(p.flags if flags is None else flags), "-q",
                                                       "--message-format", "json", cwd=w.path, limit=limit * 3))
    out = {}
    for line in r.out.splitlines():
        if line.startswith("{"):
            try:
                x = json.loads(line)
            except ValueError:
                continue
            if x.get("type") == "test":
                out[x["name"]] = (x.get("result"), x.get("message") or "")
    return r, out


def finals(ctx, ow, seconds=SETTLE, scenario=None):
    with Work({}) as w:
        values, r, clipped = simulate(ctx.sim, w.path, ow, seconds, scenario)
    return (None if clipped else values), r


def outcomes(values):
    return {k: v for k, v in (values or {}).items() if not SKIP.match(k)}


def limited(message):
    """A test's build refused for a Workshop limit: accepted near the limits (round 8)."""
    return bool(LIMIT.search(message))


def first_code(r):
    m = re.search(r'"code":"(E\d+)"[^\n]*?"message":"([^"]*)"', r.out + r.err) or \
        re.search(r"error\[(E\d+)\]: ([^\n]*)", r.out + r.err)
    return (m.group(1), m.group(2)) if m else first_error(r)


# --- Naming a failure: which one feature, taken away, makes it go ---

ABLATIONS = [
    ("pkg", lambda row: {**row, "pkg": "mode_only" if row["pkg"] == "nested" else "none"},
     lambda p: "R8-1" if any(l.startswith("global tkcfg") or l.startswith("global basecfg") for l in
                             p.packages.get("tk", ([],))[0] + p.packages.get("base", ([],))[0]) else "R8-2"),
    ("pressure", lambda row: {**row, "pressure": "none"}, lambda p: "R8-3"),
    ("flags", lambda row: {**row, "flags": "default"},
     lambda p: "R7-2" if "size" in p.flags else "R7-1"),
    ("test", lambda row: {**row, "test": "plain"}, lambda p: "R7-3" if p.row["test"] == "writes" else None),
    ("names", lambda row: {**row, "names": "none"}, lambda p: "R6-3" if p.row["names"] == "std_method" else None),
]


# What a feature explains in `frozen` (the compiled mode changes): round 4's leak of a test-only library.
FROZEN = {"pkg": lambda p: "R4-2a", "pressure": lambda p: None, "flags": lambda p: None, "test": lambda p: None,
          "names": lambda p: {"pkg_method": "N8", "std_method": "R5-3"}.get(p.row["names"])}


def attribute(ctx, p, still, check="verdicts"):
    """The known defect a failure is, found by taking one feature away at a time: `still(program)` says
    whether the failure is still there. None when no one feature explains it (a new finding). The labels are
    those of `verdicts` (a right test not run); `frozen` has its own."""
    for name, change, label in ABLATIONS:
        if check == "frozen":
            label = FROZEN[name]
        row = change(p.row)
        if row == p.row:
            continue
        q = forge.program(row, p.seed)
        if q.row["pressure"] != "none" and not fit(ctx, q):
            continue
        try:
            if not still(q) and label(p):   # a feature whose removal explains it but names no defect: go on
                ctx.count(f"forge: explained by {name}")
                return label(p)
        except Exception:       # the ablated program could not be judged: no attribution from it
            continue
    return None


def refusal(ctx, p, r, what):
    """A Finding for a mode or test build that does not compile, or None when the build is right to refuse."""
    how = broken(r)
    code, text = first_code(r) or ("?", (r.err or r.out).strip()[:200])
    if how:
        return Finding(how, f"{how}: {what}", f"`{command_of(r)}`", p.files(), command_of(r), r.err[-2000:])
    if limited(text) and p.row["pressure"] != "none":
        ctx.count(f"forge: {what} at a limit, rightly refused")
        return None
    return Finding("refused", f"{what} refused {code}", f"{code}: {text}", p.files(), command_of(r), r.err[:3000])


def without_tests(files):
    """The project with no test, no helper and no package only tests use: for shrinking a difference."""
    from reduce import items
    lines = [("main.ovr", x) for x in files["main.ovr"].splitlines() if x.strip()]
    keep = []
    for g in items(lines):
        text = "\n".join(lines[i][1] for i in g)
        if text.lstrip().startswith("#[test") or re.match(r"\s*fn helper\(", text):
            continue
        keep += [lines[i][1] for i in g]
    out = {n: t for n, t in files.items() if not n.startswith("tk/")}
    out["main.ovr"] = "\n".join(keep) + "\n"
    if "overrust.toml" in out:
        out["overrust.toml"] = "".join(x for x in out["overrust.toml"].splitlines(True) if not x.startswith("tk = "))
    return out
