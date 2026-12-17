"""In-game pastes P1-P7 and P5-ui for the `entity` and `ui` facts (design section 4), std::entity and std::ui.

    python -I verify/lib/pastes/gen.py --overrust PATH --entity-overrust LIB_ENTITY_435897F_BUILD
        --entity-fix-overrust LIB_ENTITY_0FB6AD6_BUILD --ui-overrust LIB_UI_BUILD
        (or $OVERRUST and $OVERRUST_ENTITY)

P5 (p5.py: std::entity's glue rules E1-E4 in a small mode) and P7 (p7.py: the
API review's game rows) use std::entity, which is not on phase3/main: they
are compiled and simulated with a lib-entity build, named on the second
line of MANIFEST.tsv; P1-P4 and P6 with the build of the first line.

Writes p1-textcap.ovr, p2-ids.ovr, p3-destroys.ovr, p4-leave.ovr and p6-leave-texts.ovr (p6.py), compiles
each to .ow with `overrust compile`, runs each through `overrust simulate`
(refusing to write anything if a control row fails there), and writes:

* MANIFEST.tsv: a first line naming the build (git describe, sha256), then
  file, bytes, sha256 (sources and pastes);
* EXPECTED.tsv: for every reading, what it shows under each value of the
  parameter it decides (so the sitting's reading decides the parameter),
  a column with what that build's simulator shows (not evidence), and a
  last column with what the game showed on 2026-12-13 (game.py).

`--only NAME` rewrites one paste with the build MANIFEST.tsv already names
for it, and its lines there; EXPECTED.tsv keeps its predictions.

Every header is a fixed label of at most HEADER_MAX characters; readings
and verdicts go in the subheader. A reading about an entity is decided
only if a control row shows the entity was made; otherwise its INFO row
says "not decided".

Style as bench/ingame/limits/pools.ovr: a settings block (Skirmish, start
immediately), at most 8 creations or destroys a tick, `small_message`
stage markers, no text on screen while slots are measured (report rows are
made only after every probe entity and text is destroyed), a top line
`N passed N failed`, a report code (bit per control row) and `stage 99`.
Control rows are PASS/FAIL; parameter rows are INFO rows that name the
hypothesis the reading matches. An inconclusive reading decides nothing.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

from diff.sim import find_binary, identify  # noqa: E402
from pastes import p5, p5ui, p6, p7  # noqa: E402
from pastes.game import COLUMN, game_for  # noqa: E402
from pastes.glue_notes import as_written  # noqa: E402

SETTINGS = """settings {{
    main {{
        Description: "{desc}"
    }}
    modes {{
        Skirmish {{
        }}
        General {{
            Game Mode Start: Immediately
        }}
    }}
}}
"""

COMMON = """
global passed: Number = 0;
global failed: Number = 0;
global fail_mask: Number = 0;
global stage: Number = 0;
global host = null;
global bot_team = null;
global made: Number = 0;
global fresh: Number = 0;
global nulls: Number = 0;
global last_id = null;
global held = null;
global e0: Number = 0;
global t0: Number = 0;

/// One control row. `bit` is the row's bit in the report code.
fn report(row: Number, bit: Number, label: String, ok: Bool, detail: String) {
    if ok {
        create_hud_text(visible_to: all_players(), header: format!("PASS  {}", label), subheader: detail,
            location: HudLocation::Left, sort_order: row, header_color: Color::Green, subheader_color: Color::Gray,
            reevaluation: HudReevaluation::None);
        passed += 1;
    } else {
        create_hud_text(visible_to: all_players(), header: format!("FAIL  {}", label), subheader: detail,
            location: HudLocation::Left, sort_order: row, header_color: Color::Red, subheader_color: Color::Gray,
            reevaluation: HudReevaluation::None);
        failed += 1;
        fail_mask += bit;
    }
}

/// A parameter row: the reading and the hypothesis it matches.
fn info(row: Number, label: String, detail: String) {
    create_hud_text(visible_to: all_players(), header: format!("INFO  {}", label), subheader: detail,
        location: HudLocation::Right, sort_order: row, header_color: Color::SkyBlue, subheader_color: Color::Gray,
        reevaluation: HudReevaluation::None);
}

/// What Last Created Entity holds against `before`: 0 the same id, 1 Null, 2 a new id.
fn lce_kind(before: Any) -> Number {
    if last_created_entity() == null { 1 } else if last_created_entity() == before { 0 } else { 2 }
}

/// What Last Text ID holds against `before`: 0 the same id, 1 Null, 2 a new id.
fn lti_kind(before: Any) -> Number {
    if last_text_id() == null { 1 } else if last_text_id() == before { 0 } else { 2 }
}

#[subroutine(global)]
fn make_effects(n: Number) {
    made = 0;
    fresh = 0;
    nulls = 0;
    last_id = last_created_entity();
    while made < n {
        create_effect(visible_to: null, type: Effect::Sphere, color: Color::Red, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);
        if last_created_entity() == null {
            nulls += 1;
        } else if last_created_entity() != last_id {
            fresh += 1;
            held = last_created_entity();
        }
        last_id = last_created_entity();
        made += 1;
        if made % 8 == 0 {
            wait(0.016);
        }
    }
    wait(0.25);
}

#[subroutine(global)]
fn make_texts(n: Number) {
    made = 0;
    fresh = 0;
    nulls = 0;
    last_id = last_text_id();
    while made < n {
        create_hud_text(visible_to: null, header: "", location: HudLocation::Right, sort_order: 60, reevaluation: HudReevaluation::None);
        if last_text_id() == null {
            nulls += 1;
        } else if last_text_id() != last_id {
            fresh += 1;
            held = last_text_id();
        }
        last_id = last_text_id();
        made += 1;
        if made % 8 == 0 {
            wait(0.016);
        }
    }
    wait(0.25);
}

#[subroutine(global)]
fn make_bars(n: Number) {
    made = 0;
    fresh = 0;
    last_id = last_text_id();
    while made < n {
        create_progress_bar_hud_text(visible_to: null, value: 50, text: "");
        if last_text_id() != null && last_text_id() != last_id {
            fresh += 1;
        }
        last_id = last_text_id();
        made += 1;
        if made % 8 == 0 {
            wait(0.016);
        }
    }
    wait(0.25);
}

#[subroutine(global)]
fn make_world(n: Number) {
    made = 0;
    fresh = 0;
    last_id = last_text_id();
    while made < n {
        create_in_world_text(visible_to: null, header: "", position: vector(0, 0, 0));
        if last_text_id() != null && last_text_id() != last_id {
            fresh += 1;
        }
        last_id = last_text_id();
        made += 1;
        if made % 8 == 0 {
            wait(0.016);
        }
    }
    wait(0.25);
}

#[subroutine(global)]
fn clear_all() {
    destroy_all_hud_text();
    destroy_all_in_world_text();
    destroy_all_progress_bar_hud_text();
    destroy_all_progress_bar_in_world_text();
    destroy_all_effects();
    destroy_all_icons();
    wait(0.5);
}
"""

START = """    disable_built_in_game_mode_completion();
    wait(2);
    wait_until(has_spawned(host_player()), 9999);
    wait(1);
    host = host_player();
    bot_team = opposite_team_of(team_of(host));
    clear_all();
"""


HEADER_MAX = 40  # characters in any HUD header the pastes show


def top(title: str) -> str:
    return f"""    stage = 90;
    clear_all();
    create_hud_text(visible_to: all_players(), header: format!("{title}  {{}} passed  {{}} failed", passed, failed),
        subheader: format!("report code: {{}}   stage {{}}   INFO rows name the hypothesis each reading matches", fail_mask, stage),
        location: HudLocation::Top, sort_order: 0, header_color: Color::White, subheader_color: Color::Yellow);
"""


def kind_word(var: str, words=("keep", "null", "neither: no refusal")) -> str:
    return f'if {var} == 0 {{ "{words[0]}" }} else if {var} == 1 {{ "{words[1]}" }} else {{ "{words[2]}" }}'


# ---------------------------------------------------------------- P1 textcap

P1 = SETTINGS.format(desc="OverRust library facts P1: the text cap. Stand still; the report appears about 40 seconds after you spawn.") + """
//! P1 `textcap` (C11, C3, C9; RFC 0001 q3, RFC 0002 q2 and q5).
//! Generated by verify/lib/pastes/gen.py; expected readings in EXPECTED.tsv.
""" + COMMON + """
global t0_kind: Number = 0;
global t1_kind: Number = 0;
global t1_count: Number = 0;
global t1_fill: Number = 0;
global t2_world: Number = 0;
global t2_bar: Number = 0;
global t2_wbar: Number = 0;
global t3_count: Number = 0;
global t4_hud: Number = 0;
global t4_bar: Number = 0;
global t4_world: Number = 0;
global t4_count: Number = 0;
global t4_one: Number = 0;
global t5_kind: Number = 0;
global t5_count: Number = 0;
global a = null;

#[allow(W0605, W0606, W0651)]
rule "P1 text cap" {
""" + START + """
    // T0 (control, repeats E3c): a refused effect leaves LCE Null.
    stage = 1;
    small_message(all_players(), "P1 T0: the entity cap");
    make_effects(128);
    wait(0.016);
    a = last_created_entity();
    create_effect(visible_to: null, type: Effect::Sphere, color: Color::Red, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);
    t0_kind = lce_kind(a);
    clear_all();

    // T1: a HUD text at the text cap: Last Text ID kept (C11 keep) or Null.
    stage = 2;
    small_message(all_players(), "P1 T1: a HUD text at the text cap");
    t0 = text_count();
    make_texts(128);
    t1_fill = text_count() - t0;
    wait(0.016);
    a = last_text_id();
    create_hud_text(visible_to: null, header: "", location: HudLocation::Right, sort_order: 60, reevaluation: HudReevaluation::None);
    t1_kind = lti_kind(a);
    wait(0.25);
    t1_count = text_count() - t0;

    // T2: the other three text kinds at the cap.
    stage = 3;
    small_message(all_players(), "P1 T2: in-world text and bars at the cap");
    wait(0.016);
    a = last_text_id();
    create_in_world_text(visible_to: null, header: "", position: vector(0, 0, 0));
    t2_world = lti_kind(a);
    wait(0.016);
    a = last_text_id();
    create_progress_bar_hud_text(visible_to: null, value: 50, text: "");
    t2_bar = lti_kind(a);
    wait(0.016);
    a = last_text_id();
    create_progress_bar_in_world_text(visible_to: null, value: 50, text: "", position: vector(0, 0, 0));
    t2_wbar = lti_kind(a);

    // T3: the hazard: right after a refused text, destroy Last Text ID.
    stage = 4;
    small_message(all_players(), "P1 T3: destroy Last Text ID after a refusal");
    wait(0.016);
    create_hud_text(visible_to: null, header: "", location: HudLocation::Right, sort_order: 60, reevaluation: HudReevaluation::None);
    destroy_hud_text(last_text_id());
    wait(0.25);
    t3_count = text_count() - t0;
    clear_all();

    // T4: do bars share the 128 with HUD texts (C3)? 100 HUD, 100 bars, 100 in-world.
    stage = 5;
    small_message(all_players(), "P1 T4: bars and in-world texts against the 128");
    t0 = text_count();
    create_hud_text(visible_to: all_players(), header: "", location: HudLocation::Right, sort_order: 60, reevaluation: HudReevaluation::None);
    wait(0.25);
    t4_one = text_count() - t0;
    destroy_all_hud_text();
    wait(0.25);
    t0 = text_count();
    make_texts(100);
    t4_hud = fresh;
    make_bars(100);
    t4_bar = fresh;
    make_world(100);
    t4_world = fresh;
    t4_count = text_count() - t0;
    clear_all();

    // T5: at the cap, destroy one and create one in the same action list (C9).
    stage = 6;
    small_message(all_players(), "P1 T5: a freed text slot in the same tick");
    t0 = text_count();
    make_texts(128);
    wait(0.016);
    a = last_text_id();
    destroy_hud_text(held);
    create_hud_text(visible_to: null, header: "", location: HudLocation::Right, sort_order: 60, reevaluation: HudReevaluation::None);
    t5_kind = lti_kind(a);
    wait(0.25);
    t5_count = text_count() - t0;
""" + top("P1 textcap") + """
    report(1, 1, "T0 refused effect: LCE Null", t0_kind == 1,
        format!("kind {} (1)   0 same id, 1 Null, 2 new id; repeats E3c", t0_kind));
    report(2, 2, "T1 128 HUD texts fill the pool", t1_fill == 128 && t1_count == 128,
        format!("Text Count {} after 128, {} after one more (128, 128)", t1_fill, t1_count));
    info(3, "T1 HUD text at the cap (C11)", format!("Last Text ID kind {}: {}   0 kept the previous id (L1), 1 Null, 2 new id",
        t1_kind, """ + kind_word("t1_kind") + """));
    info(4, "T2 other texts at the cap (C11)", format!("in-world {}, bar {}, in-world bar {}   each 0 keep, 1 Null, 2 new (bars 2: C3 no)",
        t2_world, t2_bar, t2_wbar));
    info(5, "T3 destroy LTI after a refusal", format!("Text Count {}: {}   127 under C11 keep, 128 under null", t3_count,
        if t3_count == 127 { "the hazard is live (another text went)" } else if t3_count == 128 { "nothing removed" } else { "neither" }));
    report(6, 4, "T4 one text for all counts 1", t4_one == 1, format!("Text Count +{} (1); repeats E1b", t4_one));
    info(7, "T4 bars against the 128 (C3)", format!("new ids HUD {}, bars {}, in-world {}; Text Count {}: {}",
        t4_hud, t4_bar, t4_world, t4_count,
        if t4_bar == 28 && t4_count == 128 { "bars share (100 28 0, 128)" } else if t4_bar == 100 { "bars do not share (100 100 28, 228)" } else { "neither" }));
    info(8, "T5 freed text slot, same tick", format!("kind {}, Text Count {}: C9 {}   yes: 2 and 128; no: 0 or 1 and 127", t5_kind, t5_count,
        if t5_kind == 2 && t5_count == 128 { "yes" } else if t5_count == 127 { "no" } else { "neither" }));
    stage = 99;
}
"""

# ---------------------------------------------------------------- P2 ids

P2 = SETTINGS.format(desc="OverRust library facts P2: are entity and text ids reused? Stand still; the report appears about 40 seconds after you spawn.") + """
//! P2 `ids` (C13: is a stored id ever reused for another entity?).
//! Generated by verify/lib/pastes/gen.py; expected readings in EXPECTED.tsv.
""" + COMMON + """
global a = null;
global b = null;
global c = null;
global d = null;
global i0_ab: Number = 0;
global i0_aa: Number = 0;
global i1_ca: Number = 0;
global i1_dc: Number = 0;
global i1_da: Number = 0;
global i1_text: String = "";
global live: [Any] = [];
global dead: [Any] = [];
global reuse: Number = 0;
global cycles: Number = 0;
global i2_reuse: Number = 0;
global i3_reuse: Number = 0;
global i3_count: Number = 0;
global i4_ca: Number = 0;
global i4_dc: Number = 0;
global i4_da: Number = 0;
global i4_reuse: Number = 0;
global x = null;

#[allow(W0605, W0606, W0607, W0651)]
rule "P2 ids" {
""" + START + """
    // I0 (control): two live effects are different, one equals itself.
    stage = 1;
    small_message(all_players(), "P2 I0, I1: effect ids");
    create_effect(visible_to: null, type: Effect::Sphere, color: Color::Red, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);
    a = last_created_entity();
    create_effect(visible_to: null, type: Effect::Sphere, color: Color::Red, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);
    b = last_created_entity();
    i0_ab = if a == b { 1 } else { 0 };
    i0_aa = if a == a { 1 } else { 0 };
    wait(0.016);
    // I1: destroy a, create c in the same tick; next tick destroy c, create d.
    destroy_effect(a);
    create_effect(visible_to: null, type: Effect::Sphere, color: Color::Red, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);
    c = last_created_entity();
    wait(0.016);
    destroy_effect(c);
    create_effect(visible_to: null, type: Effect::Sphere, color: Color::Red, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);
    d = last_created_entity();
    i1_ca = if c == a { 1 } else { 0 };
    i1_dc = if d == c { 1 } else { 0 };
    i1_da = if d == a { 1 } else { 0 };
    i1_text = format!("{} {} {} {}", a, b, c, d);
    clear_all();

    // I2: 300 cycles of create + destroy, at most 8 live; is a new id ever a dead one?
    stage = 2;
    small_message(all_players(), "P2 I2: 300 effect cycles");
    live = [];
    dead = [];
    reuse = 0;
    cycles = 0;
    while cycles < 300 {
        create_effect(visible_to: null, type: Effect::Sphere, color: Color::Red, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);
        x = last_created_entity();
        if dead.contains(x) {
            reuse += 1;
        }
        live.push(x);
        if live.len() >= 8 {
            destroy_effect(live[0]);
            dead.push(live[0]);
            live.remove_at(0);
        }
        cycles += 1;
        if cycles % 4 == 0 {
            wait(0.016);
        }
    }
    i2_reuse = reuse;
    clear_all();

    // I3: at the entity cap, 40 cycles of destroy one + create one.
    stage = 3;
    small_message(all_players(), "P2 I3: 40 cycles at the entity cap");
    live = [];
    dead = [];
    reuse = 0;
    cycles = 0;
    while cycles < 128 {
        create_effect(visible_to: null, type: Effect::Sphere, color: Color::Red, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);
        live.push(last_created_entity());
        cycles += 1;
        if cycles % 8 == 0 {
            wait(0.016);
        }
    }
    wait(0.25);
    cycles = 0;
    while cycles < 40 {
        destroy_effect(live[0]);
        dead.push(live[0]);
        live.remove_at(0);
        create_effect(visible_to: null, type: Effect::Sphere, color: Color::Red, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);
        x = last_created_entity();
        if dead.contains(x) {
            reuse += 1;
        }
        live.push(x);
        cycles += 1;
        if cycles % 4 == 0 {
            wait(0.016);
        }
    }
    i3_reuse = reuse;
    wait(0.25);
    i3_count = entity_count();
    clear_all();

    // I4: I1 and I2 for HUD texts.
    stage = 4;
    small_message(all_players(), "P2 I4: HUD text ids");
    create_hud_text(visible_to: null, header: "", location: HudLocation::Right, sort_order: 60, reevaluation: HudReevaluation::None);
    a = last_text_id();
    wait(0.016);
    destroy_hud_text(a);
    create_hud_text(visible_to: null, header: "", location: HudLocation::Right, sort_order: 60, reevaluation: HudReevaluation::None);
    c = last_text_id();
    wait(0.016);
    destroy_hud_text(c);
    create_hud_text(visible_to: null, header: "", location: HudLocation::Right, sort_order: 60, reevaluation: HudReevaluation::None);
    d = last_text_id();
    i4_ca = if c == a { 1 } else { 0 };
    i4_dc = if d == c { 1 } else { 0 };
    i4_da = if d == a { 1 } else { 0 };
    clear_all();
    live = [];
    dead = [];
    reuse = 0;
    cycles = 0;
    while cycles < 300 {
        create_hud_text(visible_to: null, header: "", location: HudLocation::Right, sort_order: 60, reevaluation: HudReevaluation::None);
        x = last_text_id();
        if dead.contains(x) {
            reuse += 1;
        }
        live.push(x);
        if live.len() >= 8 {
            destroy_hud_text(live[0]);
            dead.push(live[0]);
            live.remove_at(0);
        }
        cycles += 1;
        if cycles % 4 == 0 {
            wait(0.016);
        }
    }
    i4_reuse = reuse;
    live = [];
    dead = [];
""" + top("P2 ids") + """
    report(1, 1, "I0 effect ids compare as expected", i0_ab == 0 && i0_aa == 1,
        format!("a == b {}, a == a {} (0, 1)", i0_ab, i0_aa));
    info(2, "I1 ids after a destroy (C13)", format!("c == a {}, d == c {}, d == a {}: {}   ids {}", i1_ca, i1_dc, i1_da,
        if i1_ca + i1_dc + i1_da == 0 { "no reuse here" } else { "REUSED" }, i1_text));
    info(3, "I2 300 effect cycles (C13)", format!("new ids equal to a dead one: {}: {}   0 if ids are never reused", i2_reuse,
        if i2_reuse == 0 { "no reuse seen (bounded)" } else { "REUSED" }));
    report(4, 2, "I3 the pool stays at 128", i3_count == 128, format!("Entity Count {} (128) through 40 cycles", i3_count));
    info(5, "I3 40 cycles at the cap (C13)", format!("new ids equal to a dead one: {}: {}", i3_reuse,
        if i3_reuse == 0 { "no reuse seen (bounded)" } else { "REUSED" }));
    info(6, "I4 HUD text ids (C13)", format!("c == a {}, d == c {}, d == a {}; 300 cycles reused {}: {}", i4_ca, i4_dc, i4_da, i4_reuse,
        if i4_ca + i4_dc + i4_da + i4_reuse == 0 { "no reuse seen (bounded)" } else { "REUSED" }));
    stage = 99;
}
"""

# ---------------------------------------------------------------- P3 destroys

# The game refuses a literal Null in the four text destroys at import (runs 5
# and 26 of 2026-12-13), so they take `nul`, set to Null just before the first.
# Destroy Effect and Destroy Icon accept the literal.
DESTROY_NULL = [
    ("destroy_effect(null);", "Destroy Effect"),
    ("destroy_icon(null);", "Destroy Icon"),
    ("destroy_hud_text(nul);", "Destroy HUD Text"),
    ("destroy_in_world_text(nul);", "Destroy In-World Text"),
    ("destroy_progress_bar_hud_text(nul);", "Destroy Progress Bar HUD Text"),
    ("destroy_progress_bar_in_world_text(nul);", "Destroy Progress Bar In-World Text"),
]


def _p3_null_steps() -> str:
    out = []
    for i, (call, name) in enumerate(DESTROY_NULL):
        out.append(f'    small_message(all_players(), "P3 D1: {name} of Null");')
        if call == "destroy_hud_text(nul);":
            out.append("    nul = null;")
        out.append(f"    {call}")
        out.append("    wait(0.25);")
        out.append(f"    d1_reached = {i + 1};")
    return "\n".join(out) + "\n"


P3 = SETTINGS.format(desc="OverRust library facts P3: destroying Null, dead ids and the wrong kind. Stand still; the report appears about 20 seconds after you spawn.") + """
//! P3 `destroys` (C17, C18, C20, C21, C22). Run after P2.
//! Generated by verify/lib/pastes/gen.py; expected readings in EXPECTED.tsv.
""" + COMMON + """
global fx = null;
global ic = null;
global bm = null;
global ht = null;
global wt = null;
global hb = null;
global wb = null;
global d0_delta: Number = 0;
global d0_exists: Number = 0;
global d1_reached: Number = 0;
global d1_e: Number = 0;
global d1_t: Number = 0;
global d1_final: Number = 0;
global d2_e: Number = 0;
global d2_t: Number = 0;
global d3_fx_icon: Number = 0;
global d3_icon_fx: Number = 0;
global d3_hud_world: Number = 0;
global d4_beam: Number = 0;
global d4_beam_exists: Number = 0;
global d4_icon: Number = 0;
global d4_icon_exists: Number = 0;
global d4_made: Number = 0;
global e1: Number = 0;
global nul = null;

#[subroutine(global)]
fn make_six() {
    create_effect(visible_to: null, type: Effect::Sphere, color: Color::Red, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);
    fx = last_created_entity();
    create_icon(visible_to: null, position: vector(0, 0, 0), icon: Icon::Flag, reevaluation: IconReevaluation::None);
    ic = last_created_entity();
    create_hud_text(visible_to: null, header: "", location: HudLocation::Right, sort_order: 60, reevaluation: HudReevaluation::None);
    ht = last_text_id();
    create_in_world_text(visible_to: null, header: "", position: vector(0, 0, 0));
    wt = last_text_id();
    create_progress_bar_hud_text(visible_to: null, value: 50, text: "");
    hb = last_text_id();
    create_progress_bar_in_world_text(visible_to: null, value: 50, text: "", position: vector(0, 0, 0));
    wb = last_text_id();
    wait(0.25);
}

#[allow(W0605, W0606, W0651)]
rule "P3 destroys" {
""" + START + """
    // D0 (control, repeats U14): a live effect destroyed: Entity Count -1; Entity Exists after.
    stage = 1;
    small_message(all_players(), "P3 D0: a live effect");
    create_effect(visible_to: null, type: Effect::Sphere, color: Color::Red, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);
    fx = last_created_entity();
    wait(0.25);
    e0 = entity_count();
    destroy_effect(fx);
    wait(0.25);
    d0_delta = entity_count() - e0;
    d0_exists = if entity_exists(fx) { 1 } else { 0 };
    clear_all();

    // D1: five entities and five texts live; destroy Null with each destroy action, one a tick.
    stage = 2;
    make_effects(5);
    fx = held;
    make_texts(5);
    e0 = entity_count();
    t0 = text_count();
""" + _p3_null_steps() + """    d1_e = entity_count() - e0;
    d1_t = text_count() - t0;
    destroy_effect(fx);
    wait(0.25);
    d1_final = entity_count() - e0;
    clear_all();

    // D2: destroy an already destroyed id of each kind.
    stage = 3;
    small_message(all_players(), "P3 D2: destroying dead ids");
    make_six();
    destroy_effect(fx);
    destroy_icon(ic);
    destroy_hud_text(ht);
    destroy_in_world_text(wt);
    destroy_progress_bar_hud_text(hb);
    destroy_progress_bar_in_world_text(wb);
    wait(0.25);
    make_effects(3);
    make_texts(3);
    e0 = entity_count();
    t0 = text_count();
    destroy_effect(fx);
    destroy_icon(ic);
    destroy_hud_text(ht);
    wait(0.016);
    destroy_in_world_text(wt);
    destroy_progress_bar_hud_text(hb);
    destroy_progress_bar_in_world_text(wb);
    wait(0.25);
    d2_e = entity_count() - e0;
    d2_t = text_count() - t0;
    clear_all();

    // D3: destroy actions of the wrong kind.
    stage = 4;
    small_message(all_players(), "P3 D3: the wrong destroy action");
    make_six();
    e0 = entity_count();
    t0 = text_count();
    destroy_effect(ic);
    wait(0.25);
    d3_fx_icon = entity_count() - e0;
    e0 = entity_count();
    destroy_icon(fx);
    wait(0.25);
    d3_icon_fx = entity_count() - e0;
    destroy_hud_text(wt);
    wait(0.25);
    d3_hud_world = text_count() - t0;
    clear_all();

    // D4: a beam destroyed with Destroy Effect; an icon with Destroy Icon.
    stage = 5;
    small_message(all_players(), "P3 D4: beams and icons");
    e1 = entity_count();
    create_beam_effect(visible_to: null, start_position: vector(0, 0, 0), end_position: vector(1, 0, 0), color: Color::Red, reevaluation: EffectReevaluation::None);
    bm = last_created_entity();
    create_icon(visible_to: null, position: vector(0, 0, 0), icon: Icon::Flag, reevaluation: IconReevaluation::None);
    ic = last_created_entity();
    wait(0.25);
    d4_made = entity_count() - e1;
    e0 = entity_count();
    destroy_effect(bm);
    wait(0.25);
    d4_beam = entity_count() - e0;
    d4_beam_exists = if entity_exists(bm) { 1 } else { 0 };
    e0 = entity_count();
    destroy_icon(ic);
    wait(0.25);
    d4_icon = entity_count() - e0;
    d4_icon_exists = if entity_exists(ic) { 1 } else { 0 };
""" + top("P3 destroys") + """
    report(1, 1, "D0 destroy an effect: count -1", d0_delta == -1, format!("{} (-1)", d0_delta));
    info(2, "D0 Exists, destroyed effect", format!("{}: C17 {}   U14 (2026-12-09) read True", d0_exists,
        if d0_exists == 1 { "True, as U14" } else { "False: U14 not repeated" }));
    report(3, 2, "D1 all six Null destroys ran", d1_reached == 6, format!("reached {} of 6", d1_reached));
    info(4, "D1 destroy of Null (C20)", format!("Entity Count {}, Text Count {}: {}   0, 0 if harmless", d1_e, d1_t,
        if d1_e == 0 && d1_t == 0 { "noop" } else { "REMOVED SOMETHING" }));
    report(5, 4, "D1 a live destroy works after", d1_final == -1, format!("{} (-1)", d1_final));
    info(6, "D2 destroy of dead ids (C20)", format!("Entity Count {}, Text Count {}: {}   0, 0 if harmless", d2_e, d2_t,
        if d2_e == 0 && d2_t == 0 { "noop" } else { "REMOVED SOMETHING (id reuse? see P2)" }));
    info(7, "D3 wrong destroy action (C21)", format!("Effect(icon) {}, Icon(effect) {}, HUD(in-world) {}: {}",
        d3_fx_icon, d3_icon_fx, d3_hud_world,
        if d3_fx_icon == 0 && d3_icon_fx == 0 && d3_hud_world == 0 { "noop" } else if d3_fx_icon == -1 && d3_icon_fx == -1 && d3_hud_world == -1 { "destroys" } else { "mixed" }));
    report(8, 8, "D4 the beam and icon were made", d4_made == 2, format!("Entity Count +{} (2)", d4_made));
    info(9, "D4 Destroy Effect, a beam", format!("{}, Exists {}: {}", d4_beam, d4_beam_exists,
        if d4_made != 2 { "not decided: the beam and icon were not both made" }
        else if d4_beam == -1 { if d4_beam_exists == 1 { "C22 removes beams; C18 beam True" } else { "C22 removes beams; C18 beam False" } }
        else { "C22: DOES NOT remove beams" }));
    info(10, "D4 Destroy Icon, an icon (C18)", format!("{}, Exists {}: {}", d4_icon, d4_icon_exists,
        if d4_made != 2 { "not decided: the beam and icon were not both made" }
        else if d4_icon_exists == 1 { "C18 icon True" } else { "C18 icon False" }));
    stage = 99;
}
"""

# ---------------------------------------------------------------- P4 leave

P4 = SETTINGS.format(desc="OverRust library facts P4: what a leaving bot takes with it. Stand still; the report appears about 40 seconds after you spawn.") + """
//! P4 `leave` (C28-C30, C32, C33, design finding 4). Seven bots, one at a
//! time, each destroyed in its own stage with a 1.5 s settle; every reading
//! is a count delta, none relies on Entity Exists of an effect.
//! Generated by verify/lib/pastes/gen.py; expected readings in EXPECTED.tsv.
""" + COMMON + """
player tag: Number = 0;
player h = null;
global want: Number = 0;
global bot = null;
global g = null;
global g2 = null;
global own_icon = null;
global v0_e: Number = 0;
global v0_t: Number = 0;
global v0_ctl: Number = 0;
global v1_e: Number = 0;
global v2_e: Number = 0;
global v2_exists: Number = 0;
global v3_e: Number = 0;
global v4_t: Number = 0;
global v5_e: Number = 0;
global v6_on: Bool = false;
global v6_ran: Number = 0;
global v6_tag: Number = -1;
global v6_exists: Number = -1;
global v6_eq: Number = -1;
global v6_delta: Number = 99;
global ok_join: Number = 0;
global got_e: Number = 0;
global got_t: Number = 0;
global pre_e: Number = 0;
global pre_t: Number = 0;
global v1_made: Number = 0;
global v2_made: Number = 0;
global v3_made: Number = 0;
global v4_made: Number = 0;
global v5_made: Number = 0;
global v6_made: Number = 0;

// The bot's own rule makes what `want` asks for, once.
#[allow(W0605)]
rule "P4 bot's own" on each_player(team: All, player: All) when is_dummy_bot(event_player()) && want != 0 {
    if want == 1 {
        create_effect(visible_to: all_players(), type: Effect::Ring, color: Color::Yellow, position: vector(0, 0, 0), radius: 1.5, reevaluation: EffectReevaluation::None);
    } else if want == 2 {
        create_icon(visible_to: all_players(), position: vector(0, 2, 0), icon: Icon::Skull, reevaluation: IconReevaluation::None);
        own_icon = last_created_entity();
    } else if want == 3 {
        create_beam_effect(visible_to: all_players(), start_position: vector(0, 0, 0), end_position: vector(1, 0, 0), color: Color::Red, reevaluation: EffectReevaluation::None);
    } else if want == 4 {
        create_in_world_text(visible_to: null, header: "", position: vector(0, 0, 0));
        create_progress_bar_hud_text(visible_to: null, value: 50, text: "");
    }
    want = 0;
}

// V6: what a `left` rule can read and destroy through the leaver.
rule "P4 V6 left" on left(team: All, player: All) when v6_on {
    v6_on = false;
    v6_ran += 1;
    v6_tag = event_player().tag;
    v6_exists = if entity_exists(event_player()) { 1 } else { 0 };
    v6_eq = if event_player() == bot { 1 } else { 0 };
    e0 = entity_count();
    destroy_effect(event_player().h);
    v6_delta = entity_count() - e0;
}

#[subroutine(global)]
fn join_bot() {
    create_dummy_bot(Hero::Ana, bot_team, 5, position_of(host) + vector(4, 0, 0), vector(0, 0, 1));
    wait(1.5);
    bot = players_in_slot(5, bot_team);
    if bot != null {
        ok_join += 1;
    }
}

#[subroutine(global)]
fn own_and_settle(what: Number) {
    pre_e = entity_count();
    pre_t = text_count();
    want = what;
    wait(0.5);
    got_e = entity_count() - pre_e;
    got_t = text_count() - pre_t;
}

#[subroutine(global)]
fn leave_bot() {
    wait(0.25);
    e0 = entity_count();
    t0 = text_count();
    destroy_dummy_bot(bot_team, 5);
    wait(1.5);
}

#[allow(W0605, W0606)]
rule "P4 leave" {
""" + START + """
    // V0 (control): a bot that made nothing; and a global effect destroyed through a global.
    stage = 1;
    small_message(all_players(), "P4 V0: a bot that made nothing");
    join_bot();
    leave_bot();
    v0_e = entity_count() - e0;
    v0_t = text_count() - t0;
    create_effect(visible_to: all_players(), type: Effect::Sphere, color: Color::Blue, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);
    g = last_created_entity();
    wait(0.25);
    e0 = entity_count();
    destroy_effect(g);
    wait(0.25);
    v0_ctl = entity_count() - e0;

    // V1: the bot's own rule makes one effect.
    stage = 2;
    small_message(all_players(), "P4 V1: the bot's own effect");
    join_bot();
    own_and_settle(1);
    v1_made = got_e;
    leave_bot();
    v1_e = entity_count() - e0;
    clear_all();

    // V2: the bot's own rule makes one icon.
    stage = 3;
    small_message(all_players(), "P4 V2: the bot's own icon");
    join_bot();
    own_and_settle(2);
    v2_made = got_e;
    leave_bot();
    v2_e = entity_count() - e0;
    v2_exists = if entity_exists(own_icon) { 1 } else { 0 };
    clear_all();

    // V3: the bot's own rule makes one beam.
    stage = 4;
    small_message(all_players(), "P4 V3: the bot's own beam");
    join_bot();
    own_and_settle(3);
    v3_made = got_e;
    leave_bot();
    v3_e = entity_count() - e0;
    clear_all();

    // V4: the bot's own rule makes an in-world text and a progress bar HUD text.
    stage = 5;
    small_message(all_players(), "P4 V4: the bot's own in-world text and bar");
    join_bot();
    own_and_settle(4);
    v4_made = got_t;
    leave_bot();
    v4_t = text_count() - t0;
    clear_all();

    // V5: a global rule makes an effect and an icon visible only to the bot.
    stage = 6;
    small_message(all_players(), "P4 V5: global entities only the bot sees");
    join_bot();
    pre_e = entity_count();
    create_effect(visible_to: bot, type: Effect::Sphere, color: Color::Blue, position: vector(0, 0, 6), radius: 1, reevaluation: EffectReevaluation::None);
    create_icon(visible_to: bot, position: vector(0, 2, 6), icon: Icon::Flag, reevaluation: IconReevaluation::None);
    wait(0.25);
    v5_made = entity_count() - pre_e;
    leave_bot();
    v5_e = entity_count() - e0;
    clear_all();

    // V6: tag = 42 and h = a global effect visible to all in its player variables.
    stage = 7;
    small_message(all_players(), "P4 V6: a left rule reads the leaver");
    join_bot();
    pre_e = entity_count();
    create_effect(visible_to: all_players(), type: Effect::Sphere, color: Color::Green, position: vector(0, 0, 8), radius: 1, reevaluation: EffectReevaluation::None);
    g2 = last_created_entity();
    bot.h = g2;
    bot.tag = 42;
    wait(0.25);
    v6_made = entity_count() - pre_e;
    v6_on = true;
    leave_bot();
""" + top("P4 leave") + """
    report(1, 1, "V0 every bot joined (7 of 7)", ok_join == 7, format!("{} of 7", ok_join));
    report(2, 2, "V0 an empty bot leaves counts", v0_e == 0 && v0_t == 0, format!("entities {}, texts {} (0, 0)", v0_e, v0_t));
    report(3, 4, "V0 global effect destroy: -1", v0_ctl == -1, format!("{} (-1)", v0_ctl));
    report(4, 8, "V1-V3 the bot made its entity", v1_made == 1 && v2_made == 1 && v3_made == 1,
        format!("effect +{}, icon +{}, beam +{} (1 each)", v1_made, v2_made, v3_made));
    report(5, 16, "V4 the bot made its two texts", v4_made == 2, format!("Text Count +{} (2)", v4_made));
    report(6, 32, "V5, V6 global entities made", v5_made == 2 && v6_made == 1, format!("V5 +{} (2), V6 +{} (1)", v5_made, v6_made));
    info(7, "V1 own effect on leave (C28)", format!("entities {}: {}   -1 goes, 0 stays", v1_e,
        if v1_made != 1 { "not decided: the effect was not made" }
        else if v1_e == -1 { "finding 4 (a): own effect goes" } else if v1_e == 0 { "finding 4 (b): own effect stays" } else { "neither" }));
    info(8, "V2 own icon on leave (C28)", format!("entities {}, Exists {}: {}   Exists 0 repeats E5d (C19)", v2_e, v2_exists,
        if v2_made != 1 { "not decided: the icon was not made" } else if v2_e == -1 { "goes" } else if v2_e == 0 { "stays" } else { "neither" }));
    info(9, "V3 own beam on leave (C30)", format!("entities {}: {}   -1 goes, 0 stays", v3_e,
        if v3_made != 1 { "not decided: the beam was not made" } else if v3_e == -1 { "goes" } else if v3_e == 0 { "stays" } else { "neither" }));
    info(10, "V4 own texts on leave (C30)", format!("texts {}: {}   -2 both go, 0 both stay", v4_t,
        if v4_made != 2 { "not decided: the texts were not made" } else if v4_t == -2 { "both go" } else if v4_t == 0 { "both stay" } else { "one goes" }));
    info(11, "V5 bot-only global ents (C29)", format!("entities {}: {}   finding 4 (a): the effect stays", v5_e,
        if v5_made != 2 { "not decided: they were not made" } else if v5_e == 0 { "both stay" } else if v5_e == -2 { "both go" } else { "one goes" }));
    info(12, "V6 left rule reads (C32, C33)", if v6_ran == 0 { "rule did not run: nothing decided" } else {
        format!("tag {}, exists {}, == stored {}: C32 {}; C33 exists {}", v6_tag, v6_exists, v6_eq,
            if v6_tag == 42 { "reads the leaver" } else { "cannot read" }, if v6_exists == 1 { "True" } else { "False" }) });
    info(13, "V6 destroy leaver's handle", if v6_ran == 0 { "rule did not run: nothing decided" }
        else if v6_made != 1 { "not decided: the effect was not made" }
        else { format!("entities {}: C32 {}   -1 if the leaver's handle can be destroyed", v6_delta,
            if v6_delta == -1 { "yes" } else { "no" }) });
    stage = 99;
}
"""

P6 = p6.source(SETTINGS, COMMON, START, top)

PASTES = {"p1-textcap": P1, "p2-ids": P2, "p3-destroys": P3, "p4-leave": P4, "p6-leave-texts": P6}

P5 = p5.source(SETTINGS, COMMON, START, top)
P7 = p7.source(SETTINGS, COMMON, START, top)
# Pastes that use std::entity. P5 is compiled with the fix round's build
# (its library and glue as of lib-ui-3 067ce5c); P7 with the first round's (435897f): its row D reads
# `Hud::adopt`, which the fix round removed.
LIB_PASTES = {"p5-entity": P5, "p7-entity-facts": P7}
LIB_SECONDS = {"p5-entity": 90, "p7-entity-facts": 150, "p5-entity@435897f": 90}
LIB_COMMIT = "435897f"
FIX_COMMIT = p5.FIX_COMMIT
FIX_PASTES = ("p5-entity",)
# P5 as it was for the first round: not on the sheet, an oracle of that
# round's mutants (diff/librun.py).
BEFORE_PASTES = {"p5-entity@435897f": p5.source_435897f(SETTINGS, COMMON, START, top),
                 "p5-ui@2344486": p5ui.source_2344486(SETTINGS, COMMON, START, top)}
# P5-ui uses std::ui (phase3/lib-ui): compiled with a lib-ui build.
UI_PASTES = {"p5-ui": p5ui.source(SETTINGS, COMMON, START, top)}
LIB_SECONDS["p5-ui"] = 90
LIB_SECONDS["p5-ui@2344486"] = 90
UI_COMMIT = p5ui.UI_COMMIT
ALL_PASTES = {**PASTES, **LIB_PASTES, **UI_PASTES}

# (paste, row, reading, contract row, parameter = value, expected reading)
EXPECTED = [
    ("p1-textcap", "T0", "LCE kind after a refused effect", "C10", "control", "1"),
    ("p1-textcap", "T1", "Text Count after 128 and after one more", "C2", "control", "128, 128"),
    ("p1-textcap", "T1", "LTI kind of a HUD text at the cap", "C11", "text_refused_lti = keep", "0"),
    ("p1-textcap", "T1", "LTI kind of a HUD text at the cap", "C11", "text_refused_lti = null", "1"),
    ("p1-textcap", "T2", "LTI kinds: in-world, bar, in-world bar", "C11/C3", "keep, bars share", "0, 0, 0"),
    ("p1-textcap", "T2", "LTI kinds: in-world, bar, in-world bar", "C11/C3", "null, bars share", "1, 1, 1"),
    ("p1-textcap", "T2", "LTI kinds: in-world, bar, in-world bar", "C3", "bars do not share", "x, 2, 2"),
    ("p1-textcap", "T3", "Text Count after destroying LTI after a refusal", "C11", "text_refused_lti = keep", "127"),
    ("p1-textcap", "T3", "Text Count after destroying LTI after a refusal", "C11/C20", "null and destroy_null = noop", "128"),
    ("p1-textcap", "T4", "one text visible to all", "C5", "control", "+1"),
    ("p1-textcap", "T4", "new ids HUD, bars, in-world; Text Count", "C3", "bars_share_text_cap = yes", "100, 28, 0; 128"),
    ("p1-textcap", "T4", "new ids HUD, bars, in-world; Text Count", "C3", "bars_share_text_cap = no", "100, 100, 28; 228"),
    ("p1-textcap", "T5", "kind and Text Count, destroy+create at the cap", "C9", "text_slot_same_tick = yes", "2; 128"),
    ("p1-textcap", "T5", "kind and Text Count, destroy+create at the cap", "C9", "text_slot_same_tick = no", "0 or 1; 127"),
    ("p2-ids", "I0", "a == b, a == a", "C14", "control", "0, 1"),
    ("p2-ids", "I1", "c == a, d == c, d == a", "C13", "id_reuse = never", "0, 0, 0"),
    ("p2-ids", "I1", "c == a, d == c, d == a", "C13", "id_reuse = possible", "any 1"),
    ("p2-ids", "I2", "reused ids in 300 effect cycles", "C13", "id_reuse = never", "0 (bounded evidence)"),
    ("p2-ids", "I2", "reused ids in 300 effect cycles", "C13", "id_reuse = possible", "> 0"),
    ("p2-ids", "I3", "Entity Count through 40 cycles at the cap", "C1/C8", "control", "128"),
    ("p2-ids", "I3", "reused ids in 40 cycles at the cap", "C13", "id_reuse = never", "0 (bounded evidence)"),
    ("p2-ids", "I4", "text comparisons and reuse", "C13", "id_reuse = never (texts)", "0, 0, 0; 0"),
    ("p3-destroys", "D0", "Entity Count change", "C7", "control", "-1"),
    ("p3-destroys", "D0", "Entity Exists after Destroy Effect", "C17", "measured (U14)", "1"),
    ("p3-destroys", "D1", "stage reached; a live destroy afterwards", "C20", "control", "6; -1"),
    ("p3-destroys", "D1", "count changes after six destroys of Null", "C20", "destroy_null = noop", "0, 0"),
    ("p3-destroys", "D1", "count changes after six destroys of Null", "C20", "destroy_null = fault", "stage stops below 6 / server closes"),
    ("p3-destroys", "D2", "count changes after destroying dead ids", "C20", "destroy_dead = noop (with id_reuse = never)", "0, 0"),
    ("p3-destroys", "D3", "Destroy Effect(icon), Destroy Icon(effect), Destroy HUD Text(in-world)", "C21", "destroy_wrong_kind = noop", "0, 0, 0"),
    ("p3-destroys", "D3", "Destroy Effect(icon), Destroy Icon(effect), Destroy HUD Text(in-world)", "C21", "destroy_wrong_kind = destroys", "-1, -1, -1"),
    ("p3-destroys", "D4", "entities made before the destroys", "C1", "control", "2"),
    ("p3-destroys", "D4", "Destroy Effect of a beam", "C22", "destroy_effect_removes_beam = yes", "-1"),
    ("p3-destroys", "D4", "Entity Exists of the destroyed beam", "C18", "exists_after_destroy.beam = yes / no", "1 / 0"),
    ("p3-destroys", "D4", "Entity Exists of the destroyed icon", "C18", "exists_after_destroy.icon = yes / no", "1 / 0"),
    ("p4-leave", "V0", "bots joined; counts; control destroy", "T8/C24", "control", "7; 0, 0; -1"),
    ("p4-leave", "V1-V3", "entities the bot's own rule made", "C16", "control", "1, 1, 1"),
    ("p4-leave", "V4", "texts the bot's own rule made", "C16", "control", "2"),
    ("p4-leave", "V5, V6", "global entities made", "C1", "control", "2; 1"),
    ("p4-leave", "V1", "entity change when the bot with its own effect leaves", "C28", "leave_removes_own.effect = yes (finding 4 a)", "-1"),
    ("p4-leave", "V1", "entity change when the bot with its own effect leaves", "C28", "leave_removes_own.effect = no (finding 4 b)", "0"),
    ("p4-leave", "V2", "entity change; Entity Exists of the icon", "C28/C19", "leave_removes_own.icon = yes; exists_after_leave.icon = no", "-1; 0"),
    ("p4-leave", "V3", "entity change, own beam", "C30", "leave_removes_own.beam = yes / no", "-1 / 0"),
    ("p4-leave", "V4", "text change, own in-world text and bar", "C30", "leave_removes_own.world, .hud_bar = yes / no", "-2 / 0 (-1: one of them)"),
    ("p4-leave", "V5", "entity change, global effect and icon only the bot saw", "C29", "viewer_only.effect = no, .icon = no / yes", "0 / -1"),
    ("p4-leave", "V5", "entity change, global effect and icon only the bot saw", "C29", "viewer_only.effect = yes (finding 4 b)", "-1 or -2"),
    ("p4-leave", "V6", "left rule: tag, exists, == stored", "C32/C33", "left_rule_reads_leaver = yes / no", "42 / 0"),
    ("p4-leave", "V6", "left rule: tag, exists, == stored", "C33", "leaver_exists_in_left_tick, leaver_equals_stored = yes / no", "1 / 0 each"),
    ("p4-leave", "V6", "entity change of Destroy Effect(Event Player.h)", "C32", "left_rule_reads_leaver = yes / no", "-1 / 0"),
    *p6.EXPECTED,
    *p5.EXPECTED,
    *p7.EXPECTED,
    *p5ui.EXPECTED,
]


# The globals each EXPECTED row reads, by (paste, row, reading).
READS = {
    ("p1-textcap", "T0"): "{t0_kind}",
    ("p1-textcap", "T1", "Text Count after 128 and after one more"): "{t1_fill}, {t1_count}",
    ("p1-textcap", "T1"): "{t1_kind}",
    ("p1-textcap", "T2"): "{t2_world}, {t2_bar}, {t2_wbar}",
    ("p1-textcap", "T3"): "{t3_count}",
    ("p1-textcap", "T4", "one text visible to all"): "+{t4_one}",
    ("p1-textcap", "T4"): "{t4_hud}, {t4_bar}, {t4_world}; {t4_count}",
    ("p1-textcap", "T5"): "{t5_kind}; {t5_count}",
    ("p2-ids", "I0"): "{i0_ab}, {i0_aa}",
    ("p2-ids", "I1"): "{i1_ca}, {i1_dc}, {i1_da}",
    ("p2-ids", "I2"): "{i2_reuse}",
    ("p2-ids", "I3", "Entity Count through 40 cycles at the cap"): "{i3_count}",
    ("p2-ids", "I3"): "{i3_reuse}",
    ("p2-ids", "I4"): "{i4_ca}, {i4_dc}, {i4_da}; {i4_reuse}",
    ("p3-destroys", "D0", "Entity Count change"): "{d0_delta}",
    ("p3-destroys", "D0"): "{d0_exists}",
    ("p3-destroys", "D1", "stage reached; a live destroy afterwards"): "{d1_reached}; {d1_final}",
    ("p3-destroys", "D1"): "{d1_e}, {d1_t}",
    ("p3-destroys", "D2"): "{d2_e}, {d2_t}",
    ("p3-destroys", "D3"): "{d3_fx_icon}, {d3_icon_fx}, {d3_hud_world}",
    ("p3-destroys", "D4", "entities made before the destroys"): "{d4_made}",
    ("p3-destroys", "D4", "Destroy Effect of a beam"): "{d4_beam}",
    ("p3-destroys", "D4", "Entity Exists of the destroyed beam"): "{d4_beam_exists}",
    ("p3-destroys", "D4", "Entity Exists of the destroyed icon"): "{d4_icon_exists}",
    ("p4-leave", "V0"): "{ok_join}; {v0_e}, {v0_t}; {v0_ctl}",
    ("p4-leave", "V1-V3"): "{v1_made}, {v2_made}, {v3_made}",
    ("p4-leave", "V4", "texts the bot's own rule made"): "{v4_made}",
    ("p4-leave", "V5, V6"): "{v5_made}; {v6_made}",
    ("p4-leave", "V1"): "{v1_e}",
    ("p4-leave", "V2"): "{v2_e}; {v2_exists}",
    ("p4-leave", "V3"): "{v3_e}",
    ("p4-leave", "V4"): "{v4_t}",
    ("p4-leave", "V5"): "{v5_e}",
    ("p4-leave", "V6", "entity change of Destroy Effect(Event Player.h)"): "{v6_delta} (rule ran {v6_ran})",
    ("p4-leave", "V6"): "{v6_tag}, {v6_exists}, {v6_eq} (rule ran {v6_ran})",
    **p6.READS,
    **p5.READS,
    **p7.READS,
    **p5ui.READS,
}


def reads_for(paste: str, row: str, reading: str) -> str:
    return READS.get((paste, row, reading)) or READS[(paste, row)]


def _num(v):
    return int(v) if isinstance(v, float) and v.is_integer() else v


def simulate(binary, path: Path, seconds: int = 90) -> dict:
    """The paste's globals after `overrust simulate` (a smoke run, not evidence)."""
    r = subprocess.run([str(binary), "simulate", str(path), "--json", "-q", "--seconds", str(seconds), "--scenario", "bots"],
                       capture_output=True, text=True)
    if r.returncode != 0:
        raise RuntimeError(f"simulate {path.name}: {r.stderr.strip()}")
    return {g["name"]: _num(g["value"]) for g in json.loads(r.stdout)["globals"]}


def simulate_controls(name: str, binary) -> bool:
    """Whether paste `name`'s control rows all pass in the simulator on `binary`
    (an oracle for diff/librun.py's library mutants)."""
    src = {**ALL_PASTES, **BEFORE_PASTES}[name]
    with tempfile.TemporaryDirectory(prefix="paste-") as d:
        p = Path(d) / f"{name.replace('@', '-')}.ovr"
        p.write_bytes(src.encode("utf-8"))
        try:
            g = simulate(binary, p, LIB_SECONDS.get(name, 90))
        except RuntimeError:
            return False
    return g.get("stage") == 99 and g.get("failed") == 0


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def with_game(lines: list[str]) -> list[str]:
    """EXPECTED.tsv's lines with the game's reading as their eighth column."""
    out = ["\t".join(lines[0].split("\t")[:7] + [COLUMN])]
    for line in lines[1:]:
        cells = line.split("\t")[:7]
        out.append("\t".join(cells + [game_for(*cells[:3])]))
    return out


def write_lines(path: Path, lines: list[str]) -> None:
    path.write_bytes(("\n".join(lines) + "\n").encode("utf-8"))


def regenerate_one(name: str, binary) -> int:
    """Rewrite one P1-P4/P6 paste and its MANIFEST lines, keeping every other
    byte. The build must be the one MANIFEST's first line names."""
    manifest = (HERE / "MANIFEST.tsv").read_text(encoding="utf-8").splitlines()
    if identify(binary)["sha256"] not in manifest[0]:
        sys.stderr.write(f"{binary} is not the build of MANIFEST.tsv's first line\n")
        return 1
    files = [HERE / f"{name}.ovr", HERE / f"{name}.ow"]
    files[0].write_bytes(PASTES[name].encode("utf-8"))
    r = subprocess.run([str(binary), "compile", str(files[0]), "-o", str(files[1])], capture_output=True, text=True)
    if r.returncode != 0:
        sys.stderr.write(r.stderr)
        return 1
    g = simulate(binary, files[0])
    if g.get("stage") != 99 or g.get("failed") != 0:
        sys.stderr.write(f"{name}: simulator run stage {g.get('stage')}, {g.get('failed')} control rows failed\n")
        return 1
    new = {f.name: f"{f.name}\t{f.stat().st_size}\t{sha(f)}" for f in files}
    write_lines(HERE / "MANIFEST.tsv", [new.get(line.split("\t")[0], line) for line in manifest])
    expected = (HERE / "EXPECTED.tsv").read_text(encoding="utf-8").splitlines()
    write_lines(HERE / "EXPECTED.tsv", with_game(expected))
    print("\n".join(new.values()))
    return 0


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description="Write, compile and simulate the P1-P7 pastes.")
    ap.add_argument("--overrust", help="the overrust binary (else $OVERRUST)")
    ap.add_argument("--entity-overrust", help="a lib-entity 435897f build, for P7 (else $OVERRUST_ENTITY)")
    ap.add_argument("--entity-fix-overrust", help="a lib-ui-3 067ce5c build, for P5 (else $OVERRUST_ENTITY_FIX)")
    ap.add_argument("--ui-overrust", help="a lib-ui-3 067ce5c build, for P5-ui (else $OVERRUST_UI)")
    ap.add_argument("--only", choices=sorted(PASTES), help="rewrite this paste only, with the build MANIFEST.tsv names")
    a = ap.parse_args(argv)
    binary = find_binary(a.overrust)
    if a.only:
        return regenerate_one(a.only, binary)
    build = identify(binary)
    lib_binary = find_binary(a.entity_overrust or os.environ.get("OVERRUST_ENTITY"))
    lib_build = identify(lib_binary)
    fix_binary = find_binary(a.entity_fix_overrust or os.environ.get("OVERRUST_ENTITY_FIX"))
    fix_build = identify(fix_binary)
    ui_binary = find_binary(a.ui_overrust or os.environ.get("OVERRUST_UI"))
    ui_build = identify(ui_binary)
    files, sims = [], {}
    jobs = ([(n, s, binary, 90) for n, s in PASTES.items()]
            + [(n, s, fix_binary if n in FIX_PASTES else lib_binary, LIB_SECONDS[n]) for n, s in LIB_PASTES.items()]
            + [(n, s, ui_binary, LIB_SECONDS[n]) for n, s in UI_PASTES.items()])
    for name, src, binary, seconds in jobs:
        p = HERE / f"{name}.ovr"
        p.write_bytes(as_written(src).encode("utf-8"))
        files.append(p)
        out = HERE / f"{name}.ow"
        r = subprocess.run([str(binary), "compile", str(p), "-o", str(out)], capture_output=True, text=True)
        if r.returncode != 0:
            sys.stderr.write(r.stderr)
            return 1
        files.append(out)
        sims[name] = p5ui.flat(p7.flat(p5.flat(simulate(binary, p, seconds))))
        if sims[name].get("stage") != 99 or sims[name].get("failed") != 0:
            sys.stderr.write(f"{name}: simulator run stage {sims[name].get('stage')}, "
                             f"{sims[name].get('failed')} control rows failed\n")
            return 1
    stamp = (f"# built and simulated with overrust {build['git_describe']} "
             f"(sha256 {build['sha256']})")
    lib_stamp = (f"# p7-entity-facts: built and simulated with overrust lib-entity {LIB_COMMIT} "
                 f"(sha256 {lib_build['sha256']})")
    fix_stamp = (f"# p5-entity: built and simulated with overrust lib-ui-3 {FIX_COMMIT} "
                 f"(sha256 {fix_build['sha256']})")
    ui_stamp = f"# p5-ui: built and simulated with overrust lib-ui-3 {UI_COMMIT} (sha256 {ui_build['sha256']})"
    lines = [stamp, lib_stamp, fix_stamp, ui_stamp, "file\tbytes\tsha256"]
    for f in files:
        lines.append(f"{f.name}\t{f.stat().st_size}\t{sha(f)}")
    write_lines(HERE / "MANIFEST.tsv", lines)
    col = f"simulator {build['git_describe']} sha256:{build['sha256']}"
    exp = [f"paste\trow\treading\tcontract\tparameter\texpected\t{col}"]
    for row in EXPECTED:
        got = reads_for(row[0], row[1], row[2]).format(**sims[row[0]])
        if row[0] in FIX_PASTES:
            got = f"[lib-ui-3 {FIX_COMMIT} sha256:{fix_build['sha256'][:12]}] {got}"
        elif row[0] in LIB_PASTES:
            got = f"[lib-entity {LIB_COMMIT} sha256:{lib_build['sha256'][:12]}] {got}"
        if row[0] in UI_PASTES:
            got = f"[lib-ui-3 {UI_COMMIT} sha256:{ui_build['sha256'][:12]}] {got}"
        exp.append("\t".join(row + (got,)))
    write_lines(HERE / "EXPECTED.tsv", with_game(exp))
    print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main())
