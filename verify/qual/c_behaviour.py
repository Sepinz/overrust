"""What oracles (c) and (d) share: the mode alone, compiled two ways, simulated in the default world of
four players and in the `bots` world (players join and leave), its user globals compared; and the outputs
compared with the values the source computes (forge.py)."""

import forgework as fw
from core import Finding

WORLDS = ((None, 4), ("bots", 12))


def ends(ctx, p, exe=None, flags=None):
    """{world: user globals} of the mode alone, or (None, Result) when it does not compile."""
    r = fw.compile_mode(ctx, p, exe=exe, flags=flags)
    if r.code:
        return None, r
    out = {}
    for world, seconds in WORLDS:
        values, sim = fw.finals(ctx, r.out, seconds, world)
        if values is None:
            return None, sim
        out[world or "default"] = fw.outcomes(values)
    return out, r


def against_source(p, got):
    """The outputs that differ from what the source computes, in the default world."""
    d = got.get("default", {})
    return {k: (d.get(k), v) for k, v in p.want.items() if d.get(k) != v}


def differences(a, b):
    return {(w, k): (a[w].get(k), b[w].get(k)) for w in a for k in set(a[w]) | set(b.get(w, {}))
            if a[w].get(k) != b.get(w, {}).get(k)}


def finding(kind, signature, text, p, command, known=None, note=False):
    return Finding(kind, signature, f"{text} (row {p.row})", p.files(False), command, "", None, note, known)
