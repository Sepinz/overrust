"""The library layer: what each `entity` / `ui` call does, as game operations.

Written from the "Functions" tables and glue sections of RFC 0001 and
RFC 0002 (docs/rfcs/, revised 2026-12-13), never from the library source.
`expand(lib_op, world)` returns the game operations the RFC text says the
call performs, given the state the call would read at run time. A library
bug shows as a difference between this expansion and the compiled library.

RFC sentences each expansion follows:
* keep: "stores the handle if it names something and the pool is under its
  limit; otherwise it destroys it at once" (so it destroys Null when the
  handle is none: design finding 6);
* release(owner): "destroy and forget owner's";
* release_gone(): "destroy and forget those of players no longer in the
  game" (an entry owned by Null, "none", is nobody's and is kept);
* recycle_oldest(): "destroy the oldest";
* clear(): every entry; handle destroy(): "destroy, then none";
* entities_free(r) = 128 - r - Entity Count; entities_fit(n, r) = free >= n;
  texts_free / texts_fit the same on Text Count;
* a `ui` line creates its text and adopts Last Text ID;
* glue E1 (death): release the dead player's pool entries; E2 (leave): a
  tick later, release_gone() on every pool; E2b/U1: destroy the leaver's
  handles; E3 (reset): clear() every pool, then drop and reset every handle.
"""

from __future__ import annotations

from dataclasses import dataclass

from .obs import is_unknown
from .pools import (Adopt, Create, Destroy, Measure, PoolDestroy, PoolPush, SetNone, Tick, text_count,
                    World, action_for, find_dead, find_live, player, pool_entries, pool_kind, pool_max, var_kind,
                    var_value)

ENTITY_CAP = 128  # RFC 0001 `ENTITY_CAP`
TEXT_CAP = 128    # RFC 0002 texts_free


@dataclass(frozen=True)
class Keep:
    pool: str
    var: str
    owner: str


@dataclass(frozen=True)
class Release:
    pool: str
    owner: str


@dataclass(frozen=True)
class ReleaseGone:
    pool: str


@dataclass(frozen=True)
class RecycleOldest:
    pool: str


@dataclass(frozen=True)
class Clear:
    pool: str


@dataclass(frozen=True)
class HandleDestroy:
    var: str


@dataclass(frozen=True)
class EntitiesFree:
    name: str
    reserve: int = 0


@dataclass(frozen=True)
class TextsFree:
    name: str
    reserve: int = 0


@dataclass(frozen=True)
class EntitiesFit:
    name: str
    n: int
    reserve: int = 0


@dataclass(frozen=True)
class TextsFit:
    name: str
    n: int
    reserve: int = 0


@dataclass(frozen=True)
class UiLine:
    """A `ui` function (top/left/right[_for], label_at, bar_top, bar_at):
    creates a text of `kind` and adopts Last Text ID into `var`."""
    kind: str
    var: str
    maker: str = "global"
    visible_to: str = "all"


@dataclass(frozen=True)
class UiLineGuarded:
    """std::ui's reading of a `ui` function (phase3/lib-ui 2344486): it
    creates only below the text cap and adopts only when Text Count rose
    by one, else the handle is none. Fixes design finding 1."""
    kind: str
    var: str
    maker: str = "global"
    visible_to: str = "all"


@dataclass(frozen=True)
class GlueDeath:
    player: str


@dataclass(frozen=True)
class GlueLeave:
    player: str


@dataclass(frozen=True)
class GlueLeaverHandles:
    player: str


@dataclass(frozen=True)
class GlueReset:
    pass


LIB_OPS = (Keep, Release, ReleaseGone, RecycleOldest, Clear, HandleDestroy, EntitiesFree, TextsFree,
           EntitiesFit, TextsFit, UiLine, UiLineGuarded, GlueDeath, GlueLeave, GlueLeaverHandles, GlueReset)


def _is_none(value) -> bool:
    # RFC 0001: none when never set, destroyed, or adopted at the cap. An
    # unpredictable value is taken as not none (the library cannot tell).
    return value is None and not is_unknown(value)


def _destroy_entries(w: World, pool: str, indices) -> tuple:
    action = action_for(pool_kind(w, pool))
    return tuple(PoolDestroy(pool, i, action) for i in sorted(indices, reverse=True))


def _pool_names(w: World) -> list[str]:
    return [n for n, _, _ in w.pool_meta]


def expand(op, world: World) -> tuple:
    w = world
    if isinstance(op, Keep):
        h = var_value(w, op.var)
        if _is_none(h) or len(pool_entries(w, op.pool)) >= pool_max(w, op.pool):
            return (Destroy(action_for(pool_kind(w, op.pool)), op.var),)
        return (PoolPush(op.pool, op.var, op.owner),)
    if isinstance(op, Release):
        es = pool_entries(w, op.pool)
        return _destroy_entries(w, op.pool, [i for i, (_, o) in enumerate(es) if o == op.owner])
    if isinstance(op, ReleaseGone):
        es = pool_entries(w, op.pool)
        gone = [i for i, (_, o) in enumerate(es) if o != "global" and not player(w, o).present]
        return _destroy_entries(w, op.pool, gone)
    if isinstance(op, RecycleOldest):
        return _destroy_entries(w, op.pool, [0]) if pool_entries(w, op.pool) else ()
    if isinstance(op, Clear):
        return _destroy_entries(w, op.pool, range(len(pool_entries(w, op.pool))))
    if isinstance(op, HandleDestroy):
        return (Destroy(action_for(var_kind(w, op.var)), op.var), SetNone(op.var))
    if isinstance(op, EntitiesFree):
        return (Measure(op.name, "entity", ENTITY_CAP, op.reserve),)
    if isinstance(op, TextsFree):
        return (Measure(op.name, "text", TEXT_CAP, op.reserve),)
    if isinstance(op, EntitiesFit):
        return (Measure(op.name, "entity", ENTITY_CAP, op.reserve, op.n),)
    if isinstance(op, TextsFit):
        return (Measure(op.name, "text", TEXT_CAP, op.reserve, op.n),)
    if isinstance(op, UiLine):
        return (Create(op.kind, op.var, op.maker, op.visible_to),)
    if isinstance(op, UiLineGuarded):
        if text_count(w) >= TEXT_CAP:
            return (SetNone(op.var),)
        return (Create(op.kind, op.var, op.maker, op.visible_to),)
    if isinstance(op, GlueDeath):
        return tuple(Release(p, op.player) for p in _pool_names(w))
    if isinstance(op, GlueLeave):
        return (Tick(1),) + tuple(ReleaseGone(p) for p in _pool_names(w))
    if isinstance(op, GlueLeaverHandles):
        out = []
        for v, val in w.vars:
            item = None if val is None or is_unknown(val) else find_live(w, val)
            dead_maker = _maker_of_dead(w, val)
            if (item is not None and item.maker == op.player) or dead_maker == op.player:
                out.append(HandleDestroy(v))
        return tuple(out)
    if isinstance(op, GlueReset):
        return tuple(Clear(p) for p in _pool_names(w)) + tuple(HandleDestroy(v) for v, _ in w.vars)
    raise TypeError(f"not a library operation: {op!r}")


def _maker_of_dead(w: World, value):
    if value is None or is_unknown(value):
        return None
    d = find_dead(w, value)
    return d.maker if d is not None else None


__all__ = [c.__name__ for c in LIB_OPS] + ["expand", "ENTITY_CAP", "TEXT_CAP"]
