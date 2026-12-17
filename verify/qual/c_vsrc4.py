"""Oracle (c): the candidate against the baseline (the released build: rc.5 by default since 17 December, rc.4
before; the check, its counts and its finding names keep rc.4's name): the mode alone, in the simulator's default and
`bots` worlds, gives the same user globals; and the candidate gives the values its source computes.

rc.4 compiles without the row's flags when it does not know them, and a program rc.4 refuses (traits with
provided methods and other later features) is counted, not judged. Where the two differ and the
candidate has the source's values, rc.4 was wrong: a note. Cannot see: players' own variables, texts and
effects; timing within a second."""

import forgework as fw
from c_behaviour import against_source, differences, ends, finding


def cases(ctx, seeds, start=0):
    return fw.cases("vsrc4", ctx, seeds, start, run)


def run(ctx, p):
    if not fw.fit(ctx, p):
        return []
    mine, r = ends(ctx, p)
    if mine is None:
        f = fw.refusal(ctx, p, r, "the mode")
        return [f] if f else []
    found = []
    wrong = against_source(p, mine)
    if wrong:
        found.append(finding("source", "the mode does not compute what its source says", f"{wrong}", p,
                             f"overrust compile main.ovr {' '.join(p.flags)} && overrust simulate"))
    if ctx.baseline is None:
        return found
    old, r = ends(ctx, p, ctx.baseline, ())
    if old is None:
        ctx.count("vsrc4: rc.4 refuses or cannot run the program")
        return found
    ctx.count("vsrc4: programs compared with rc.4")
    # names a build gives a package's globals may differ: compare what both name alike
    both = {w: {k: v for k, v in mine[w].items() if k in old[w]} for w in mine}
    diff = differences(both, {w: {k: v for k, v in old[w].items() if k in mine[w]} for w in old})
    if diff:
        rc4_wrong = against_source(p, old) and not wrong
        found.append(finding("rc4", "rc.4 was wrong where the candidate is right" if rc4_wrong else
                             "the candidate and rc.4 do different things", f"{dict(list(diff.items())[:6])}", p,
                             f"overrust compile main.ovr {' '.join(p.flags)}; rc.4 compile main.ovr; simulate both",
                             note=bool(rc4_wrong)))
    return found
