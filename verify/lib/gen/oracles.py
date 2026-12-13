"""The oracle checks O1-O14 (design 3.4).

O1-O8 are game facts, checked on any backend's trace; O9-O14 are library
properties, checked on library-layer sequences. Checks that need "the
model's" value take a `Reference`: the model's trace under the hypothesis
being checked, and which handles it calls live at each checkpoint.

Checkpoint labels carry each check's arguments (see generate.py):
`pre`, `refused:var:kind`, `die:p`, `respawn:p`, `leave:p`,
`audit:var:entity|text`, `final`, `keepfull:pool`, `glue:what[:arg]`,
`free:name:entity|text:reserve:fit`, `ui:var`, each followed by `#n`.

Extensions to the design's statements (so each mutant of 3.6 has a
statement that catches it): O10 also requires every pool entry to be
non-Null; O12 compares handles and pool contents as well as counts.
"""

from __future__ import annotations

import os
import sys
from dataclasses import dataclass

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from refmodel import pools as P  # noqa: E402
from refmodel.obs import Obs, Trace, is_unknown  # noqa: E402

CAP = 128


@dataclass(frozen=True)
class Violation:
    oracle: str
    label: str
    detail: str

    def key(self) -> tuple[str, str]:
        return (self.oracle, self.label)


@dataclass(frozen=True)
class Reference:
    trace: Trace
    live: tuple  # per checkpoint: frozenset of live handle names
    text_vars: frozenset
    players: tuple


def reference(seq: P.Seq, params, expand=None) -> Reference:
    live = []
    obs = []
    w = seq.initial()
    for _, _, w, o in P.walk(seq, params, expand):
        if o is not None:
            obs.append(o)
            live.append(frozenset(v for v, val in w.vars
                                  if isinstance(val, int) and P.find_live(w, val) is not None))
    text_vars = frozenset(v for v, k in seq.vars if k in P.TEXT_KINDS)
    tr = Trace(obs=tuple(obs), touched=w.touched, halted=w.halted, taint=w.taint)
    return Reference(tr, tuple(live), text_vars, tuple(seq.players))


def parse(label: str) -> tuple[str, list[str]]:
    name = label.split("#")[0]
    parts = name.split(":")
    return parts[0], parts[1:]


def _known(*vs) -> bool:
    return all(not is_unknown(v) for v in vs)


def check(seq: P.Seq, trace: Trace, ref: Reference | None = None, library: bool | None = None) -> list[Violation]:
    if library is None:
        library = any(not isinstance(op, P.GAME_OPS) for op in seq.ops) or seq.layer == "lib"
    out: list[Violation] = []
    obs = list(trace.obs)
    pool_max = {n: m for n, _, m in seq.pools}
    players = list(seq.players)

    def v(oracle, o, detail):
        out.append(Violation(oracle, o.label, detail))

    for i, o in enumerate(obs):
        if o.halted:
            continue
        prev: Obs | None = obs[i - 1] if i > 0 and not obs[i - 1].halted else None
        r: Obs | None = ref.trace.obs[i] if ref is not None and i < len(ref.trace.obs) else None
        live = ref.live[i] if ref is not None and i < len(ref.live) else frozenset()
        name, args = parse(o.label)
        h = dict(o.handles)
        ec, tc = o.entity_count, o.text_count

        # O1
        if _known(ec) and ec > CAP or _known(tc) and tc > CAP:
            v("O1", o, f"counts {ec}, {tc} over {CAP}")
        # O2
        if r is not None and not r.halted:
            for f in ("entity_count", "text_count"):
                rv, ov = getattr(r, f), getattr(o, f)
                if _known(rv) and rv != ov:
                    v("O2", o, f"{f} {ov}, model {rv}")
        # O3, O4
        if name == "refused" and prev is not None:
            var, kind = args
            ent = kind in P.ENTITY_KINDS
            before, after = (prev.entity_count, ec) if ent else (prev.text_count, tc)
            if _known(before, after) and before != after:
                v("O3" if ent else "O4", o, f"count {before} -> {after}: not refused")
            code = h.get(var)
            if ent:
                if _known(code) and code != -1:
                    v("O3", o, f"{var} code {code}, expected Null (-1)")
            else:
                prev_lti = dict(prev.handles).get("@lti")
                if _known(code, prev_lti) and code not in (-1, prev_lti):
                    v("O4", o, f"{var} code {code}: neither the previous LTI ({prev_lti}, keep) nor Null (null)")
        # O5
        if name in ("die", "respawn") and prev is not None:
            if _known(ec, tc, prev.entity_count, prev.text_count) and (ec, tc) != (prev.entity_count, prev.text_count):
                v("O5", o, f"counts {prev.entity_count},{prev.text_count} -> {ec},{tc}")
        # O6
        if name == "leave" and prev is not None and r is not None and i > 0:
            rp = ref.trace.obs[i - 1]
            for f in ("entity_count", "text_count"):
                d_obs = _delta(prev, o, f)
                d_ref = _delta(rp, r, f)
                if d_obs is not None and d_ref is not None and d_obs != d_ref:
                    v("O6", o, f"{f} changed by {d_obs}, model {d_ref}")
        # O7
        if name == "audit" and prev is not None:
            var, pool = args
            f, g = ("entity_count", "text_count") if pool == "entity" else ("text_count", "entity_count")
            d, e = _delta(prev, o, f), _delta(prev, o, g)
            if d is not None and d != -1:
                v("O7", o, f"destroying live {var} changed {f} by {d}")
            if e is not None and e != 0:
                v("O7", o, f"destroying {var} changed {g} by {e}")
        # O8
        if name == "final" and _known(ec, tc) and (ec, tc) != (0, 0):
            v("O8", o, f"counts {ec}, {tc} after destroying everything")
        if not library:
            continue
        # O9
        codes = [(var, h[var]) for var in sorted(live) if var in h and _known(h[var]) and h[var] != -1]
        seen: dict = {}
        for var, c in codes:
            if c in seen:
                v("O9", o, f"live handles {seen[c]} and {var} are SAME_AS ({c})")
            seen.setdefault(c, var)
        for pool, entries in o.pools:
            cs = [c for c, _ in entries if _known(c) and c != -1]
            if len(cs) != len(set(cs)):
                v("O9", o, f"pool {pool} holds one id twice")
        # O10
        for pool, n in o.pool_len:
            if _known(n) and n > pool_max.get(pool, CAP):
                v("O10", o, f"pool {pool} has {n} > max {pool_max[pool]}")
        for pool, entries in o.pools:
            if any(c == -1 for c, _ in entries):
                v("O10", o, f"pool {pool} holds a Null entry")
            if name == "glue" and args and args[0] in ("death", "leave"):
                who = players.index(args[1])
                if any(ow == who for _, ow in entries):
                    v("O10", o, f"pool {pool} still holds an entry of {args[1]}")
        # O11
        if name == "keepfull" and prev is not None:
            if _known(ec, tc, prev.entity_count, prev.text_count) and (ec, tc) != (prev.entity_count, prev.text_count):
                v("O11", o, f"create+keep into a full pool: counts {prev.entity_count},{prev.text_count} -> {ec},{tc}")
        # O12
        if name in ("glue", "keepfull", "ui", "audit") and r is not None and not r.halted:
            rf = dict(r.fields())
            for f, ov in o.fields():
                if f.startswith("exists:") or f.startswith("h:@"):
                    continue
                if f.startswith("entity_count") or f.startswith("text_count") or f.startswith("h:") or f.startswith("pool"):
                    rv = rf.get(f, "absent")
                    if not is_unknown(rv) and rv != ov:
                        v("O12", o, f"{f} {ov}, model {rv}")
            for f in rf:
                if f.startswith("pool") and f not in dict(o.fields()):
                    v("O12", o, f"{f} missing")
        # O13
        if name == "free":
            nm, which, res, fit = args
            got = dict(o.lifecycle).get(f"n:{nm}")
            count = ec if which == "entity" else tc
            if _known(got, count):
                want = CAP - int(res) - count
                if fit:
                    want = 1 if want >= int(fit) else 0
                if got != want:
                    v("O13", o, f"{nm} = {got}, expected {want}")
        # O14
        if name == "ui":
            var = args[0]
            c = h.get(var)
            others = [x for x in sorted(live) if x != var and ref is not None and x in ref.text_vars]
            for x in others:
                if _known(c) and c != -1 and h.get(x) == c:
                    v("O14", o, f"{var} at the text cap is SAME_AS live text {x}")
    return out


def _delta(a: Obs, b: Obs, f: str):
    x, y = getattr(a, f), getattr(b, f)
    if is_unknown(x) or is_unknown(y):
        return None
    return y - x
