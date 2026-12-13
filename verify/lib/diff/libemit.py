"""Library mode: a `lib` sequence as a program that calls the real std::entity.

`diff/emit.py` lowers library operations to hand-written game operations
(the RFC's reading, `refmodel/libspec.py`), so it checks the model, not a
library. This module emits the same sequence with the library's own API:

* each pool is a `Pool<Fx|Marker|Hud|WorldText|HudBar|WorldBar>`;
* `Keep` is `pool.keep(handle, owner, max)`, `RecycleOldest` and `Clear`
  the pool methods, `HandleDestroy` the handle's `destroy()` (through one
  scratch global per handle type, the id written back from `raw()`);
* `EntitiesFree`/`EntitiesFit`/`TextsFree`/`TextsFit` the budget functions;
* a `UiLine` creates its text and adopts it with `<Type>::adopt()`;
* the glue rules E1, E2 and E3 are docs/std/entity.md's blocks at
  lib-entity 435897f, verbatim, with the docs' one rename (`trails` -> one
  line per pool the program declares). E1 and E2 fire on the game's own
  `died` and `left` events, so the model sequence is adapted (`adapt`):
  each `Die` and `Leave` is followed at once by its glue operation. The
  audit's clear of every pool is E3, raised by `reset_requested`.

The observation layout is `emit.layout` of the lowered sequence, so the
runner decodes and compares both programs the same way; pool entries are
read from the library's own fields (`pool.ids`, `pool.owners`: the
language has no field privacy). A handle given to `keep` or `destroy` is
built from the stored raw id (`Fx { id: hv[k] }`), which is what
`Fx::adopt()` returns on the line after the creation.

`aura` (E1, E3) is declared and never set, so its lines destroy Null:
whether the game minds is C20 (unknown; the simulator does nothing).

With `lib="ui"` (std::ui, phase3/lib-ui 2344486) the program also calls
std::ui: a `UiLine` becomes `UiLineGuarded` (`adapt`), std::ui's reading
(create only below the cap, adopt only when Text Count rose by one, else
none), emitted as `right`, `label_at`, `bar_top` or `bar_at`; the budget
checks are std::ui's `texts_free` and `texts_fit`; and the pools of HUD
texts are swept by docs/std/ui.md's glue rule U1 verbatim (`personal` ->
one line per such pool) instead of E2.
"""

from __future__ import annotations

import os
import sys
from dataclasses import replace

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from diff import emit  # noqa: E402
from refmodel import libspec as L  # noqa: E402
from refmodel import pools as P  # noqa: E402

LIB_COMMIT = "435897f"
TYPE = {"effect": "Fx", "beam": "Fx", "icon": "Marker", "hud": "Hud", "world": "WorldText",
        "hud_bar": "HudBar", "world_bar": "WorldBar"}
SCRATCH = {"Fx": "s_fx", "Marker": "s_marker", "Hud": "s_hud", "WorldText": "s_world",
           "HudBar": "s_hudbar", "WorldBar": "s_worldbar"}

# docs/std/entity.md "Rules you write" at lib-entity 435897f, verbatim
# (test_libemit.py checks them against `git show 435897f:docs/std/entity.md`).
E1 = """// E1: death destroys nothing in the game, so the mode decides what goes.
rule "entity: cleanup on died" on died(team: All, player: All) {
    aura.destroy();
    trails.release(event_player());
}
"""
E2 = """// E2: the `left` rule only raises a flag, and a global rule sweeps the
// pool, so the sweep's loop counters are global variables, not the
// leaver's own (whether a `left` rule can use the leaver's variables is
// not measured).
global sweep: Bool;

rule "entity: cleanup on left" on left(team: All, player: All) {
    sweep = true;
}

rule "entity: sweep the pool" when sweep {
    sweep = false;
    // A tick later the leaver no longer exists (facts paste F5e).
    wait(0.016);
    trails.release_gone();
    // Another leave during the wait raised the flag again: sweep again.
    loop_if_condition_is_true();
}
"""
E3 = """// E3: a reset destroys what the round made: the pool, and every player's
// handles (another player's handle is dropped by value, then reset).
rule "entity: reset" when reset_requested {
    reset_requested = false;
    trails.clear();
    for p in all_players() {
        drop(p.aura);
        p.aura = Fx::none();
    }
}
"""
GLUE = (E1, E2, E3)

# The fix round, lib-entity 0fb6ad6 (`--lib entity@0fb6ad6`): docs/std/entity.md
# "Rules you write" at 0fb6ad6, verbatim (the same blocks as entity-partial.md's
# "Current snippets"; test_libemit.py checks them with git show). Auras are a
# pool (`auras`, declared as the docs say), E2 waits a second, and text
# handles are made by `create` through `checked_text`, so a ui line is the
# guarded one (`UiLineGuarded`), as in std::ui.
FIX_COMMIT = "0fb6ad6"
E1_FIX = """// E1: death destroys nothing in the game, so the mode decides what goes.
rule "entity: cleanup on died" on died(team: All, player: All) {
    auras.release(event_player());
    trails.release(event_player());
}
"""
E2_FIX = """// E2: the `left` rule only raises a flag, and a global rule sweeps the
// pools, so the sweep's loop counters are global variables, not the
// leaver's own (whether a `left` rule can use the leaver's variables is
// not measured).
global sweep: Bool;

rule "entity: cleanup on left" on left(team: All, player: All) {
    sweep = true;
}

rule "entity: sweep the pools" when sweep {
    sweep = false;
    // A bot no longer existed one second after it left (facts paste F5e);
    // sooner is not measured, so the sweep waits that second.
    wait(1);
    auras.release_gone();
    trails.release_gone();
    // Another leave during the wait raised the flag again: sweep again,
    // a second later.
    loop_if_condition_is_true();
}
"""
E3_FIX = """// E3: a reset destroys what the round made, pool by pool.
rule "entity: reset" when reset_requested {
    reset_requested = false;
    auras.clear();
    trails.clear();
}
"""
GLUE_FIX = (E1_FIX, E2_FIX, E3_FIX)
FIX = "entity@" + FIX_COMMIT

# lib-ui-3 067ce5c (`--lib ui@067ce5c`): std::ui on the fix round. Its
# creating functions go through std::entity's `checked_text`, the budget is
# std::entity's, and the docs have U1 (E2 for the text pool) and the reset
# rules E3 and U2, each with its own flag (`entity_reset`, `ui_reset`). All
# are verbatim (test_libemit.py checks them with git show), with the docs'
# rename only: a line per pool. U2 names the ui example's handles, so the
# program declares them (none throughout). std/ui.ovr and std/entity.ovr are
# the same files as at 728dcff, whose U2 had to have its flag renamed here.
UI2_COMMIT = "067ce5c"
UI2 = "ui@" + UI2_COMMIT
U1_UI2 = """// U1: the `left` rule only raises a flag, and a global rule sweeps the
// pool of per-player texts, so the sweep's loop counters are global
// variables, not the leaver's own (whether a `left` rule can use the
// leaver's variables is not measured).
global ui_sweep: Bool;

rule "ui: cleanup on left" on left(team: All, player: All) {
    ui_sweep = true;
}

rule "ui: sweep the per-player texts" when ui_sweep {
    ui_sweep = false;
    // A bot no longer existed one second after it left (facts paste F5e);
    // sooner is not measured, so the sweep waits that second.
    wait(1);
    personal.release_gone();
    // Another leave during the wait raised the flag again: sweep again,
    // a second later.
    loop_if_condition_is_true();
}
"""
U2_UI2 = """// U2: a reset destroys the texts the round made; the rules that make them
// make them again (the body names this mode's own handles and pools). Its
// flag is its own, so another library's reset rule cannot clear it first;
// the mode's round start raises every library's reset flag.
global ui_reset: Bool;

rule "ui: reset" when ui_reset {
    ui_reset = false;
    team1_line.destroy();
    team2_line.destroy();
    first_row.destroy();
    second_row.destroy();
    third_row.destroy();
    capture_bar.destroy();
    hill_bar.destroy();
    hud_made = false;
    personal.clear();
}
"""
E3_UI2 = """// E3: a reset destroys what the round made, pool by pool. Its flag is its
// own, so another library's reset rule cannot clear it first; the mode's
// round start raises every library's reset flag.
global entity_reset: Bool;

rule "entity: reset" when entity_reset {
    entity_reset = false;
    auras.clear();
    trails.clear();
}
"""
# What U2's body names besides the pool: the ui example's declarations.
U2_HANDLES = ("global team1_line: Hud;", "global team2_line: Hud;", "global first_row: Hud;",
              "global second_row: Hud;", "global third_row: Hud;", "global capture_bar: HudBar;",
              "global hill_bar: WorldBar;", "global hud_made: Bool;")


LIBS = ("entity", FIX, "ui", UI2)
# What the mode's round start raises: one flag per library's reset rule.
RESET_FLAGS = {UI2: ["entity_reset = true;", "ui_reset = true;"]}
# Glue or usage mutants (diff/librun.py --glue-mutant): the library unchanged.
GLUE_MUTANT = None

UI_COMMIT = "2344486"
# docs/std/ui.md "Rules you write" at lib-ui 2344486, verbatim.
U1 = """// U1: the `left` rule only raises a flag, and a global rule sweeps the
// pool of per-player texts, so the sweep's loop counters are global
// variables, not the leaver's own (whether a `left` rule can use the
// leaver's variables is not measured).
global ui_sweep: Bool;

rule "ui: cleanup on left" on left(team: All, player: All) {
    ui_sweep = true;
}

rule "ui: sweep the per-player texts" when ui_sweep {
    ui_sweep = false;
    // A tick later the leaver no longer exists (facts paste F5e).
    wait(0.016);
    personal.release_gone();
    // Another leave during the wait raised the flag again: sweep again.
    loop_if_condition_is_true();
}
"""
# The std::ui function that makes each text kind, for everyone.
UI_FN = {"hud": 'right(|| "")', "world": 'label_at(|| vector(0, 0, 0), || "")',
         "hud_bar": 'bar_top(|| 50, || "")', "world_bar": 'bar_at(|| vector(0, 0, 0), || 50, || "")'}


def per_pool(block: str, pools, name: str = "trails", only=None) -> str:
    """The docs' rename: each line naming `name` once per pool (of the
    indices `only`, if given; with none, the line goes)."""
    out = []
    idx = range(len(pools)) if only is None else only
    for line in block.splitlines(keepends=True):
        if f"{name}." in line:
            out += [line.replace(f"{name}.", f"pool{i}.") for i in idx]
        else:
            out.append(line)
    return "".join(out)


def glue(pools, lib: str = "entity") -> list[str]:
    """The glue blocks with the docs' renames, in program order."""
    if lib == "entity":
        return [per_pool(b, pools) for b in (E1, E2, E3)]
    if lib == FIX:
        return [per_pool(b, pools) for b in GLUE_FIX]
    if lib == UI2:
        huds = [i for i, (_, k, _) in enumerate(pools) if k == "hud"]
        rest = [i for i in range(len(pools)) if i not in huds]
        return [per_pool(E1_FIX, pools), per_pool(E2_FIX, pools, only=rest),
                per_pool(U1_UI2, pools, "personal", huds), per_pool(E3_UI2, pools, only=rest),
                per_pool(U2_UI2, pools, "personal", huds)]
    huds = [i for i, (_, k, _) in enumerate(pools) if k == "hud"]
    rest = [i for i in range(len(pools)) if i not in huds]
    return [per_pool(E1, pools), per_pool(E2, pools, only=rest), per_pool(U1, pools, "personal", huds),
            per_pool(E3, pools)]


def adapt(seq: P.Seq, lib: str = "entity") -> P.Seq:
    """The sequence as the library program runs it: glue E1 / E2 at once
    after every `Die` / `Leave` (they fire on the event), and no later
    copy of it. With `lib="ui"`, every `UiLine` is std::ui's guarded one."""
    out, skip = [], set()
    ops = list(seq.ops)
    for k, op in enumerate(ops):
        if isinstance(op, L.Clear):
            # The audit's clear (before its `glue:clear` checkpoint) is E3:
            # every pool, whatever room the generator had left.
            nxt = next((o for o in ops[k + 1:] if not isinstance(o, L.Clear)), None)
            if isinstance(nxt, P.Checkpoint) and nxt.label.startswith("glue:clear"):
                if not (out and isinstance(out[-1], L.Clear)):
                    out += [L.Clear(n) for n, _, _ in seq.pools]
                continue
        if isinstance(op, P.Checkpoint) and op.label.startswith("glue:clear") and not (out and isinstance(out[-1], L.Clear)):
            out += [L.Clear(n) for n, _, _ in seq.pools]
        if isinstance(op, (L.GlueDeath, L.GlueLeave)):
            key = (type(op), op.player)
            if key in skip:
                skip.discard(key)
                continue
        if lib in ("ui", FIX, UI2) and isinstance(op, L.UiLine):
            op = L.UiLineGuarded(op.kind, op.var, op.maker, op.visible_to)
        out.append(op)
        if isinstance(op, P.Die):
            out.append(L.GlueDeath(op.player))
            skip.add((L.GlueDeath, op.player))
        if isinstance(op, P.Leave):
            out.append(L.GlueLeave(op.player))
            skip.add((L.GlueLeave, op.player))
    return replace(seq, ops=tuple(out))


def _clear_run(ops, i: int, pools) -> int:
    """If ops[i:] starts with a Clear of every pool in order, its length."""
    names = [n for n, _, _ in pools]
    run = ops[i:i + len(names)]
    if len(run) == len(names) and all(isinstance(o, L.Clear) and o.pool == n for o, n in zip(run, names)):
        return len(names)
    return 0


def _lib_lines(op, lay: emit.Layout, seq: P.Seq, lib: str = "entity") -> list[str]:
    hv = lambda v: f"hv[{lay.vars.index(v)}]"  # noqa: E731
    kinds = dict(seq.vars)
    pools = {n: (i, k, m) for i, (n, k, m) in enumerate(seq.pools)}
    nums = lambda name: f"nums[{lay.numbers.index(name)}]"  # noqa: E731

    def owner(o):
        return "null" if o == "global" else f"pr[{lay.players.index(o)}]"

    if isinstance(op, L.Keep):
        i, kind, mx = pools[op.pool]
        if GLUE_MUTANT == "panel_not_kept" and kind == "hud":
            return [f"// panel_not_kept: {TYPE[kind]} {{ id: {hv(op.var)} }} is not kept in pool{i}"]
        return [f"pool{i}.keep({TYPE[kind]} {{ id: {hv(op.var)} }}, {owner(op.owner)}, {mx});"]
    if isinstance(op, L.Release):
        return [f"pool{pools[op.pool][0]}.release({owner(op.owner)});"]
    if isinstance(op, L.ReleaseGone):
        return [f"pool{pools[op.pool][0]}.release_gone();"]
    if isinstance(op, L.RecycleOldest):
        return [f"pool{pools[op.pool][0]}.recycle_oldest();"]
    if isinstance(op, L.Clear):
        return [f"pool{pools[op.pool][0]}.clear();"]
    if isinstance(op, L.HandleDestroy):
        t = TYPE[kinds[op.var]]
        s = SCRATCH[t]
        return [f"{s} = {t} {{ id: {hv(op.var)} }};", f"{s}.destroy();", f"{hv(op.var)} = {s}.raw();"]
    if isinstance(op, L.EntitiesFree):
        return [f"{nums(op.name)} = entities_free({op.reserve});"]
    if isinstance(op, L.TextsFree):
        return [f"{nums(op.name)} = texts_free({op.reserve});"]
    if isinstance(op, L.EntitiesFit):
        return [f"{nums(op.name)} = if entities_fit({op.n}, {op.reserve}) {{ 1 }} else {{ 0 }};"]
    if isinstance(op, L.TextsFit):
        return [f"{nums(op.name)} = if texts_fit({op.n}, {op.reserve}) {{ 1 }} else {{ 0 }};"]
    if isinstance(op, L.UiLine):
        if op.maker != "global":
            raise ValueError("a ui line made by a player")
        t = TYPE[op.kind]
        return [emit.CREATE[op.kind].format(v=emit._vis(lay, op.visible_to)) + ";",
                "seen[sk] = last_text_id();", "sk += 1;", f"{hv(op.var)} = {t}::adopt().raw();"]
    if isinstance(op, L.UiLineGuarded) and lib == FIX:
        if op.maker != "global":
            raise ValueError("a ui line made by a player")
        make = emit.CREATE[op.kind].format(v=emit._vis(lay, op.visible_to))
        return ["t_before = text_count();", f"{hv(op.var)} = {TYPE[op.kind]}::create(|| {make}).raw();",
                "if text_count() > t_before {", "    seen[sk] = last_text_id();", "    sk += 1;", "}"]
    if isinstance(op, L.UiLineGuarded) and lib == UI2:
        if op.maker != "global" or op.visible_to != "all":
            raise ValueError("std::ui makes texts for everyone, from a global rule")
        return ["t_before = text_count();", f"{hv(op.var)} = {UI_FN[op.kind]}.raw();",
                "if text_count() > t_before {", "    seen[sk] = last_text_id();", "    sk += 1;", "}"]
    if isinstance(op, L.UiLineGuarded):
        if op.maker != "global" or op.visible_to != "all":
            raise ValueError("std::ui makes texts for everyone, from a global rule")
        return ["t_before = text_count();", f"{hv(op.var)} = {UI_FN[op.kind]}.raw();",
                "if text_count() > t_before {", "    seen[sk] = last_text_id();", "    sk += 1;", "}"]
    if isinstance(op, (L.GlueDeath, L.GlueLeave)):
        return []  # E1 / E2 fire on the event, during the Die / Leave wait
    if isinstance(op, L.GlueReset):
        return RESET_FLAGS.get(lib, ["reset_requested = true;"]) + ["wait(0.1);"]
    raise TypeError(f"no library form for {op!r}")


def ovr(seq: P.Seq, lib: str = "entity") -> str:
    """The library program for `seq` (already `adapt`ed with the same `lib`)."""
    low = P.lower(seq)
    lay = emit.layout(low)
    types = sorted({TYPE[k] for _, k in seq.vars} | {TYPE[k] for _, k, _ in seq.pools} | {"Fx"} |
                   ({"Hud", "HudBar", "WorldBar"} if lib == UI2 else set()))
    lines = [
        "//! verify/lib library-mode program (generated by verify/lib/diff/libemit.py; do not edit).",
        {"entity": f"//! std::entity at lib-entity {LIB_COMMIT}", FIX: f"//! std::entity at lib-entity {FIX_COMMIT}",
         UI2: f"//! std::entity and std::ui at lib-ui-3 {UI2_COMMIT}",
         "ui": f"//! std::entity and std::ui at lib-ui {UI_COMMIT}"}[lib] +
        f"; seed {seq.seed}, kind {seq.kind}, {len(seq.ops)} operations.",
        "",
    ] + ([
        "use std::entity::{" + ", ".join(types) + ", Pool, Handle, drop, entities_free, entities_fit, "
        "texts_free, texts_fit};",
    ] if lib == "entity" else [
        "use std::entity::{" + ", ".join(types) + ", Pool, Handle, entities_free, entities_fit, "
        "texts_free, texts_fit};",
        "global auras: Pool<Fx> = Pool::empty();",
        "global t_before: Number = 0;",
    ] if lib == FIX else [
        "use std::entity::{" + ", ".join(types) + ", Pool, Handle, entities_free, entities_fit, "
        "texts_free, texts_fit};",
        "use std::ui::{right, label_at, bar_top, bar_at};",
        "global auras: Pool<Fx> = Pool::empty();",
        "global t_before: Number = 0;",
        *U2_HANDLES,
    ] if lib == UI2 else [
        "use std::entity::{" + ", ".join(types) + ", Pool, Handle, drop, entities_free, entities_fit};",
        "use std::ui::{right, label_at, bar_top, bar_at, texts_free, texts_fit};",
        "global t_before: Number = 0;",
    ]) + [
        "",
        "global seen: [Any] = [];", "global sk: Number = 0;", "global cp: Number = 0;", "global j: Number = 0;",
        "global hv: [Any] = [];", "global pr: [Any] = [];",
        f"global nums: [Number] = [{', '.join(str(emit.NOT_MEASURED) for _ in lay.numbers)}];",
        "global e0: Number = 0;", "global t0: Number = 0;",
        "global rq_kind: Number = 0;", "global rq_who = null;", "global rq_vis = null;", "global rq_var: Number = -1;",
        "global armed: Number = 0;", "global left_fired: Number = 0;", "global left_tag: Number = -1;",
        "global left_exists: Number = -1;", "global left_eq: Number = -1;", "global stage: Number = 0;",
        "player tag: Number = 0;",
    ] + ([] if lib == UI2 else ["global reset_requested: Bool;"]) + ([] if lib in (FIX, UI2) else ["player aura: Fx;"])
    for t in types:
        lines.append(f"global {SCRATCH[t]}: {t};")
    for i, (_, kind, _) in enumerate(seq.pools):
        lines.append(f"global pool{i}: Pool<{TYPE[kind]}> = Pool::empty();")
    n_cp = sum(1 for op in low.ops if isinstance(op, P.Checkpoint))
    banks = max(1, (n_cp + emit.BANK - 1) // emit.BANK)
    for b in range(banks):
        lines.append(f"global obs{b}: [Number] = [];")
    for b in range(banks):
        fn = "\n".join(emit._checkpoint_fn(lay, b))
        for i in range(len(seq.pools)):
            fn = fn.replace(f"pool{i}_ids", f"pool{i}.ids").replace(f"pool{i}_owners", f"pool{i}.owners")
        lines += [""] + fn.split("\n")
    lines += [""] + emit._own_rule() + [""]
    lines += [
        'rule "left" on left(team: All, player: All) {',
        "    left_fired += 1;", "    if armed == 1 {", "        armed = 0;",
        "        left_tag = if event_player().tag == 42 { 1 } else { 0 };",
        "        left_exists = if entity_exists(event_player()) { 1 } else { 0 };",
        "        left_eq = if pr.contains(event_player()) { 1 } else { 0 };", "    }", "}", "",
        "// ------------------------------------------------------------ glue rules (docs/std/entity.md"
        + (", docs/std/ui.md" if lib == "ui" else "") + ", verbatim)",
        "",
    ]
    for block in glue(seq.pools, lib):
        lines += block.rstrip("\n").split("\n") + [""]
    lines += [
        "#[allow(W0605, W0606, W0607, W0654)]",
        'rule "sequence" {',
        "    wait(2);", "    wait_until(has_spawned(host_player()), 9999);", "    wait(1);",
        "    pr[0] = host_player();", "    e0 = entity_count();", "    t0 = text_count();",
    ]
    ops = seq.ops
    k = i = 0
    while i < len(ops):
        op = ops[i]
        if isinstance(op, P.Checkpoint):
            lines += ["    " + x for x in (f"// {op.label}", "wait(0.25);", f"checkpoint{k // emit.BANK}();")]
            k += 1
            i += 1
            continue
        n = _clear_run(ops, i, seq.pools) if isinstance(op, L.Clear) else 0
        if n:
            lines += ["    // E3 (and U2): the clear of every pool", *("    " + x for x in RESET_FLAGS.get(lib, ["reset_requested = true;"])),
                      "    wait(0.1);"]
            i += n
            continue
        if isinstance(op, P.Die):
            # In `--scenario bots` the skirmish kills a dummy bot without a
            # `died` event (entity-qual finding): a kill of a dead bot fires
            # nothing, so E1 would never run. Kill it when it is alive.
            who = f"pr[{lay.players.index(op.player)}]"
            body = [f"wait_until(is_alive({who}), 5);"] + emit._op_lines(op, lay)
        elif isinstance(op, P.Leave) and lib in (FIX, UI2):
            # E2 (0fb6ad6) sweeps a second after the leave: Leave waits 1.5 s;
            # half a second more keeps the sweep clear of the next checkpoint.
            body = emit._op_lines(op, lay) + ["wait(0.5);"]
        elif isinstance(op, P.GAME_OPS):
            body = emit._op_lines(op, lay)
        else:
            body = _lib_lines(op, lay, seq, lib)
        lines += ["    " + x for x in body]
        i += 1
    lines += ["    stage = 99;", "}", ""]
    return "\n".join(lines)


def seconds(seq: P.Seq) -> int:
    return emit.seconds(P.lower(seq)) + 5 + sum(1 for o in seq.ops if isinstance(o, P.Leave))
