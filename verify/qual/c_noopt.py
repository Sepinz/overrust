"""Oracle (d): optimised against `--no-opt`: the mode alone, in the row's flags and with `--no-opt` added,
gives the same user globals in the default and `bots` worlds, and the source's values.

Cannot see: what an optimisation changes in texts, effects or timing within a second."""

import forgework as fw
from c_behaviour import against_source, differences, ends, finding


def cases(ctx, seeds, start=0):
    return fw.cases("noopt", ctx, seeds, start, run)


def run(ctx, p):
    if "--no-opt" in p.flags or not fw.fit(ctx, p):
        return []
    mine, r = ends(ctx, p)
    if mine is None:
        f = fw.refusal(ctx, p, r, "the mode")
        return [f] if f else []
    plain, r = ends(ctx, p, flags=(*p.flags, "--no-opt"))
    if plain is None:
        f = fw.refusal(ctx, p, r, "the mode with --no-opt")
        return [f] if f else []
    ctx.count("noopt: programs compared")
    found = []
    diff = differences(mine, plain)
    if diff:
        found.append(finding("noopt", "the optimiser changes what the mode does", f"{dict(list(diff.items())[:6])}",
                             p, f"overrust compile main.ovr {' '.join(p.flags)} [--no-opt]; simulate both"))
    wrong = against_source(p, plain)
    if wrong:
        found.append(finding("source", "the mode does not compute what its source says (--no-opt)", f"{wrong}", p,
                             f"overrust compile main.ovr {' '.join(p.flags)} --no-opt && overrust simulate"))
    return found
