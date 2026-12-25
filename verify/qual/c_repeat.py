"""Oracle (f): determinism: three compiles of a feature program, with its tests, give byte-identical text,
and two `overrust test` runs give the same verdicts.

Cannot see: a difference that needs another machine, another folder name or another thread count."""

import forgework as fw
from core import Finding
from tool import Work


def cases(ctx, seeds, start=0):
    return fw.cases("repeat", ctx, seeds, start, run)


def run(ctx, p):
    if not fw.fit(ctx, p):
        return []
    with Work(p.files()) as w:
        texts = [ctx.exe.compile(w.path, *p.flags, "-q", "--no-analysis") for _ in range(3)]
    if any(t.code for t in texts):
        f = fw.refusal(ctx, p, next(t for t in texts if t.code), "the mode")
        return [f] if f else []
    found = []
    if len({t.out for t in texts}) > 1:
        found.append(Finding("repeat", "two compiles of one program differ", f"row {p.row}", p.files(),
                             f"overrust compile main.ovr {' '.join(p.flags)} (three times)"))
    a, b = fw.tests(ctx, p)[1], fw.tests(ctx, p)[1]
    if a != b:
        found.append(Finding("repeat", "two test runs of one program differ",
                             f"{ {k: (a.get(k), b.get(k)) for k in set(a) | set(b) if a.get(k) != b.get(k)} }",
                             p.files(), f"overrust test main.ovr {' '.join(p.flags)} (twice)"))
    ctx.count("repeat: programs repeated")
    return found
