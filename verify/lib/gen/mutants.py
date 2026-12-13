"""Checking the checker (design 3.6).

Library mutants: each is the RFC library with one plausible bug, written
as an alternative `expand` (the libraries do not exist yet; when they do,
the same bugs go into a scratch copy of their source). Each must be
caught by at least one oracle on a library-layer regression sequence:
a violation the correct expansion (`libspec.expand`) does not produce.

Model mutants: each measured parameter flipped. Each must be caught by
the simulator backend (the differential runner): no hypothesis of the
mutated model may agree with the simulator on every sequence.
"""

from __future__ import annotations

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from refmodel import libspec as L  # noqa: E402
from refmodel import pools as P  # noqa: E402
from refmodel.params import Params  # noqa: E402

from gen import oracles  # noqa: E402


def _keep_stores_none(op, w):
    if isinstance(op, L.Keep):
        if len(P.pool_entries(w, op.pool)) >= P.pool_max(w, op.pool):
            return (P.Destroy(P.action_for(P.pool_kind(w, op.pool)), op.var),)
        return (P.PoolPush(op.pool, op.var, op.owner),)
    return L.expand(op, w)


def _release_gone_no_destroy(op, w):
    if isinstance(op, L.ReleaseGone):
        es = P.pool_entries(w, op.pool)
        gone = [i for i, (_, o) in enumerate(es) if o != "global" and not P.player(w, o).present]
        return tuple(P.PoolForget(op.pool, i) for i in sorted(gone, reverse=True))
    return L.expand(op, w)


def _recycle_newest(op, w):
    if isinstance(op, L.RecycleOldest):
        es = P.pool_entries(w, op.pool)
        if not es:
            return ()
        return (P.PoolDestroy(op.pool, len(es) - 1, P.action_for(P.pool_kind(w, op.pool))),)
    return L.expand(op, w)


def _texts_free_127(op, w):
    if isinstance(op, L.TextsFree):
        return (P.Measure(op.name, "text", 127, op.reserve),)
    if isinstance(op, L.TextsFit):
        return (P.Measure(op.name, "text", 127, op.reserve, op.n),)
    return L.expand(op, w)


def _destroy_no_reset(op, w):
    if isinstance(op, L.HandleDestroy):
        return (P.Destroy(P.action_for(P.var_kind(w, op.var)), op.var),)
    return L.expand(op, w)


def _ui_adopts_lce(op, w):
    if isinstance(op, L.UiLine) and op.maker == "global":
        return (P.Create(op.kind, None, op.maker, op.visible_to), P.Adopt(op.var, "lce"))
    return L.expand(op, w)


LIB_MUTANTS = {
    "keep_stores_none": _keep_stores_none,
    "release_gone_no_destroy": _release_gone_no_destroy,
    "recycle_oldest_takes_newest": _recycle_newest,
    "texts_free_uses_127": _texts_free_127,
    "destroy_does_not_reset": _destroy_no_reset,
    "ui_adopts_lce": _ui_adopts_lce,
}

_M = Params.measured()
MODEL_MUTANTS = {
    "entity_cap_127": _M.with_value("entity_cap", 127),
    "text_cap_127": _M.with_value("text_cap", 127),
    "text_refused_lti_null": _M.with_value("text_refused_lti", "null"),
    "entity_refused_lce_keep": _M.with_value("entity_refused_lce", "keep"),
    "exists_after_destroy_effect_no": _M.with_value("exists_after_destroy.effect", "no"),
    "exists_after_leave_icon_yes": _M.with_value("exists_after_leave.icon", "yes"),
    "leave_keeps_own_hud": _M.with_value("leave_removes_own.hud", "no"),
    "leave_removes_viewer_only_hud": _M.with_value("leave_removes_viewer_only.hud", "yes"),
}
# Not in the design's list: flipping T8 (Player Left Match on a bot's leave)
# and the rows the 2026-12-13 sitting measured.
EXTRA_MODEL_MUTANTS = {
    "exists_after_destroy_icon_yes": _M.with_value("exists_after_destroy.icon", "yes"),
    "exists_after_destroy_beam_no": _M.with_value("exists_after_destroy.beam", "no"),
    "left_rule_reads_leaver_yes": _M.with_value("left_rule_reads_leaver", "yes"),
    "leaver_exists_yes": _M.with_value("leaver_exists_in_left_tick", "yes"),
    "leave_keeps_own_beam": _M.with_value("leave_removes_own.beam", "no"),
    "lce_after_wait_own_last": _M.with_value("lce_after_wait", "own_last"),
    "no_left_event_on_bot_leave": _M.with_value("left_event_on_bot_leave", "no"),
}


def lib_violations(seq: P.Seq, expand, params: Params | None = None) -> set:
    """Violations of `expand`'s trace, checked against the correct expansion."""
    params = params or Params.measured()
    ref = oracles.reference(seq, params)
    trace = P.run(seq, params, expand)
    return {(v.oracle, v.label) for v in oracles.check(seq, trace, ref, library=True)}


def lib_kills(seq: P.Seq, name: str, params: Params | None = None) -> set:
    """The (oracle, label) violations mutant `name` adds over the correct library."""
    base = lib_violations(seq, L.expand, params)
    return lib_violations(seq, LIB_MUTANTS[name], params) - base
