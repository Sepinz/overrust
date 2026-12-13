"""In-game pastes P1-P4 for the `entity` and `ui` facts (design section 4).

    python -I verify/lib/pastes/gen.py [--overrust PATH]

Writes p1-textcap.ovr, p2-ids.ovr, p3-destroys.ovr and p4-leave.ovr, compiles
each to .ow with `overrust compile`, and writes:

* MANIFEST.tsv: file, bytes, sha256 (sources and pastes);
* EXPECTED.tsv: for every reading, what it shows under each value of the
  parameter it decides (so the sitting's reading decides the parameter).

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
import os
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

from diff.sim import find_binary  # noqa: E402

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
        create_hud_text(visible_to: all_players(), header: format!("PASS   {}", label), subheader: detail,
            location: HudLocation::Left, sort_order: row, header_color: Color::Green, subheader_color: Color::Gray,
            reevaluation: HudReevaluation::None);
        passed += 1;
    } else {
        create_hud_text(visible_to: all_players(), header: format!("FAIL   {}", label), subheader: detail,
            location: HudLocation::Left, sort_order: row, header_color: Color::Red, subheader_color: Color::Gray,
            reevaluation: HudReevaluation::None);
        failed += 1;
        fail_mask += bit;
    }
}

/// A parameter row: the reading and the hypothesis it matches.
fn info(row: Number, label: String, detail: String) {
    create_hud_text(visible_to: all_players(), header: format!("INFO   {}", label), subheader: detail,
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


def top(title: str) -> str:
    return f"""    stage = 90;
    clear_all();
    create_hud_text(visible_to: all_players(), header: format!("{title}   {{}} passed   {{}} failed", passed, failed),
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
""" + top("OverRust library facts P1 text cap") + """
    report(1, 1, "T0  a refused effect leaves Last Created Entity Null (repeats E3c)", t0_kind == 1,
        format!("kind {} (1)   0 same id, 1 Null, 2 new id", t0_kind));
    report(2, 2, "T1  128 HUD texts fill the text pool", t1_fill == 128 && t1_count == 128,
        format!("Text Count {} after 128, {} after one more (128, 128)", t1_fill, t1_count));
    info(3, format!("T1  HUD text at the cap: Last Text ID kind {}   C11: {}", t1_kind, """ + kind_word("t1_kind") + """),
        "0 kept the previous id (L1, 2.25.1), 1 Null, 2 a new id (the cap was not reached)");
    info(4, format!("T2  at the cap: in-world {}, bar {}, in-world bar {}", t2_world, t2_bar, t2_wbar),
        "each 0 keep, 1 Null, 2 new (a 2 for a bar: bars do not share the 128, C3 no)");
    info(5, format!("T3  destroy Last Text ID right after a refusal: Text Count {}   {}", t3_count,
        if t3_count == 127 { "the hazard is live (it removed another text)" } else if t3_count == 128 { "nothing removed" } else { "neither" }),
        "127 under C11 keep (the previous text goes), 128 under null (destroy of Null harmless)");
    report(6, 4, "T4  one text visible to everyone counts 1 (repeats E1b)", t4_one == 1, format!("Text Count +{} (1)", t4_one));
    info(7, format!("T4  new ids: HUD {}, bars {}, in-world {}   Text Count {}", t4_hud, t4_bar, t4_world, t4_count),
        format!("C3: {}   (100, 28, 0 and 128 if bars share the 128; 100, 100, 28 and 228 if bars have their own)",
            if t4_bar == 28 && t4_count == 128 { "bars share" } else if t4_bar == 100 { "bars do not share" } else { "neither" }));
    info(8, format!("T5  destroy one and create one at the cap, same tick: kind {}   Text Count {}", t5_kind, t5_count),
        format!("C9: {}   (2 and 128 if the slot is usable at once; 0 or 1 and 127 if not)",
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
""" + top("OverRust library facts P2 ids") + """
    report(1, 1, "I0  two live effects differ; an id equals itself", i0_ab == 0 && i0_aa == 1,
        format!("a == b {}, a == a {} (0, 1)", i0_ab, i0_aa));
    info(2, format!("I1  effects: c == a {}, d == c {}, d == a {}   C13: {}", i1_ca, i1_dc, i1_da,
        if i1_ca + i1_dc + i1_da == 0 { "no reuse here" } else { "REUSED" }), format!("ids a b c d: {}", i1_text));
    info(3, format!("I2  300 effect cycles: new ids equal to a dead one: {}   C13: {}", i2_reuse,
        if i2_reuse == 0 { "no reuse seen (bounded)" } else { "REUSED" }), "0 if ids are never reused; any other number: reuse");
    report(4, 2, "I3  the entity pool stays at 128 through 40 cycles", i3_count == 128, format!("Entity Count {} (128)", i3_count));
    info(5, format!("I3  at the cap, 40 cycles: new ids equal to a dead one: {}   C13: {}", i3_reuse,
        if i3_reuse == 0 { "no reuse seen (bounded)" } else { "REUSED" }), "0 if ids are never reused");
    info(6, format!("I4  HUD texts: c == a {}, d == c {}, d == a {}; 300 cycles reused {}", i4_ca, i4_dc, i4_da, i4_reuse),
        format!("C13 for texts: {}", if i4_ca + i4_dc + i4_da + i4_reuse == 0 { "no reuse seen (bounded)" } else { "REUSED" }));
    stage = 99;
}
"""

# ---------------------------------------------------------------- P3 destroys

DESTROY_NULL = [
    ("destroy_effect(null);", "Destroy Effect"),
    ("destroy_icon(null);", "Destroy Icon"),
    ("destroy_hud_text(null);", "Destroy HUD Text"),
    ("destroy_in_world_text(null);", "Destroy In-World Text"),
    ("destroy_progress_bar_hud_text(null);", "Destroy Progress Bar HUD Text"),
    ("destroy_progress_bar_in_world_text(null);", "Destroy Progress Bar In-World Text"),
]


def _p3_null_steps() -> str:
    out = []
    for i, (call, name) in enumerate(DESTROY_NULL):
        out.append(f'    small_message(all_players(), "P3 D1: {name} of Null");')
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
    create_beam_effect(visible_to: null, start_position: vector(0, 0, 0), end_position: vector(1, 0, 0), color: Color::Red, reevaluation: EffectReevaluation::None);
    bm = last_created_entity();
    create_icon(visible_to: null, position: vector(0, 0, 0), icon: Icon::Flag, reevaluation: IconReevaluation::None);
    ic = last_created_entity();
    wait(0.25);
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
""" + top("OverRust library facts P3 destroys") + """
    report(1, 1, "D0  destroying a live effect lowers Entity Count by 1", d0_delta == -1, format!("{} (-1)", d0_delta));
    info(2, format!("D0  Entity Exists of the destroyed effect: {}   C17: {}", d0_exists,
        if d0_exists == 1 { "True, as U14" } else { "False: U14 not repeated" }), "U14 (2026-12-09) read True");
    report(3, 2, "D1  every destroy of Null ran (stage reached 6)", d1_reached == 6, format!("reached {} of 6", d1_reached));
    info(4, format!("D1  destroy of Null: Entity Count {}, Text Count {}   C20 Null: {}", d1_e, d1_t,
        if d1_e == 0 && d1_t == 0 { "noop" } else { "REMOVED SOMETHING" }), "0, 0 if a destroy of Null is harmless");
    report(5, 4, "D1  a live destroy still works afterwards", d1_final == -1, format!("{} (-1)", d1_final));
    info(6, format!("D2  destroying dead ids: Entity Count {}, Text Count {}   C20 dead: {}", d2_e, d2_t,
        if d2_e == 0 && d2_t == 0 { "noop" } else { "REMOVED SOMETHING (id reuse? see P2)" }), "0, 0 if a destroy of a dead id is harmless");
    info(7, format!("D3  Destroy Effect(icon) {}, Destroy Icon(effect) {}, Destroy HUD Text(in-world) {}", d3_fx_icon, d3_icon_fx, d3_hud_world),
        format!("C21: {}   (0 each: noop; -1: the wrong action destroys)",
            if d3_fx_icon == 0 && d3_icon_fx == 0 && d3_hud_world == 0 { "noop" } else if d3_fx_icon == -1 && d3_icon_fx == -1 && d3_hud_world == -1 { "destroys" } else { "mixed" }));
    info(8, format!("D4  Destroy Effect of a beam: {}   Entity Exists {}", d4_beam, d4_beam_exists),
        format!("C22: {}   C18 beam: {}", if d4_beam == -1 { "removes beams" } else { "DOES NOT remove beams" }, if d4_beam_exists == 1 { "True" } else { "False" }));
    info(9, format!("D4  Destroy Icon of an icon: {}   Entity Exists {}", d4_icon, d4_icon_exists),
        format!("C18 icon: {}", if d4_icon_exists == 1 { "True" } else { "False" }));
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
    want = what;
    wait(0.5);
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
    leave_bot();
    v1_e = entity_count() - e0;
    clear_all();

    // V2: the bot's own rule makes one icon.
    stage = 3;
    small_message(all_players(), "P4 V2: the bot's own icon");
    join_bot();
    own_and_settle(2);
    leave_bot();
    v2_e = entity_count() - e0;
    v2_exists = if entity_exists(own_icon) { 1 } else { 0 };
    clear_all();

    // V3: the bot's own rule makes one beam.
    stage = 4;
    small_message(all_players(), "P4 V3: the bot's own beam");
    join_bot();
    own_and_settle(3);
    leave_bot();
    v3_e = entity_count() - e0;
    clear_all();

    // V4: the bot's own rule makes an in-world text and a progress bar HUD text.
    stage = 5;
    small_message(all_players(), "P4 V4: the bot's own in-world text and bar");
    join_bot();
    own_and_settle(4);
    leave_bot();
    v4_t = text_count() - t0;
    clear_all();

    // V5: a global rule makes an effect and an icon visible only to the bot.
    stage = 6;
    small_message(all_players(), "P4 V5: global entities only the bot sees");
    join_bot();
    create_effect(visible_to: bot, type: Effect::Sphere, color: Color::Blue, position: vector(0, 0, 6), radius: 1, reevaluation: EffectReevaluation::None);
    create_icon(visible_to: bot, position: vector(0, 2, 6), icon: Icon::Flag, reevaluation: IconReevaluation::None);
    leave_bot();
    v5_e = entity_count() - e0;
    clear_all();

    // V6: tag = 42 and h = a global effect visible to all in its player variables.
    stage = 7;
    small_message(all_players(), "P4 V6: a left rule reads the leaver");
    join_bot();
    create_effect(visible_to: all_players(), type: Effect::Sphere, color: Color::Green, position: vector(0, 0, 8), radius: 1, reevaluation: EffectReevaluation::None);
    g2 = last_created_entity();
    bot.h = g2;
    bot.tag = 42;
    v6_on = true;
    leave_bot();
""" + top("OverRust library facts P4 leave") + """
    report(1, 1, "V0  every bot joined (7 of 7)", ok_join == 7, format!("{} of 7", ok_join));
    report(2, 2, "V0  a bot that made nothing leaves the counts alone", v0_e == 0 && v0_t == 0, format!("entities {}, texts {} (0, 0)", v0_e, v0_t));
    report(3, 4, "V0  a global effect destroyed through a global: -1", v0_ctl == -1, format!("{} (-1)", v0_ctl));
    info(4, format!("V1  the bot's own effect on leave: entities {}   finding 4: {}", v1_e,
        if v1_e == -1 { "(a) own effect goes" } else if v1_e == 0 { "(b) own effect stays" } else { "neither" }), "C28 effect: -1 goes, 0 stays");
    info(5, format!("V2  the bot's own icon on leave: entities {}   Entity Exists {}", v2_e, v2_exists),
        "C28 icon: -1 goes;   Entity Exists 0 repeats E5d (C19)");
    info(6, format!("V3  the bot's own beam on leave: entities {}   C30 beam: {}", v3_e,
        if v3_e == -1 { "goes" } else if v3_e == 0 { "stays" } else { "neither" }), "-1 goes, 0 stays");
    info(7, format!("V4  the bot's own in-world text and bar on leave: texts {}   C30: {}", v4_t,
        if v4_t == -2 { "both go" } else if v4_t == 0 { "both stay" } else { "one goes" }), "-2 both go, 0 both stay");
    info(8, format!("V5  a global effect and icon only the bot saw: entities {}   C29: {}", v5_e,
        if v5_e == 0 { "both stay" } else if v5_e == -2 { "both go" } else { "one goes" }), "finding 4 (a): the effect stays (0 or -1 with the icon)");
    info(9, format!("V6  left rule ran {}: tag {}   exists {}   == stored {}", v6_ran, v6_tag, v6_exists, v6_eq),
        format!("C32: {}   C33: exists {}, equal {}", if v6_tag == 42 { "reads the leaver" } else { "cannot read" },
            if v6_exists == 1 { "True" } else { "False" }, if v6_eq == 1 { "yes" } else { "no" }));
    info(10, format!("V6  Destroy Effect(Event Player.h) in the left rule: entities {}", v6_delta),
        format!("C32: {}   (-1 if the leaver's handle can be destroyed)", if v6_delta == -1 { "yes" } else if v6_delta == 0 { "no" } else { "not run" }));
    stage = 99;
}
"""

PASTES = {"p1-textcap": P1, "p2-ids": P2, "p3-destroys": P3, "p4-leave": P4}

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
    ("p3-destroys", "D4", "Destroy Effect of a beam", "C22", "destroy_effect_removes_beam = yes", "-1"),
    ("p3-destroys", "D4", "Entity Exists of the destroyed beam", "C18", "exists_after_destroy.beam = yes / no", "1 / 0"),
    ("p3-destroys", "D4", "Entity Exists of the destroyed icon", "C18", "exists_after_destroy.icon = yes / no", "1 / 0"),
    ("p4-leave", "V0", "bots joined; counts; control destroy", "T8/C24", "control", "7; 0, 0; -1"),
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
]


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description="Write and compile the P1-P4 pastes.")
    ap.add_argument("--overrust")
    ap.add_argument("--no-compile", action="store_true")
    a = ap.parse_args(argv)
    files = []
    for name, src in PASTES.items():
        p = HERE / f"{name}.ovr"
        p.write_bytes(src.encode("utf-8"))
        files.append(p)
        if not a.no_compile:
            out = HERE / f"{name}.ow"
            r = subprocess.run([str(find_binary(a.overrust)), "compile", str(p), "-o", str(out)],
                               capture_output=True, text=True)
            if r.returncode != 0:
                sys.stderr.write(r.stderr)
                return 1
            files.append(out)
    lines = ["file\tbytes\tsha256"]
    for f in files:
        lines.append(f"{f.name}\t{f.stat().st_size}\t{sha(f)}")
    (HERE / "MANIFEST.tsv").write_bytes(("\n".join(lines) + "\n").encode("utf-8"))
    exp = ["paste\trow\treading\tcontract\tparameter\texpected"]
    exp += ["\t".join(r) for r in EXPECTED]
    (HERE / "EXPECTED.tsv").write_bytes(("\n".join(exp) + "\n").encode("utf-8"))
    print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main())
