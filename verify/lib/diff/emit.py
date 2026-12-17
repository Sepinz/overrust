"""A sequence of game operations as an OverRust program (design 2.5 (b)).

One global rule performs the operations in order and, at each
checkpoint, appends the observation to `global obsB: [Number]` (bank B
holds checkpoints 8B to 8B+7: an array holds at most 1,000 elements, L4)
as fixed fields (layout below); the runner reads the banks from the final
globals of `overrust simulate --json --scenario bots`. Bots' own creations run in an
`each_player` rule gated by a request (`rq_*`), as pools.ovr's E5 rule.

Handle codes are computed in the program with `==` (Index Of Array Value
on `seen`, the result of every creation attempt in order): -1 for Null,
-2 for a value no creation gave, otherwise the first creation that gave
that id. See refmodel/obs.py.

Layout of one checkpoint, all numbers:
  9000 + checkpoint index,
  Entity Count - baseline, Text Count - baseline,
  one code per handle in `layout(seq).handles` order (`@lce`, `@lti`, vars),
  Entity Exists (1/0) per entity-kind var,
  per pool: its length, then (code, owner code) per entry,
  per measured number (-999 if not measured yet),
  left_eq, left_exists, left_fired, left_tag.

Library sequences are lowered first (`refmodel.pools.lower`): the library
layer itself is checked in the model (gen/mutants.py) until the libraries
exist.
"""

from __future__ import annotations

import os
import sys
from dataclasses import dataclass

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from refmodel import pools as P  # noqa: E402

NOT_MEASURED = -999
MARK = 9000
BOT_TEAM = "Team::Team2"
BOT_SLOTS = (2, 3, 4, 5, 1)  # the bots world's own players use slots 0 and 1 of each team

CREATE = {
    "effect": "create_effect(visible_to: {v}, type: Effect::Sphere, color: Color::Red, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None)",
    "beam": "create_beam_effect(visible_to: {v}, start_position: vector(0, 0, 0), end_position: vector(1, 0, 0), color: Color::Red, reevaluation: EffectReevaluation::None)",
    "icon": "create_icon(visible_to: {v}, position: vector(0, 0, 0), icon: Icon::Flag, reevaluation: IconReevaluation::None)",
    "hud": "create_hud_text(visible_to: {v}, header: \"\", location: HudLocation::Right, sort_order: 60, reevaluation: HudReevaluation::None)",
    "world": "create_in_world_text(visible_to: {v}, header: \"\", position: vector(0, 0, 0))",
    "hud_bar": "create_progress_bar_hud_text(visible_to: {v}, value: 50, text: \"\")",
    "world_bar": "create_progress_bar_in_world_text(visible_to: {v}, value: 50, text: \"\", position: vector(0, 0, 0))",
}
DESTROY = {
    "effect": "destroy_effect", "icon": "destroy_icon", "hud": "destroy_hud_text",
    "world": "destroy_in_world_text", "hud_bar": "destroy_progress_bar_hud_text",
    "world_bar": "destroy_progress_bar_in_world_text",
}
DESTROY_ALL = {
    "effect": "destroy_all_effects", "icon": "destroy_all_icons", "hud": "destroy_all_hud_text",
    "world": "destroy_all_in_world_text", "hud_bar": "destroy_all_progress_bar_hud_text",
    "world_bar": "destroy_all_progress_bar_in_world_text",
}
KIND_CODE = {k: i + 1 for i, k in enumerate(P.KINDS)}


@dataclass(frozen=True)
class Layout:
    handles: tuple   # names in observation order
    vars: tuple      # var names, index = position in `hv`
    entity_vars: tuple
    pools: tuple
    numbers: tuple
    players: tuple


def layout(seq: P.Seq) -> Layout:
    names = sorted(dict(seq.vars))
    handles = tuple(sorted(names + ["@lce", "@lti"]))
    ent = tuple(v for v in names if dict(seq.vars)[v] in P.ENTITY_KINDS)
    nums = tuple(sorted({op.name for op in seq.ops if isinstance(op, P.Measure)}))
    return Layout(handles, tuple(names), ent, tuple(n for n, _, _ in seq.pools), nums, tuple(seq.players))


def _last(kind: str) -> str:
    return "last_created_entity()" if kind in P.ENTITY_KINDS else "last_text_id()"


def _vis(lay: Layout, v: str) -> str:
    if v == "all":
        return "all_players()"
    if v == "none":
        return "null"
    return f"pr[{lay.players.index(v)}]"


def _slot(lay: Layout, p: str) -> int:
    return BOT_SLOTS[lay.players.index(p) - 1]


def _code(expr: str) -> str:
    return f"if {expr} == null {{ -1 }} else if seen.contains({expr}) {{ seen.index_of({expr}) }} else {{ -2 }}"


def _owner(expr: str) -> str:
    return f"if {expr} == null {{ -1 }} else {{ pr.index_of({expr}) }}"


def _op_lines(op, lay: Layout) -> list[str]:
    hv = lambda v: f"hv[{lay.vars.index(v)}]"  # noqa: E731
    if isinstance(op, P.Create):
        if op.maker != "global":
            k = lay.vars.index(op.var) if op.var is not None else -1
            return [f"rq_vis = {_vis(lay, op.visible_to)};", f"rq_var = {k};",
                    f"rq_who = pr[{lay.players.index(op.maker)}];", f"rq_kind = {KIND_CODE[op.kind]};",
                    "wait(0.25);"]
        out = [CREATE[op.kind].format(v=_vis(lay, op.visible_to)) + ";",
               f"seen[sk] = {_last(op.kind)};", "sk += 1;"]
        if op.var is not None:
            out.append(f"{hv(op.var)} = {_last(op.kind)};")
        return out
    if isinstance(op, P.CreateN):
        per = op.per_tick
        out = [f"for i in 0..{op.n} {{",
               "    " + CREATE[op.kind].format(v=_vis(lay, op.visible_to)) + ";",
               f"    seen[sk] = {_last(op.kind)};", "    sk += 1;",
               f"    if i % {per} == {per - 1} {{", "        wait(0.016);", "    }", "}"]
        if op.n % per:
            out.append("wait(0.016);")
        return out
    if isinstance(op, P.Adopt):
        return [f"{hv(op.var)} = {'last_created_entity()' if op.source == 'lce' else 'last_text_id()'};"]
    if isinstance(op, P.Destroy):
        return [f"{DESTROY[op.action]}({hv(op.var)});"]
    if isinstance(op, P.DestroyAll):
        return [f"{DESTROY_ALL[op.action]}();"]
    if isinstance(op, P.Join):
        i = lay.players.index(op.player)
        return [f"create_dummy_bot(Hero::Ana, {BOT_TEAM}, {_slot(lay, op.player)}, vector(0, 0, 0), vector(0, 0, 1));",
                "wait(1.5);", f"pr[{i}] = players_in_slot({_slot(lay, op.player)}, {BOT_TEAM});"]
    if isinstance(op, P.Die):
        return [f"kill(pr[{lay.players.index(op.player)}], null);", "wait(1);"]
    if isinstance(op, P.Respawn):
        return [f"respawn(pr[{lay.players.index(op.player)}]);", "wait(1.5);"]
    if isinstance(op, P.Leave):
        return [f"destroy_dummy_bot({BOT_TEAM}, {_slot(lay, op.player)});", "wait(1.5);"]
    if isinstance(op, P.LeftRuleReads):
        return [f"pr[{lay.players.index(op.player)}].tag = 42;", "armed = 1;"]
    if isinstance(op, P.Tick):
        return [f"wait({0.016 * op.n:.3f});"]
    if isinstance(op, P.Checkpoint):
        return [f"// {op.label}", "wait(0.25);", "checkpoint();"]
    if isinstance(op, P.PoolPush):
        i = lay.pools.index(op.pool)
        owner = "null" if op.owner == "global" else f"pr[{lay.players.index(op.owner)}]"
        return [f"pool{i}_ids.push({hv(op.var)});", f"pool{i}_owners[pool{i}_ids.len() - 1] = {owner};"]
    if isinstance(op, P.PoolDestroy):
        i = lay.pools.index(op.pool)
        return [f"{DESTROY[op.action]}(pool{i}_ids[{op.index}]);",
                f"pool{i}_ids.remove_at({op.index});", f"pool{i}_owners.remove_at({op.index});"]
    if isinstance(op, P.PoolForget):
        i = lay.pools.index(op.pool)
        return [f"pool{i}_ids.remove_at({op.index});", f"pool{i}_owners.remove_at({op.index});"]
    if isinstance(op, P.SetNone):
        return [f"{hv(op.var)} = null;"]
    if isinstance(op, P.Measure):
        j = lay.numbers.index(op.name)
        count = "entity_count() - e0" if op.which == "entity" else "text_count() - t0"
        free = f"{op.base} - {op.reserve} - ({count})"
        if op.fit is None:
            return [f"nums[{j}] = {free};"]
        return [f"nums[{j}] = if {free} >= {op.fit} {{ 1 }} else {{ 0 }};"]
    raise TypeError(f"cannot emit {op!r}")


def _own_rule() -> list[str]:
    out = ['#[allow(W0605, W0606)]',
           'rule "own creations" on each_player(team: All, player: All) when rq_kind != 0 && event_player() == rq_who {']
    first = True
    for kind, n in KIND_CODE.items():
        kw = "if" if first else "} else if"
        first = False
        out += [f"    {kw} rq_kind == {n} {{",
                "        " + CREATE[kind].format(v="rq_vis") + ";",
                f"        seen[sk] = {_last(kind)};",
                "        if rq_var >= 0 {", f"            hv[rq_var] = {_last(kind)};", "        }"]
    out += ["    }", "    sk += 1;", "    rq_kind = 0;", "}"]
    return out


BANK = 8  # checkpoints per observation array (an array holds at most 1,000 elements, L4)


def _checkpoint_fn(lay: Layout, bank: int) -> list[str]:
    out = ["#[subroutine(global)]", f"fn checkpoint{bank}() {{",
           f"    obs{bank}.push({MARK} + cp);", "    cp += 1;",
           f"    obs{bank}.push(entity_count() - e0);", f"    obs{bank}.push(text_count() - t0);"]
    for h in lay.handles:
        expr = {"@lce": "last_created_entity()", "@lti": "last_text_id()"}.get(h) or f"hv[{lay.vars.index(h)}]"
        out.append(f"    obs{bank}.push({_code(expr)});")
    for v in lay.entity_vars:
        out.append(f"    obs{bank}.push(if entity_exists(hv[{lay.vars.index(v)}]) {{ 1 }} else {{ 0 }});")
    for i, _ in enumerate(lay.pools):
        out += [f"    obs{bank}.push(pool{i}_ids.len());",
                "    j = 0;",
                f"    while j < pool{i}_ids.len() {{",
                f"        obs{bank}.push({_code(f'pool{i}_ids[j]')});",
                f"        obs{bank}.push({_owner(f'pool{i}_owners[j]')});",
                "        j += 1;", "    }"]
    for j, _ in enumerate(lay.numbers):
        out.append(f"    obs{bank}.push(nums[{j}]);")
    out += [f"    obs{bank}.push(left_eq);", f"    obs{bank}.push(left_exists);", f"    obs{bank}.push(left_fired);", f"    obs{bank}.push(left_tag);", "}"]
    return out


def ovr(seq: P.Seq, target: str = "sim") -> str:
    """The program for `seq` (game operations only; lower library ones first)."""
    if target != "sim":
        raise ValueError("only the simulator target is emitted here; pastes/ writes the game probes")
    lay = layout(seq)
    lines = [
        "//! verify/lib differential program (generated by verify/lib/diff/emit.py; do not edit).",
        f"//! seed {seq.seed}, layer {seq.layer}, kind {seq.kind}, {len(seq.ops)} operations.",
        "",
        "global seen: [Any] = [];",
        "global sk: Number = 0;",
        "global cp: Number = 0;",
        "global j: Number = 0;",
        "global hv: [Any] = [];",
        "global pr: [Any] = [];",
        f"global nums: [Number] = [{', '.join(str(NOT_MEASURED) for _ in lay.numbers)}];",
        "global e0: Number = 0;",
        "global t0: Number = 0;",
        "global rq_kind: Number = 0;",
        "global rq_who = null;",
        "global rq_vis = null;",
        "global rq_var: Number = -1;",
        "global armed: Number = 0;",
        "global left_fired: Number = 0;",
        "global left_tag: Number = -1;",
        "global left_exists: Number = -1;",
        "global left_eq: Number = -1;",
        "global stage: Number = 0;",
        "player tag: Number = 0;",
    ]
    for i, _ in enumerate(lay.pools):
        lines += [f"global pool{i}_ids: [Any] = [];", f"global pool{i}_owners: [Any] = [];"]
    n_cp = sum(1 for op in seq.ops if isinstance(op, P.Checkpoint))
    banks = max(1, (n_cp + BANK - 1) // BANK)
    for b in range(banks):
        lines.append(f"global obs{b}: [Number] = [];")
    for b in range(banks):
        lines += [""] + _checkpoint_fn(lay, b)
    lines += [""] + _own_rule() + [""]
    lines += [
        'rule "left" on left(team: All, player: All) {',
        "    left_fired += 1;",
        "    if armed == 1 {",
        "        armed = 0;",
        "        left_tag = if event_player().tag == 42 { 1 } else { 0 };",
        "        left_exists = if entity_exists(event_player()) { 1 } else { 0 };",
        "        left_eq = if pr.contains(event_player()) { 1 } else { 0 };",
        "    }",
        "}",
        "",
        "#[allow(W0605, W0606, W0607, W0654)]",
        'rule "sequence" {',
        "    wait(2);",
        "    wait_until(has_spawned(host_player()), 9999);",
        "    wait(1);",
        "    pr[0] = host_player();",
        "    e0 = entity_count();",
        "    t0 = text_count();",
    ]
    k = 0
    for op in seq.ops:
        if isinstance(op, P.Checkpoint):
            lines += ["    " + x for x in (f"// {op.label}", "wait(0.25);", f"checkpoint{k // BANK}();")]
            k += 1
            continue
        lines += ["    " + x for x in _op_lines(op, lay)]
    lines += ["    stage = 99;", "}", ""]
    return "\n".join(lines)


def seconds(seq: P.Seq) -> int:
    from refmodel.params import Params
    return int(P.final_world(seq, Params.measured()).tick / 62.5) + 10
