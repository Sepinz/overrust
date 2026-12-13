"""Shrinking a failing sequence (design 3.5): delta debugging over the op
list, through the model and the simulator only (never the game).

`still_fails(seq) -> bool` decides; candidates whose model run raises
(a precondition broken: an op on a var or player the cut removed) are
skipped.
"""

from __future__ import annotations

import os
import sys
from dataclasses import replace

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from refmodel import pools as P  # noqa: E402
from refmodel.params import Params  # noqa: E402


def valid(seq: P.Seq) -> bool:
    try:
        P.run(seq, Params.measured())
    except (KeyError, IndexError, StopIteration, TypeError, ValueError):
        return False
    return True


def shrink(seq: P.Seq, still_fails, max_tries: int = 400) -> P.Seq:
    ops = list(seq.ops)
    n = 2
    tries = 0
    while len(ops) >= 2 and tries < max_tries:
        chunk = max(1, len(ops) // n)
        reduced = False
        for start in range(0, len(ops), chunk):
            cand = ops[:start] + ops[start + chunk:]
            s = replace(seq, ops=tuple(cand))
            tries += 1
            if valid(s) and still_fails(s):
                ops = cand
                n = max(n - 1, 2)
                reduced = True
                break
        if not reduced:
            if chunk == 1:
                break
            n = min(n * 2, len(ops))
    return replace(seq, ops=tuple(ops))
