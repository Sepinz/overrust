"""Seeded covering arrays: rows of feature levels in which every combination of `strength` levels of any
`strength` dimensions appears at least once.

A greedy construction in the manner of AETG: each new row is the best of a few candidates, each built one
dimension at a time, choosing the level that covers most combinations not yet covered with the levels
already chosen. The same seed gives the same rows."""

import itertools
import random


def combinations(dims, strength):
    """Every combination still to cover: a tuple of (dimension index, level index) pairs."""
    sizes = [len(levels) for _, levels in dims]
    out = set()
    for idx in itertools.combinations(range(len(dims)), strength):
        for levels in itertools.product(*(range(sizes[i]) for i in idx)):
            out.add(tuple(zip(idx, levels)))
    return out


def covered_by(row, strength):
    return {tuple((i, row[i]) for i in idx) for idx in itertools.combinations(range(len(row)), strength)}


def build(dims, strength=2, seed=0, candidates=12):
    """Rows as dicts {dimension: level}. `dims` is [(name, [levels])]."""
    strength = min(strength, len(dims))
    r = random.Random(f"cover/{strength}/{seed}")
    todo = combinations(dims, strength)
    rows = []
    while todo:
        best, gain = None, -1
        for _ in range(candidates):
            row = [None] * len(dims)
            for d in r.sample(range(len(dims)), len(dims)):
                scores = []
                for level in range(len(dims[d][1])):
                    row[d] = level
                    chosen = [i for i in range(len(dims)) if row[i] is not None and i != d]
                    s = 0
                    for others in itertools.combinations(chosen, strength - 1):
                        key = tuple(sorted([(d, level)] + [(i, row[i]) for i in others]))
                        s += key in todo
                    scores.append((s, r.random(), level))
                row[d] = max(scores)[2]
            g = len(covered_by(row, strength) & todo)
            if g > gain:
                best, gain = row, g
        if gain <= 0:           # few left, and no candidate met one: build a row around one of them
            best = [r.randrange(len(levels)) for _, levels in dims]
            for i, v in min(todo):
                best[i] = v
        todo -= covered_by(best, strength)
        rows.append(best)
    return [{dims[i][0]: dims[i][1][v] for i, v in enumerate(row)} for row in rows]


def check(rows, dims, strength):
    """The combinations of `strength` levels no row covers (empty for a covering array)."""
    index = {name: {lv: k for k, lv in enumerate(levels)} for name, levels in dims}
    names = [n for n, _ in dims]
    todo = combinations(dims, strength)
    for row in rows:
        todo -= covered_by([index[n][row[n]] for n in names], strength)
    return todo
