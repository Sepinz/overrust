"""Observations at checkpoints, and their comparison.

Observations are relational, never raw ids. A handle is observed as a
code: -1 for Null, otherwise the index of the first creation attempt
(in program order) whose result equals it. That encodes the design's
NULL / SAME_AS(v) / NEW (and -2 for a value no creation gave, such as
the bot Create Dummy Bot leaves in Last Created Entity): two handles with one code are SAME_AS each other;
a code equal to the handle's own creation is NEW. The emitted program
computes the same code with `==` (Index Of Array Value), so the model,
the simulator's JSON and a HUD row share it.

`UNKNOWN` marks a field the model cannot predict under the parameters
given: comparing it is skipped and counted.
"""

from __future__ import annotations

from dataclasses import dataclass, field


class Unknown:
    _inst = None

    def __new__(cls):
        if cls._inst is None:
            cls._inst = super().__new__(cls)
        return cls._inst

    def __repr__(self) -> str:
        return "?"


UNKNOWN = Unknown()


def is_unknown(v) -> bool:
    return v is UNKNOWN


# Rows each field family rests on, whatever happened before it.
FIELD_ROWS = {
    "entity_count": ("C1", "C6"),  # C7 or C7b come with the destroy (obs rows)
    "text_count": ("C2", "C3", "C6"),
    "h": ("C10", "C11", "C12", "C14"),  # C13 comes with a creation after a death (obs rows)
    "pool": ("C12",),
    "exists": ("C17", "C18", "C19"),
    "life:left_fired": ("T8",),
    "life:left_tag": ("C32",),
    "life:left_exists": ("C33",),
    "life:left_eq": ("C33",),
    "num": ("C6",),
}


@dataclass(frozen=True)
class Obs:
    label: str
    entity_count: object = UNKNOWN
    text_count: object = UNKNOWN
    handles: tuple = ()      # (var, code); includes "@lce" and "@lti"
    pool_len: tuple = ()     # (pool, n)
    pools: tuple = ()        # (pool, ((code, owner_code), ...))
    exists: tuple = ()       # (var, 0/1)
    lifecycle: tuple = ()    # (name, number)
    rows: tuple = ()         # contract rows used since the previous checkpoint
    halted: bool = False
    notes: tuple = ()        # (field, rows) where one row decides a field (Entity Exists)
    extra: tuple = ()        # (field, rows) rows a field rests on beyond its family's (C14b)

    def handle(self, var):
        return dict(self.handles)[var]

    def fields(self) -> list[tuple[str, object]]:
        out = [("entity_count", self.entity_count), ("text_count", self.text_count)]
        out += [(f"h:{k}", v) for k, v in self.handles]
        out += [(f"pool_len:{k}", v) for k, v in self.pool_len]
        for k, entries in self.pools:
            for i, (code, owner) in enumerate(entries):
                out += [(f"pool:{k}[{i}].code", code), (f"pool:{k}[{i}].owner", owner)]
        out += [(f"exists:{k}", v) for k, v in self.exists]
        out += [(f"life:{k}", v) for k, v in self.lifecycle]
        return out


@dataclass(frozen=True)
class Trace:
    obs: tuple = ()
    touched: frozenset = frozenset()
    halted: str | None = None
    taint: tuple = ()

    def labels(self) -> list[str]:
        return [o.label for o in self.obs]


def field_rows(name: str) -> tuple[str, ...]:
    family = name.split(":")[0]
    if family.startswith("pool"):
        family = "pool"
    if family == "life":
        family = "num" if name.startswith("life:n:") else name
    return FIELD_ROWS.get(family, ())


@dataclass
class Comparison:
    compared: int = 0
    skipped: int = 0
    skipped_rows: set = field(default_factory=set)
    diffs: list = field(default_factory=list)   # (label, field, expected, actual)

    @property
    def agree(self) -> bool:
        return not self.diffs


def compare(expected: Trace, actual: Trace) -> Comparison:
    """Field by field; UNKNOWN on the expected side is skipped."""
    c = Comparison()
    exp, act = list(expected.obs), list(actual.obs)
    for i in range(max(len(exp), len(act))):
        if i >= len(exp) or i >= len(act):
            o = exp[i] if i < len(exp) else act[i]
            c.diffs.append((o.label, "checkpoint", "present" if i < len(exp) else "absent",
                            "present" if i < len(act) else "absent"))
            continue
        e, a = exp[i], act[i]
        if e.halted or a.halted:
            if e.halted != a.halted:
                # every field the running side observed is a difference
                live = a if e.halted else e
                c.diffs += [(e.label, "halted", e.halted, a.halted)] * max(1, len(live.fields()))
            else:
                c.compared += 1
            continue
        af = dict(a.fields())
        ef = e.fields()
        names = [n for n, _ in ef] + [n for n in af if n not in dict(ef)]
        efd = dict(ef)
        for n in names:
            ev = efd.get(n, "absent")
            av = af.get(n, "absent")
            if is_unknown(ev):
                c.skipped += 1
                c.skipped_rows.update(field_rows(n))
                c.skipped_rows.update(dict(e.notes).get(n, ()))
                c.skipped_rows.update(dict(e.extra).get(n, ()))
                if not n.startswith("life:"):
                    c.skipped_rows.update(e.rows)
                continue
            c.compared += 1
            if ev != av:
                c.diffs.append((e.label, n, ev, av))
    return c
