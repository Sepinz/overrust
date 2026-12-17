"""The seeded sequence generator (design 3.2, 3.3).

A state machine over the reference model: at each step it offers only
operations whose preconditions hold in the model state (under
`Params.measured()`) and draws among them with `random.Random(seed)`, the
only randomness. Phases reach rare states on purpose: warm-up, fill to a
cap and past it, churn at the cap, lifecycle (bots join, create, die,
respawn, leave), then an audit (destroy each live handle, one checkpoint
each) and a final destroy-all back to the baseline.

Regression sequences never take an operation whose outcome depends on an
unknown that changes state (the model would taint); reading unknowns (id
reuse C13, Entity Exists C18/C19, LCE across rules C16, left-rule reads)
are allowed and skipped field by field. Probe sequences end with one such
operation on purpose, after a stage checkpoint.

Checkpoint labels carry what the oracles need: `name:args#n`.
"""

from __future__ import annotations

import os
import random
import sys
from dataclasses import replace

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from refmodel import libspec as L  # noqa: E402
from refmodel import pools as P  # noqa: E402
from refmodel.params import Params, hypotheses  # noqa: E402

TARGETS = {
    "sim": {"max_ops": 300, "per_tick": 20, "max_cp": 24, "max_bots": 4},
    "game": {"max_ops": 40, "per_tick": 8, "max_cp": 12, "max_bots": 5},
}

WAITING = (P.Tick, P.Checkpoint, P.Join, P.Die, P.Respawn, P.Leave, P.CreateN)


class Builder:
    def __init__(self, seed: int, target: str = "sim", layer: str = "game", kind: str = "regression",
                 params: Params | None = None):
        self.seed, self.target, self.layer, self.kind = seed, target, layer, kind
        self.cfg = TARGETS[target]
        self.rng = random.Random(seed)
        self.params = params or Params.measured()
        self.players = ("host",) + tuple(f"b{i}" for i in range(1, self.cfg["max_bots"] + 1))
        self.vars: dict[str, str] = {}
        self.pools: dict[str, tuple[str, int]] = {}
        self.ops: list = []
        self.world = P.initial(self.players)
        self.heavy = 0
        self.cps = 0
        self.labels = 0

    # ------------------------------------------------------------ plumbing

    def room(self, n: int = 1, reserve: int = 0) -> bool:
        return len(self.ops) + n + reserve <= self.cfg["max_ops"]

    def cp_room(self, reserve: int = 0) -> bool:
        return self.cps + 1 + reserve <= self.cfg["max_cp"]

    def new_var(self, kind: str) -> str:
        name = f"h{len(self.vars)}"
        self.vars[name] = kind
        self.world = replace(self.world, vars=P._set(self.world.vars, name, None),
                             var_kinds=P._set(self.world.var_kinds, name, kind))
        return name

    def new_pool(self, kind: str, mx: int) -> str:
        name = f"P{len(self.pools)}"
        self.pools[name] = (kind, mx)
        self.world = replace(self.world, pools=P._set(self.world.pools, name, ()),
                             pool_meta=tuple(sorted(self.world.pool_meta + ((name, kind, mx),))))
        return name

    def _apply(self, op):
        """The world after `op`, and the game ops it lowers to."""
        w, lowered = self.world, []
        for _, g, w2, _ in P.walk([op], self.params, world=w):
            lowered.append(g)
            w = w2
        return w, lowered

    def add(self, op, probe: bool = False) -> bool:
        if not self.room():
            return False
        w, lowered = self._apply(op)
        if not probe and (len(w.taint) > len(self.world.taint) or (w.halted and not self.world.halted)):
            return False
        heavy = sum(P.heavy(g) for g in lowered)
        if heavy and self.heavy + heavy > self.cfg["per_tick"]:
            if not self.room(2):
                return False
            self.ops.append(P.Tick(1))
            self.world = self._apply(P.Tick(1))[0]
            self.heavy = 0
            w, lowered = self._apply(op)
        self.ops.append(op)
        self.world = w
        if any(isinstance(g, WAITING) or (isinstance(g, P.Create) and g.maker != "global") for g in lowered):
            self.heavy = 0
        self.heavy += heavy
        if isinstance(op, P.Checkpoint):
            self.cps += 1
        return True

    def checkpoint(self, name: str, force: bool = False) -> bool:
        if not force and not self.cp_room(reserve=2):
            return False
        self.labels += 1
        return self.add(P.Checkpoint(f"{name}#{self.labels}"))

    def tick(self):
        self.add(P.Tick(1))

    def kinds_for(self, family: str) -> tuple:
        """Every kind for probes; for regression sequences, the kinds whose
        `family` parameter is known (else the bot could never leave)."""
        if self.kind == "probe":
            return P.KINDS
        return tuple(k for k in P.KINDS if self.params.get(f"{family}.{k}") != "unknown")

    def present_bots(self) -> list[str]:
        return [p.name for p in self.world.players[1:] if p.present]

    def fresh_bots(self) -> list[str]:
        return [p.name for p in self.world.players[1:] if not p.joined]

    def live_vars(self) -> list[str]:
        out, ids = [], set()
        for v, val in self.world.vars:
            item = None if val is None or P.is_unknown(val) else P.find_live(self.world, val)
            if item is not None and val not in ids and item.kind in P.ACTION_TARGETS[P.action_for(self.vars[v])]:
                ids.add(val)
                out.append(v)
        return out

    def count(self, ent: bool) -> int:
        return P.entity_count(self.world) if ent else P.text_count(self.world)

    # ------------------------------------------------------------ phases

    def warmup(self):
        if self.layer == "lib":
            self.new_pool(self.rng.choice(P.ENTITY_KINDS), self.rng.randint(2, 5))
            self.new_pool(self.rng.choice(P.TEXT_KINDS), self.rng.randint(2, 4))
        for _ in range(self.rng.randint(2, 5)):
            kind = self.rng.choice(P.KINDS)
            var = self.new_var(kind) if self.rng.random() < 0.7 else None
            self.add(P.Create(kind, var, "global", self.rng.choice(P.VISIBLE)))
            if self.rng.random() < 0.3:
                self.tick()
        self.checkpoint("k")

    def fill(self):
        mode = self.rng.choice(["entity", "text", "both"])
        if self.layer == "lib":
            gap = self.rng.randint(4, 9)
        else:
            gap = 2
        for ent in ((True,) if mode == "entity" else (False,) if mode == "text" else (True, False)):
            kinds = P.ENTITY_KINDS if ent else P.TEXT_KINDS
            n = 128 - gap - self.count(ent)
            if n > 0:
                self.add(P.CreateN(self.rng.choice(kinds), n, self.cfg["per_tick"], "none"))
            if self.layer == "lib":
                continue
            # two accepted, then one to three refused
            for i in range(2 + self.rng.randint(1, 3)):
                kind = self.rng.choice(kinds)
                at_cap = self.count(ent) >= 128
                watch = at_cap and i < 3 and self.cp_room(reserve=4) and self.room(3, 12)
                if watch:
                    self.checkpoint("pre")
                var = self.new_var(kind)
                self.add(P.Create(kind, var, "global", "none"))
                if watch:
                    self.checkpoint(f"refused:{var}:{kind}")
            self.checkpoint("k")

    def churn(self):
        for _ in range(self.rng.randint(2, 5) if self.target == "sim" else 1):
            if not self.room(4, 14):
                return
            choice = self.rng.choice(["same_tick", "adopt", "free"]
                                     + (["keep", "recycle", "ui", "keep_none", "ui_at_cap"] if self.layer == "lib" else []))
            getattr(self, "churn_" + choice)()

    def churn_same_tick(self):
        cands = [v for v in self.live_vars()]
        if not cands:
            return
        v = self.rng.choice(cands)
        kind = self.vars[v]
        if self.layer == "lib":
            self.add(L.HandleDestroy(v))
        else:
            self.add(P.Destroy(P.action_for(kind), v))
        self.add(P.Create(kind, self.new_var(kind), "global", "none"))
        self.checkpoint("k")

    def churn_adopt(self):
        ent = self.rng.random() < 0.5
        if self.count(ent) < 128:
            return
        kind = self.rng.choice(P.ENTITY_KINDS if ent else P.TEXT_KINDS)
        self.checkpoint("pre")
        self.add(P.Create(kind, None, "global", "none"))
        var = self.new_var(kind)
        self.add(P.Adopt(var, "lce" if ent else "lti"))
        self.checkpoint(f"refused:{var}:{kind}")

    def churn_free(self):
        ent = self.rng.random() < 0.5
        r = self.rng.randint(0, 8)
        name = f"f{self.labels}"
        if self.layer == "lib":
            fit = self.rng.choice([None, self.rng.randint(1, 12)])
            if fit is None:
                self.add((L.EntitiesFree if ent else L.TextsFree)(name, r))
            else:
                self.add((L.EntitiesFit if ent else L.TextsFit)(name, fit, r))
        else:
            fit = None
            self.add(P.Measure(name, "entity" if ent else "text", 128, r))
        self.checkpoint(f"free:{name}:{'entity' if ent else 'text'}:{r}:{'' if fit is None else fit}")

    def _pool(self):
        return self.rng.choice(sorted(self.pools))

    def churn_keep(self):
        pool = self._pool()
        kind, mx = self.pools[pool]
        full = len(P.pool_entries(self.world, pool)) >= mx
        if full:
            self.checkpoint("pre")
        var = self.new_var(kind)
        if not self.add(P.Create(kind, var, "global", "none")):
            return
        owner = self.rng.choice(["global"] + self.present_bots())
        self.add(L.Keep(pool, var, owner))
        self.checkpoint(f"keepfull:{pool}" if full else f"glue:keep:{pool}")

    def churn_keep_none(self):
        """Keep of a handle adopted at the cap (none): the library destroys
        Null (design finding 6), so this needs destroy_null = noop."""
        pool = sorted(self.pools)[0]
        kind, _ = self.pools[pool]
        n = 128 - self.count(True)
        if n > 0:
            self.add(P.CreateN(kind, n, self.cfg["per_tick"], "none"))
        var = self.new_var(kind)
        self.add(P.Create(kind, var, "global", "none"))
        if self.add(L.Keep(pool, var, "global")):
            self.checkpoint(f"glue:keep:{pool}")
        self.add(P.DestroyAll(P.action_for(kind)))

    def churn_recycle(self):
        pool = self._pool()
        kind, _ = self.pools[pool]
        while len(P.pool_entries(self.world, pool)) < 2 and self.room(3, 14):
            var = self.new_var(kind)
            self.add(P.Create(kind, var, "global", "none"))
            if not self.add(L.Keep(pool, var, "global")):
                return
            if len(P.pool_entries(self.world, pool)) < 1:
                return
        self.add(L.RecycleOldest(pool))
        var = self.new_var(kind)
        self.add(P.Create(kind, var, "global", "none"))
        self.add(L.Keep(pool, var, "global"))
        self.checkpoint(f"glue:recycle:{pool}")

    def churn_ui_at_cap(self):
        """A `ui` line at the text cap, right after a text kept in a handle
        (O14; design finding 1)."""
        n = 127 - self.count(False)
        if n > 0:
            self.add(P.CreateN("hud", n, self.cfg["per_tick"], "none"))
        if self.count(False) != 127:
            return
        self.add(L.UiLine("hud", self.new_var("hud"), "global", "all"))
        kind = self.rng.choice(P.TEXT_KINDS)
        var = self.new_var(kind)
        self.add(L.UiLine(kind, var, "global", "all"))
        self.checkpoint(f"ui:{var}")
        self.add(P.DestroyAll("hud"))

    def churn_ui(self):
        kind = self.rng.choice(P.TEXT_KINDS)
        var = self.new_var(kind)
        at_cap = self.count(False) >= 128
        self.add(L.UiLine(kind, var, "global", "all"))
        self.checkpoint(f"ui:{var}" if at_cap else "k")

    def lifecycle(self):
        if self.count(True) >= 120 and self.rng.random() < 0.7:
            self.add(P.DestroyAll(self.rng.choice(["effect", "icon"])))
        if self.count(False) >= 120 and self.rng.random() < 0.7:
            self.add(P.DestroyAll(self.rng.choice(P.TEXT_KINDS)))
        for _ in range(self.rng.randint(1, 2)):
            fresh = self.fresh_bots()
            if not fresh or not self.room(10, 14) or not self.cp_room(4):
                return
            b = fresh[0]
            self.add(P.Join(b))
            own_kinds = self.kinds_for("leave_removes_own")
            seen_kinds = self.kinds_for("leave_removes_viewer_only")
            for _ in range(self.rng.randint(1, 3)):
                kind = self.rng.choice(own_kinds)
                var = self.new_var(kind)
                self.add(P.Create(kind, var, b, self.rng.choice(["all", "none", b])))
                if self.layer == "lib" and self.rng.random() < 0.5:
                    pools = [n for n in sorted(self.pools) if self.pools[n][0] == kind]
                    if pools:
                        self.add(L.Keep(pools[0], var, b))
            for _ in range(self.rng.randint(0, 2)):
                kind = self.rng.choice(seen_kinds)
                self.add(P.Create(kind, self.new_var(kind), "global", b))
            if self.layer == "lib":
                for pool in sorted(self.pools):
                    kind = self.pools[pool][0]
                    var = self.new_var(kind)
                    self.add(P.Create(kind, var, "global", "all"))
                    self.add(L.Keep(pool, var, b))
            self.checkpoint("k")
            if self.rng.random() < 0.6:
                self.add(P.Die(b))
                self.checkpoint(f"die:{b}")
                if self.layer == "lib":
                    if self.add(L.GlueDeath(b)):
                        self.checkpoint(f"glue:death:{b}")
                self.add(P.Respawn(b))
                self.checkpoint(f"respawn:{b}")
            if self.rng.random() < 0.8:
                if self.target == "game" and self.rng.random() < 0.5:
                    self.add(P.LeftRuleReads(b))
                self.checkpoint("pre")
                if self.add(P.Leave(b)):
                    self.checkpoint(f"leave:{b}")
                    if self.layer == "lib":
                        if self.add(L.GlueLeave(b)):
                            self.checkpoint(f"glue:leave:{b}")

    def probe(self):
        """One destroy of Null, of the wrong kind or of a dead id, last. The
        2026-12-13 sitting read the first two as no-ops (C20, C21); the third
        still rests on C13, id reuse."""
        options = []
        nulls = [v for v, val in self.world.vars if val is None]
        if nulls:
            options.append(("null", P.Destroy(P.action_for(self.vars[nulls[0]]), nulls[0])))
        live = self.live_vars()
        for v in live:
            k = self.vars[v]
            wrong = next(a for a in P.ACTIONS if k not in P.ACTION_TARGETS[a])
            options.append(("wrong", P.Destroy(wrong, v)))
            break
        dead = [v for v, val in self.world.vars
                if isinstance(val, int) and P.find_dead(self.world, val) is not None]
        if dead:
            options.append(("dead", P.Destroy(P.action_for(self.vars[dead[0]]), dead[0])))
        if not options:
            return
        name, op = self.rng.choice(options)
        self.checkpoint("stage", force=True)
        self.add(op, probe=True)
        self.checkpoint(f"probe:{name}", force=True)

    def audit(self):
        n = 6 if self.target == "sim" else 2
        for v in self.live_vars()[:n]:
            if not self.room(2, 9) or not self.cp_room(1):
                break
            kind = self.vars[v]
            op = L.HandleDestroy(v) if self.layer == "lib" else P.Destroy(P.action_for(kind), v)
            if not self.add(op):
                continue
            self.checkpoint(f"audit:{v}:{'entity' if P.is_entity(kind) else 'text'}", force=True)
        if self.layer == "lib":
            for pool in sorted(self.pools):
                self.add(L.Clear(pool))
            self.checkpoint("glue:clear", force=True)

    def final(self):
        for a in P.ACTIONS:
            self.add(P.DestroyAll(a))
        self.checkpoint("final", force=True)

    def build(self) -> P.Seq:
        self.warmup()
        self.fill()
        self.churn()
        self.lifecycle()
        if self.kind == "probe":
            self.probe()
        self.audit()
        if self.kind != "probe":
            self.final()
        used = {v: k for v, k in self.vars.items()}
        return P.Seq(
            ops=tuple(self.ops),
            players=self.players,
            vars=tuple(sorted(used.items())),
            pools=tuple(sorted((n, k, m) for n, (k, m) in self.pools.items())),
            seed=self.seed,
            layer=self.layer,
            target=self.target,
            kind=self.kind,
        )


def generate(seed: int, target: str = "sim", layer: str = "game", kind: str = "regression",
             params: Params | None = None) -> P.Seq:
    """`params`: the hypothesis the regression filter runs under (default measured)."""
    return Builder(seed, target, layer, kind, params).build()


def touched_keys(seq: P.Seq, rounds: int = 3) -> set[str]:
    """The unknown keys the sequence touches under any hypothesis (fixed point)."""
    keys = set(P.run(seq, Params.measured()).touched)
    for _ in range(rounds):
        more = set(keys)
        for _, p in hypotheses(keys, limit=64):
            more |= P.run(seq, p).touched
        if more == keys:
            break
        keys = more
    return keys


def seconds(seq: P.Seq) -> float:
    """How long the sequence runs (model ticks at 62.5 a second)."""
    return P.final_world(seq, Params.measured()).tick / 62.5


def score(seq: P.Seq) -> float:
    """Probe score: distinct traces across hypotheses per game-second."""
    keys = touched_keys(seq)
    traces = {repr(P.run(seq, p).obs) for _, p in hypotheses(keys, limit=64)}
    return len(traces) / max(seconds(seq), 1.0)
