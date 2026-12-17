"""The game layer: entity and text pools, ids, and the player lifecycle.

Every rule is marked with the contract row it implements (`_use(w, "C11")`),
and a test checks that every non-unknown row of the contract is marked
here or listed in `contract.OUT_OF_MODEL`. Written from the contract, not
from the simulator.

State is immutable: `step` returns a new `World`.

Conventions the emitted programs follow (so the model may rely on them):
* a `Create` with `maker == "global"` runs in the one main rule and, with
  `var`, stores LCE (entity kinds) or LTI (text kinds) right after;
* a `Create` by a player runs in that player's `each_player` rule, which
  stores its own LCE/LTI into `var`; the main rule waits 0.25 s for it;
* a `Checkpoint` waits 0.25 s (settle) before it reads; `Join`, `Respawn`
  and `Leave` wait 1.5 s after the action, `Die` 1 s.
"""

from __future__ import annotations

from dataclasses import dataclass, field, replace
from typing import Sequence

from .obs import UNKNOWN, Obs, Trace, is_unknown
from .params import ROW_OF, Params

ENTITY_KINDS = ("effect", "beam", "icon")
TEXT_KINDS = ("hud", "world", "hud_bar", "world_bar")
KINDS = ENTITY_KINDS + TEXT_KINDS
BAR_KINDS = ("hud_bar", "world_bar")
ACTIONS = ("effect", "icon", "hud", "world", "hud_bar", "world_bar")
ACTION_TARGETS = {
    "effect": ("effect", "beam"), "icon": ("icon",), "hud": ("hud",),
    "world": ("world",), "hud_bar": ("hud_bar",), "world_bar": ("world_bar",),
}
VISIBLE = ("all", "none")  # or a player name

SETTLE = 16       # ticks of a checkpoint's 0.25 s settle (and an own-rule create)
LONG_SETTLE = 94  # 1.5 s after a join, respawn or leave
DIE_SETTLE = 62   # 1 s after a kill


@dataclass(frozen=True)
class BotRef:
    """Last Created Entity after Create Dummy Bot: the bot, not an entity (X2)."""
    player: str


def action_for(kind: str) -> str:
    return "effect" if kind == "beam" else kind


def is_entity(kind: str) -> bool:
    return kind in ENTITY_KINDS


# ------------------------------------------------------------------ operations


@dataclass(frozen=True)
class Create:
    kind: str
    var: str | None = None
    maker: str = "global"
    visible_to: str = "none"


@dataclass(frozen=True)
class CreateN:
    """`n` creations by the main rule, no handle kept, `per_tick` a tick;
    a tick passes after every batch, the last one included."""
    kind: str
    n: int
    per_tick: int = 8
    visible_to: str = "none"


@dataclass(frozen=True)
class Adopt:
    var: str
    source: str  # "lce" or "lti" (the main rule's)


@dataclass(frozen=True)
class Destroy:
    action: str
    var: str


@dataclass(frozen=True)
class DestroyAll:
    action: str


@dataclass(frozen=True)
class Join:
    player: str


@dataclass(frozen=True)
class Die:
    player: str


@dataclass(frozen=True)
class Respawn:
    player: str


@dataclass(frozen=True)
class Leave:
    player: str


@dataclass(frozen=True)
class LeftRuleReads:
    """Arms the `left` rule's readings for `player` (sets its tag to 42)."""
    player: str


@dataclass(frozen=True)
class Tick:
    n: int = 1


@dataclass(frozen=True)
class Checkpoint:
    label: str


@dataclass(frozen=True)
class PoolPush:
    pool: str
    var: str
    owner: str  # a player name or "global"


@dataclass(frozen=True)
class PoolDestroy:
    pool: str
    index: int
    action: str


@dataclass(frozen=True)
class PoolForget:
    pool: str
    index: int


@dataclass(frozen=True)
class SetNone:
    var: str


@dataclass(frozen=True)
class Measure:
    """numbers[name] = base - reserve - count(which); with `fit`, 1 if that is >= fit."""
    name: str
    which: str  # "entity" or "text"
    base: int = 128
    reserve: int = 0
    fit: int | None = None


GAME_OPS = (Create, CreateN, Adopt, Destroy, DestroyAll, Join, Die, Respawn, Leave,
            LeftRuleReads, Tick, Checkpoint, PoolPush, PoolDestroy, PoolForget, SetNone, Measure)

# Ops that create or destroy (C23 pacing).
def heavy(op) -> int:
    if isinstance(op, (Create, Destroy, DestroyAll, PoolDestroy)):
        return 1
    if isinstance(op, CreateN):
        return 0  # paced by itself
    return 0


# ------------------------------------------------------------------ state


@dataclass(frozen=True)
class Item:
    id: int
    kind: str
    maker: str
    visible_to: str


@dataclass(frozen=True)
class Dead:
    id: int
    kind: str
    how: str  # "destroy", "all", "leave"
    maker: str = "global"


@dataclass(frozen=True)
class Player:
    name: str
    present: bool = False
    alive: bool = False
    joined: bool = False


LIFE0 = (("left_eq", -1), ("left_exists", -1), ("left_fired", 0), ("left_tag", -1))


@dataclass(frozen=True)
class World:
    players: tuple = ()
    var_kinds: tuple = ()      # (var, kind), sorted
    pool_meta: tuple = ()      # (pool, kind, max), sorted
    tick: int = 0
    live: tuple = ()
    dead: tuple = ()
    serial: int = 1
    seen: tuple = ()           # result of each creation attempt: id, None or UNKNOWN
    lce: object = None         # the main rule's Last Created Entity
    lti: object = None
    glce: object = None        # the last creation of any rule
    glti: object = None
    vars: tuple = ()           # (var, value)
    pools: tuple = ()          # (pool, ((id, owner), ...))
    numbers: tuple = ()        # (name, value)
    life: tuple = LIFE0
    armed: tuple = ()
    freed_texts: tuple = (-1, 0)   # (tick, texts freed in it)
    unknown_ids: frozenset = frozenset()
    taint: tuple = ()
    halted: str | None = None
    touched: frozenset = frozenset()
    rows: frozenset = frozenset()


def initial(players: Sequence[str] = ("host",), vars=None, pools=None) -> World:
    """`players[0]` is the host, present from the start; the rest are bots
    that join with `Join`. `vars` maps handle names to kinds, `pools` maps
    pool names to (kind, max)."""
    ps = tuple(Player(p, present=(i == 0), alive=(i == 0), joined=(i == 0)) for i, p in enumerate(players))
    vars = dict(vars or {})
    pools = dict(pools or {})
    return World(
        players=ps,
        var_kinds=tuple(sorted(vars.items())),
        pool_meta=tuple(sorted((k, v[0], v[1]) for k, v in pools.items())),
        vars=tuple((k, None) for k in sorted(vars)),
        pools=tuple((k, ()) for k in sorted(pools)),
    )


# ------------------------------------------------------------------ helpers


def _set(pairs: tuple, key, value) -> tuple:
    d = dict(pairs)
    d[key] = value
    return tuple(sorted(d.items()))


def _use(w: World, *rows: str) -> World:
    return replace(w, rows=w.rows | frozenset(rows))


def _consult(w: World, p: Params, key: str):
    """Read a parameter; record unknown-by-default keys as touched."""
    if Params.measured().get(key) == "unknown":
        w = replace(w, touched=w.touched | {key})
    return w, p.get(key)


def _taint(w: World, row: str) -> World:
    return replace(w, taint=w.taint + (row,))


def var_value(w: World, var: str):
    return dict(w.vars)[var]


def var_kind(w: World, var: str) -> str:
    return dict(w.var_kinds)[var]


def player(w: World, name: str) -> Player:
    return next(p for p in w.players if p.name == name)


def _set_player(w: World, pl: Player) -> World:
    return replace(w, players=tuple(pl if p.name == pl.name else p for p in w.players))


def entity_count(w: World) -> int:
    return sum(1 for i in w.live if i.kind in ENTITY_KINDS)


def text_count(w: World) -> int:
    return sum(1 for i in w.live if i.kind in TEXT_KINDS)


def find_live(w: World, ident) -> Item | None:
    return next((i for i in w.live if i.id == ident), None)


def find_dead(w: World, ident) -> Dead | None:
    return next((d for d in w.dead if d.id == ident), None)


def pool_entries(w: World, pool: str) -> tuple:
    return dict(w.pools)[pool]


def pool_kind(w: World, pool: str) -> str:
    return next(k for n, k, _ in w.pool_meta if n == pool)


def pool_max(w: World, pool: str) -> int:
    return next(m for n, _, m in w.pool_meta if n == pool)


def _remove(w: World, item: Item, how: str) -> World:
    w = replace(w, live=tuple(i for i in w.live if i.id != item.id),
                dead=w.dead + (Dead(item.id, item.kind, how, item.maker),))
    if item.kind in TEXT_KINDS:
        t, n = w.freed_texts
        w = replace(w, freed_texts=(w.tick, n + 1 if t == w.tick else 1))
    return w


# ------------------------------------------------------------------ rules


def _same_tick_row(w: World, kind: str, freed: int) -> str:
    """C9 if every text freed this tick and the new one are HUD texts (P1 T5),
    else the assumed C9b."""
    texts = [d.kind for d in w.dead if d.kind in TEXT_KINDS][-freed:]
    return "C9" if {kind, *texts} == {"hud"} else "C9b"


# The wrong-kind destroys P3 D3 read (C21); any other pair is C21b.
WRONG_KIND_READ = {("effect", "icon"), ("icon", "effect"), ("hud", "world")}


def _create(w: World, p: Params, kind: str, var: str | None, maker: str, visible_to: str) -> World:
    main = maker == "global"
    w = _use(w, "C12")
    if kind in ENTITY_KINDS:
        w = _use(w, "C1", "C6")
        accepted = entity_count(w) < p.entity_cap
        if not accepted:
            w = _use(w, "C10")
            if p.entity_refused_lce == "null":
                result = None
            else:  # a mutant: keep the rule's previous id
                result = w.lce if main else UNKNOWN
    else:
        w = _use(w, "C2", "C4", "C5", "C6")
        if kind in BAR_KINDS:
            w = _use(w, "C3")
        share = p.bars_share_text_cap
        same_group = [i for i in w.live if i.kind in TEXT_KINDS and ((i.kind in BAR_KINDS) == (kind in BAR_KINDS))]
        n_share, n_sep = text_count(w), len(same_group)
        if share == "yes":
            n = n_share
        elif share == "no":
            n = n_sep
        else:
            n = n_share
            if (n_share < p.text_cap) != (n_sep < p.text_cap):
                w = _taint(w, "C3")
        accepted = n < p.text_cap
        t, freed = w.freed_texts
        if accepted and t == w.tick and p.text_cap - n <= freed:
            row = _same_tick_row(w, kind, freed)
            w = _use(w, row)
            same = p.text_slot_same_tick
            if same == "no":
                accepted = False
            elif same == "unknown":
                w = _taint(w, row)
        if not accepted:
            w = _use(w, "C11")
            w, keep = _consult(w, p, "text_refused_lti")
            if keep == "keep":
                if main:
                    result = w.lti
                else:
                    w = _use(w, "C16")
                    w, how = _consult(w, p, "lce_after_wait")
                    result = w.glti if how == "global_last" else UNKNOWN
            elif keep == "null":
                result = None
            else:
                result = UNKNOWN
    if accepted:
        ident = w.serial
        w = replace(w, serial=w.serial + 1,
                    live=w.live + (Item(ident, kind, maker, visible_to),))
        result = ident
        if w.dead:
            w = _use(w, "C13")
            w, reuse = _consult(w, p, "id_reuse")
            if reuse != "never":
                w = replace(w, unknown_ids=w.unknown_ids | {ident})
    w = replace(w, seen=w.seen + (result,))
    ent = kind in ENTITY_KINDS
    if ent:
        w = replace(w, glce=result)
    else:
        w = replace(w, glti=result)
    if main:
        w = replace(w, lce=result) if ent else replace(w, lti=result)
    else:
        w = _use(w, "C16")
        w, how = _consult(w, p, "lce_after_wait")
        if how == "global_last":
            w = replace(w, lce=result) if ent else replace(w, lti=result)
        elif how != "own_last":
            w = replace(w, lce=UNKNOWN) if ent else replace(w, lti=UNKNOWN)
    if var is not None:
        w = replace(w, vars=_set(w.vars, var, result))
    return w


def _destroy_value(w: World, p: Params, action: str, value) -> World:
    """A destroy action given `value` (an id, None for Null, or UNKNOWN)."""
    if w.halted:
        return w
    if is_unknown(value):
        return _taint(w, "C12")
    if value is None:
        w = _use(w, "C20")
        w, how = _consult(w, p, "destroy_null")
        if how == "fault":
            return replace(w, halted="C20")
        if how == "unknown":
            return _taint(w, "C20")
        return w
    item = find_live(w, value)
    if item is not None:
        if item.kind not in ACTION_TARGETS[action]:
            row = "C21" if (action, item.kind) in WRONG_KIND_READ else "C21b"
            w = _use(w, row)
            w, how = _consult(w, p, "destroy_wrong_kind")
            if how == "destroys":
                return _remove(w, item, "destroy")
            if how == "unknown":
                return _taint(w, row)
            return w
        if item.kind == "beam":
            w = _use(w, "C22")
            if p.destroy_effect_removes_beam != "yes":
                return w if p.destroy_effect_removes_beam == "no" else _taint(w, "C22")
        return _remove(_use_destroy_rows(w, item.kind), item, "destroy")
    # a dead id
    w = _use(w, "C20")
    w, reuse = _consult(w, p, "id_reuse")
    if reuse != "never":
        return _taint(w, "C13")
    w, how = _consult(w, p, "destroy_dead")
    if how == "fault":
        return replace(w, halted="C20")
    if how == "unknown":
        return _taint(w, "C20")
    return w


def _use_destroy_rows(w: World, kind: str) -> World:
    """The count in the destroy's tick is measured for effects only (C7, pools
    E3a), else assumed (C7b); the freed slot for effects (C8) and for icons
    and beams (C8b, P7 B)."""
    if kind == "effect":
        return _use(w, "C7", "C8")
    if kind in ENTITY_KINDS:
        return _use(w, "C7b", "C8b")
    return _use(w, "C7b")


def _destroy_all(w: World, p: Params, action: str) -> World:
    for item in list(w.live):
        if item.kind not in ACTION_TARGETS[action]:
            continue
        if item.kind == "beam":
            w = _use(w, "C22b")
            if p.destroy_effect_removes_beam == "no":
                continue
            if p.destroy_effect_removes_beam == "unknown":
                w = _taint(w, "C22b")
                continue
        w = _remove(_use_destroy_rows(w, item.kind), item, "all")
    return w


def _leave(w: World, p: Params, name: str) -> World:
    w = _set_player(w, replace(player(w, name), present=False))
    w = replace(w, tick=w.tick + LONG_SETTLE)
    for item in list(w.live):
        if item.maker == name:
            key = f"leave_removes_own.{item.kind}"
            w = _use(w, {"hud": "C26", "effect": "C28", "icon": "C28", "world_bar": "C30b"}.get(item.kind, "C30"))
        elif item.visible_to == name:
            key = f"leave_removes_viewer_only.{item.kind}"
            w = _use(w, {"hud": "C27", "effect": "C29", "icon": "C29"}.get(item.kind, "C27b"))
        else:
            w = _use(w, "X1")
            continue
        w, go = _consult(w, p, key)
        if go == "yes":
            w = _remove(w, item, "leave")
        elif go == "unknown":
            w = _taint(w, ROW_OF[key.partition(".")[0]])
    w = _use(w, "T8")
    if p.left_event_on_bot_leave == "yes":
        life = dict(w.life)
        life["left_fired"] = life["left_fired"] + 1
        if name in w.armed:
            w = _use(w, "C32", "C33")
            for field_, key in (("left_tag", "left_rule_reads_leaver"),
                                ("left_exists", "leaver_exists_in_left_tick"),
                                ("left_eq", "leaver_equals_stored")):
                w, v = _consult(w, p, key)
                life[field_] = {"yes": 1, "no": 0}.get(v, UNKNOWN)
        w = replace(w, life=tuple(sorted(life.items())))
    return w


def _measure(w: World, op: Measure) -> World:
    w = _use(w, "C6")
    count = entity_count(w) if op.which == "entity" else text_count(w)
    v = op.base - op.reserve - count
    if op.fit is not None:
        v = 1 if v >= op.fit else 0
    return replace(w, numbers=_set(w.numbers, op.name, v))


# ------------------------------------------------------------------ observation


def code(w: World, value):
    """-1 for Null, -2 for a value no creation gave (a bot, X2), else the
    index of the first creation whose result equals it."""
    if is_unknown(value):
        return UNKNOWN
    if value is None:
        return -1
    if isinstance(value, BotRef):
        return -2
    if value in w.unknown_ids:
        return UNKNOWN
    for k, r in enumerate(w.seen):
        if is_unknown(r):
            return UNKNOWN
        if r == value:
            return k
    return UNKNOWN


def owner_code(w: World, owner: str) -> int:
    if owner == "global":
        return -1
    return [p.name for p in w.players].index(owner)


def _exists(w: World, p: Params, value):
    """(reading, the row that decides it)."""
    if value is None or is_unknown(value) or isinstance(value, BotRef):
        return UNKNOWN, ("C20",)
    if find_live(w, value) is not None:
        return 1, ("X3",)
    d = find_dead(w, value)
    if d is None:
        return UNKNOWN, ()
    if d.how == "leave":
        v = p.get(f"exists_after_leave.{d.kind}")
        row = "C19" if d.kind == "icon" else "C19b"
    else:
        v = p.get(f"exists_after_destroy.{d.kind}")
        row = "C17" if d.kind == "effect" else "C18"
    return {"yes": 1, "no": 0}.get(v, UNKNOWN), (row,)


def _kind_of(w: World, value):
    """The kind of the entity or text `value` names, live or dead, else None."""
    if value is None or is_unknown(value) or isinstance(value, BotRef):
        return None
    item = find_live(w, value) or find_dead(w, value)
    return item.kind if item is not None else None


def observe(w: World, p: Params, label: str) -> Obs:
    rows = tuple(sorted(w.rows))
    if w.halted:
        return Obs(label, rows=rows, halted=True)
    if w.taint:
        return Obs(label, rows=rows)
    handles = [(v, code(w, val)) for v, val in w.vars]
    handles += [("@lce", code(w, w.lce)), ("@lti", code(w, w.lti))]
    exists, notes = [], []
    for v, val in w.vars:
        if var_kind(w, v) in ENTITY_KINDS:
            reading, row = _exists(w, p, val)
            exists.append((v, reading))
            notes.append((f"exists:{v}", row))
    extra = [(f"h:{v}", ("C14b",)) for v, val in list(w.vars) + [("@lce", w.lce)]
             if _kind_of(w, val) in ("icon", "beam")]
    pools = tuple((n, tuple((code(w, i), owner_code(w, o)) for i, o in es)) for n, es in w.pools)
    life = [(f"n:{k}", v) for k, v in w.numbers] + list(w.life)
    return Obs(
        label=label,
        entity_count=entity_count(w),
        text_count=text_count(w),
        handles=tuple(sorted(handles)),
        pool_len=tuple((n, len(es)) for n, es in w.pools),
        pools=pools,
        exists=tuple(exists),
        lifecycle=tuple(sorted(life)),
        rows=rows,
        notes=tuple(notes),
        extra=tuple(extra),
    )


# ------------------------------------------------------------------ step and run


def _step(w: World, op, p: Params) -> tuple[World, Obs | None]:
    if isinstance(op, Create):
        if op.maker != "global":
            w = _use(w, "C16")
            w = replace(w, tick=w.tick + SETTLE)
        return _create(w, p, op.kind, op.var, op.maker, op.visible_to), None
    if isinstance(op, CreateN):
        for i in range(op.n):
            w = _create(w, p, op.kind, None, "global", op.visible_to)
            if (i + 1) % op.per_tick == 0 or i + 1 == op.n:
                w = replace(w, tick=w.tick + 1)
        return w, None
    if isinstance(op, Adopt):
        value = w.lce if op.source == "lce" else w.lti
        return _use(replace(w, vars=_set(w.vars, op.var, value)), "C10", "C11", "C12"), None
    if isinstance(op, Destroy):
        return _destroy_value(w, p, op.action, var_value(w, op.var)), None
    if isinstance(op, DestroyAll):
        return _destroy_all(w, p, op.action), None
    if isinstance(op, Join):
        pl = replace(player(w, op.player), present=True, alive=True, joined=True)
        bot = BotRef(op.player)
        w = _use(replace(_set_player(w, pl), tick=w.tick + LONG_SETTLE, lce=bot, glce=bot), "X2")
        return w, None
    if isinstance(op, Die):
        pl = replace(player(w, op.player), alive=False)
        return _use(replace(_set_player(w, pl), tick=w.tick + DIE_SETTLE), "C24"), None
    if isinstance(op, Respawn):
        pl = replace(player(w, op.player), alive=True)
        return _use(replace(_set_player(w, pl), tick=w.tick + LONG_SETTLE), "C25"), None
    if isinstance(op, Leave):
        return _leave(w, p, op.player), None
    if isinstance(op, LeftRuleReads):
        return replace(w, armed=w.armed + (op.player,)), None
    if isinstance(op, Tick):
        return replace(w, tick=w.tick + op.n), None
    if isinstance(op, Checkpoint):
        w = _use(replace(w, tick=w.tick + SETTLE), "C14", "C15")
        for v, val in w.vars:
            d = find_dead(w, val) if isinstance(val, int) and not isinstance(val, bool) else None
            if d is not None and var_kind(w, v) in ENTITY_KINDS:
                fam = "exists_after_leave" if d.how == "leave" else "exists_after_destroy"
                # the row deciding the reading goes to notes (observe), not to
                # the rows every field at this checkpoint rests on
                w, _ = _consult(w, p, f"{fam}.{d.kind}")
        o = observe(w, p, op.label)
        return replace(w, rows=frozenset()), o
    if isinstance(op, PoolPush):
        es = pool_entries(w, op.pool) + ((var_value(w, op.var), op.owner),)
        return replace(w, pools=_set(w.pools, op.pool, es)), None
    if isinstance(op, PoolDestroy):
        es = pool_entries(w, op.pool)
        w = _destroy_value(w, p, op.action, es[op.index][0])
        es = es[:op.index] + es[op.index + 1:]
        return replace(w, pools=_set(w.pools, op.pool, es)), None
    if isinstance(op, PoolForget):
        es = pool_entries(w, op.pool)
        return replace(w, pools=_set(w.pools, op.pool, es[:op.index] + es[op.index + 1:])), None
    if isinstance(op, SetNone):
        return replace(w, vars=_set(w.vars, op.var, None)), None
    if isinstance(op, Measure):
        return _measure(w, op), None
    raise TypeError(f"not a game operation: {op!r}")


def step(world: World, op, params: Params) -> tuple[World, Obs | None]:
    """One game operation. A halted world changes no more, but still observes."""
    if world.halted and not isinstance(op, Checkpoint):
        return world, None
    return _step(world, op, params)


@dataclass(frozen=True)
class Seq:
    """A sequence as the model runs it (gen/ops.py reads and writes JSON)."""
    ops: tuple
    players: tuple = ("host",)
    vars: tuple = ()     # (name, kind)
    pools: tuple = ()    # (name, kind, max)
    seed: int = 0
    layer: str = "game"
    target: str = "sim"
    kind: str = "regression"

    def initial(self) -> World:
        return initial(self.players, dict(self.vars), {n: (k, m) for n, k, m in self.pools})


def _expander(expand):
    if expand is None:
        from . import libspec
        return libspec.expand
    return expand


def walk(seq, params: Params, expand=None, world: World | None = None):
    """Yield (world_before, game_op, world_after, obs) for every game op,
    lowering library operations through `expand` (libspec by default)."""
    expand = _expander(expand)
    w = world if world is not None else (seq.initial() if isinstance(seq, Seq) else initial())
    stack = list(reversed(seq.ops if isinstance(seq, Seq) else tuple(seq)))
    while stack:
        op = stack.pop()
        if not isinstance(op, GAME_OPS):
            stack.extend(reversed(expand(op, w)))
            continue
        w2, o = step(w, op, params)
        yield w, op, w2, o
        w = w2


def run(seq, params: Params, expand=None) -> Trace:
    """The checkpoints' observations."""
    obs = []
    w = None
    for _, _, w, o in walk(seq, params, expand):
        if o is not None:
            obs.append(o)
    if w is None:
        w = seq.initial() if isinstance(seq, Seq) else initial()
    return Trace(obs=tuple(obs), touched=w.touched, halted=w.halted, taint=w.taint)


def final_world(seq, params: Params, expand=None) -> World:
    w = seq.initial() if isinstance(seq, Seq) else initial()
    for _, _, w, _ in walk(seq, params, expand):
        pass
    return w


def lower(seq: Seq, params: Params | None = None, expand=None) -> Seq:
    """The sequence with library operations expanded into game operations."""
    params = params or Params.measured()
    ops = tuple(op for _, op, _, _ in walk(seq, params, expand))
    return replace(seq, ops=ops, layer="game")
