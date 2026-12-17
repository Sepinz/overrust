"""Limit tests: each documented limit, and 0 to 3 steps below and above it.

A test named `limit_*` is a regression check: the docs define the result, and
a failure is a finding. A test named `probe_*` asserts one reading of
behaviour the docs leave open (each names its question in contracts/); its
result is reported as "holds" or "does not hold", never as a failure. The
exact-boundary step of a limit is a probe when float rounding or an unknown
ledger row decides it.

Every row cites the contract row it checks (contracts/<lib>.md).
"""

from __future__ import annotations

from .gen_props import Program, num

TICK = 0.016
STEPS = (-3, -2, -1, 0, 1, 2, 3)


def _ceil(x: float) -> int:
    import math
    return max(0, math.ceil(x))


# ------------------------------------------------------------------- timer

def timer_limits() -> Program:
    src = ["use std::timer::{Countdown, Cooldown};\n",
           "global cd: Countdown = Countdown::done();\n",
           "global co: Cooldown = Cooldown::ready();\n",
           "global t0: Number;\n\n"]
    # T3: seconds_left is the remaining time rounded up, at whole seconds N
    # and N +- 1..3 ticks (read in the tick of the start).
    for n in (0, 1, 3, 10, 60):
        for j in STEPS:
            s = n + j * TICK
            name = f"limit_t3_seconds_left_{n}_{'m' if j < 0 else 'p'}{abs(j)}"
            if j == 0:
                name = f"limit_t3_seconds_left_{n}_exact"
            src.append(f"#[test]\nfn {name}() {{\n    cd.start({num(s)});\n"
                       f"    assert_eq(cd.seconds_left(), {_ceil(s)});\n}}\n")
    # T4: the thousandth dropped before rounding (documented): a countdown
    # with 0.0007..0.0013 s left shows 0 up to 0.001 and 1 above; 0.001 is a probe.
    for j in STEPS:
        s = 0.001 + j * 0.0001
        if j == 0:
            src.append(f"#[test]\nfn probe_t4_seconds_left_at_shave() {{\n    cd.start({num(s)});\n"
                       "    assert_eq(cd.seconds_left(), 0);\n}\n")
            continue
        src.append(f"#[test]\nfn limit_t4_shave_{'m' if j < 0 else 'p'}{abs(j)}() {{\n"
                   f"    cd.start({s:.4f});\n    assert(cd.is_running());\n"
                   f"    assert_eq(cd.seconds_left(), {0 if j < 0 else 1});\n}}\n")
    # T5: is_running / is_done at the end, -3..+3 ticks; the end tick is a probe.
    for j in STEPS:
        tag = "exact" if j == 0 else f"{'m' if j < 0 else 'p'}{abs(j)}"
        prefix = "probe" if j == 0 else "limit"
        want_running = "true" if j < 0 else "false"
        src.append(f"#[test]\nfn {prefix}_t5_end_{tag}() {{\n    cd.start({num(10 * TICK)});\n"
                   f"    wait({num((10 + j) * TICK)});\n"
                   f"    assert_eq(cd.is_running(), {want_running});\n"
                   f"    assert(cd.is_done() != cd.is_running());\n}}\n")
    # T2: start(0) and start(negative) are done at once (ends "seconds from now").
    for s in (0, -0.016, -1, -3):
        src.append(f"#[test]\nfn limit_t2_start_{num(s).replace('-', 'm').replace('.', '_')}() {{\n"
                   f"    cd.start({num(s)});\n    assert(cd.is_done());\n    assert_eq(cd.remaining(), 0);\n"
                   "    assert_eq(cd.seconds_left(), 0);\n}\n")
    # T6 probes: extend outside its documented scope (a running countdown).
    src.append("#[test]\nfn probe_t6_extend_after_stop_stays_done() {\n    wait(2);\n    cd.start(5);\n"
               "    cd.stop();\n    cd.extend(3);\n    assert(cd.is_done());\n}\n")
    src.append("#[test]\nfn probe_t6_extend_after_natural_end_stays_done() {\n    cd.start(0.5);\n"
               "    wait(1);\n    cd.extend(3);\n    assert(cd.is_done());\n}\n")
    src.append("#[test]\nfn probe_t6_extend_negative_past_now_is_done() {\n    cd.start(2);\n"
               "    cd.extend(-3);\n    assert(cd.is_done());\n    assert_eq(cd.remaining(), 0);\n}\n")
    # T7: stop "ends it now": remaining 0, done.
    src.append("#[test]\nfn limit_t7_stop() {\n    cd.start(5);\n    cd.stop();\n"
               "    assert(cd.is_done());\n    assert_eq(cd.remaining(), 0);\n}\n")
    # C2-C4: Cooldown.fraction around its documented range 0..1, seconds 0 and below the use.
    for j in STEPS:
        f = 4 + j
        if f <= 0:
            continue
        prefix = "limit" if f >= 4 else "probe"
        src.append(f"#[test]\nfn {prefix}_c3_fraction_at_most_1_seconds_{f}() {{\n    co.start(4);\n"
                   f"    assert(co.fraction({f}) <= 1);\n    assert(co.fraction({f}) >= 0);\n}}\n")
    src.append("#[test]\nfn probe_c4_fraction_of_0_seconds_is_0() {\n    co.start(3);\n"
               "    assert_eq(co.fraction(0), 0);\n}\n")
    src.append("#[test]\nfn limit_c2_ready_after_reset() {\n    co.start(10);\n    co.reset();\n"
               "    assert(co.is_ready());\n    assert_eq(co.fraction(10), 0);\n}\n")
    return Program("limits_timer", "".join(src))


# ------------------------------------------------------------------- round

def round_limits() -> Program:
    src = ["use std::round::Round;\nglobal r: Round = Round::new();\nglobal r0: Round;\n\n"]
    src.append("#[test]\nfn limit_r1_new_is_round_1_setup() {\n    assert(r.in_setup());\n"
               "    assert_eq(r.number(), 1);\n    assert(!r.is_playing() && !r.is_over());\n}\n")
    for k in range(0, 4):
        src.append(f"#[test]\nfn limit_r4_number_after_{k}_next() {{\n    r = Round::new();\n"
                   + "    r.next();\n" * k + f"    assert_eq(r.number(), {1 + k});\n"
                   "    assert(r.in_setup());\n}\n")
    src.append("#[test]\nfn limit_r3_phase_time_zero_at_each_change() {\n    wait(1);\n    r.begin();\n"
               "    assert(abs(r.phase_time()) < 0.002);\n    wait(0.5);\n    r.end();\n"
               "    assert(abs(r.phase_time()) < 0.002);\n    wait(0.5);\n    r.next();\n"
               "    assert(abs(r.phase_time()) < 0.002);\n}\n")
    # R5 probes: transitions the docs do not order. Each asserts "the call
    # sets the phase it names", which is one reading (Q-R1).
    for first, second, want in [("end", "begin", "is_playing"), ("begin", "begin", "is_playing"),
                                ("next", "end", "is_over"), ("end", "end", "is_over")]:
        src.append(f"#[test]\nfn probe_r5_{first}_then_{second}() {{\n    r = Round::new();\n"
                   f"    r.{first}();\n    r.{second}();\n    assert(r.{want}());\n}}\n")
    # R6 probe (friction F7): a `Round` global without `= Round::new()`.
    src.append("#[test]\nfn probe_r6_uninitialised_round_is_round_1_setup() {\n"
               "    assert(r0.in_setup());\n    assert_eq(r0.number(), 1);\n}\n")
    return Program("limits_round", "".join(src))


# -------------------------------------------------------------------- zone

ZONE_HDR = """\
use std::zone::{Circle, Box};
global c: Circle = Circle::at(vector(0, 0, 0), 5);
global b: Box = Box::between(vector(10, 10, 10), vector(-10, -10, -10));
global a: Player;
global e: Player;

fn setup() {
    a = players_in_slot(0, Team::Team1);
    e = players_in_slot(0, Team::Team2);
    teleport(e, vector(80, 0, 80));
}
"""


def zone_limits() -> Program:
    src = [ZONE_HDR]
    # Z2: within the radius, included (`<=` per Circle's docs: "within").
    for unit, scale in (("cm", 0.01), ("m", 1.0)):
        for j in STEPS:
            d = 5 + j * scale
            tag = "exact" if j == 0 else f"{'m' if j < 0 else 'p'}{abs(j)}"
            prefix = "probe" if j == 0 else "limit"
            want = "true" if j <= 0 else "false"
            src.append(f"#[test(players: 2)]\nfn {prefix}_z2_radius_{unit}_{tag}() {{\n    setup();\n"
                       f"    teleport(a, vector({num(d)}, 0, 0));\n    wait(0.25);\n"
                       f"    assert_eq(c.contains(a), {want});\n"
                       f"    assert_eq(c.holders(Team::Team1), {1 if j <= 0 else 0});\n}}\n")
    # Z6: the box's faces, per axis, 1 cm steps; the face itself is a probe.
    for axis in range(3):
        for j in STEPS:
            pos = [0, 0, 0]
            pos[axis] = 10 + j * 0.01
            tag = "exact" if j == 0 else f"{'m' if j < 0 else 'p'}{abs(j)}"
            prefix = "probe" if j == 0 else "limit"
            want = "true" if j <= 0 else "false"
            src.append(f"#[test(players: 2)]\nfn {prefix}_z6_box_axis{axis}_{tag}() {{\n    setup();\n"
                       f"    teleport(a, vector({num(pos[0])}, {num(pos[1])}, {num(pos[2])}));\n"
                       f"    wait(0.25);\n    assert_eq(b.contains(a), {want});\n}}\n")
    # Z5: Box::between takes corners in any order.
    src.append("#[test(players: 2)]\nfn limit_z5_box_corners_any_order() {\n    setup();\n"
               "    b = Box::between(vector(10, -10, 10), vector(-10, 10, -10));\n"
               "    teleport(a, vector(3, 2, -4));\n    wait(0.25);\n    assert(b.contains(a));\n}\n")
    # Z4: held_by_one at holder counts 0/0, 1/0, 0/1, 1/1, 3/0, 2/3 (12 players).
    for n1, n2 in ((0, 0), (1, 0), (0, 1), (1, 1), (3, 0), (2, 3)):
        lines = []
        for i in range(6):
            x1 = 1 + i * 0.3 if i < n1 else 60 + i
            x2 = 1 + i * 0.3 if i < n2 else -60 - i
            lines.append(f"    teleport(players_in_slot({i}, Team::Team1), vector({num(x1)}, 0, 0));\n")
            lines.append(f"    teleport(players_in_slot({i}, Team::Team2), vector({num(x2)}, 0, 1));\n")
        want = "true" if (n1 > 0) != (n2 > 0) else "false"
        src.append(f"#[test(players: 12)]\nfn limit_z4_held_by_one_{n1}_{n2}() {{\n" + "".join(lines)
                   + f"    wait(0.25);\n    assert_eq(c.holders(Team::Team1), {n1});\n"
                   f"    assert_eq(c.holders(Team::Team2), {n2});\n    assert_eq(c.held_by_one(), {want});\n}}\n")
    # Z3: the dead are not holders (documented: living players).
    src.append("#[test(players: 2)]\nfn limit_z3_dead_not_holder() {\n    setup();\n"
               "    teleport(a, vector(1, 0, 0));\n    wait(0.25);\n    kill(a, e);\n    wait(0.25);\n"
               "    assert_eq(c.holders(Team::Team1), 0);\n    assert_eq(count_of(c.players(Team::Team1)), 0);\n}\n")
    # Probes (Q-Z1..Q-Z4).
    src.append("#[test(players: 2)]\nfn probe_z1_ground_circle_ignores_height() {\n    setup();\n"
               "    teleport(a, vector(1, 6, 0));\n    wait(0.25);\n    assert(c.contains(a));\n}\n")
    src.append("#[test(players: 2)]\nfn probe_z3_contains_excludes_dead() {\n    setup();\n"
               "    teleport(a, vector(1, 0, 0));\n    wait(0.25);\n    kill(a, e);\n    wait(0.25);\n"
               "    assert(!c.contains(a));\n}\n")
    src.append("#[test(players: 2)]\nfn probe_z7_radius_0_contains_center() {\n    setup();\n"
               "    c = Circle::at(vector(0, 0, 0), 0);\n    teleport(a, vector(0, 0, 0));\n    wait(0.25);\n"
               "    assert(c.contains(a));\n}\n")
    src.append("#[test(players: 2)]\nfn probe_z7_negative_radius_contains_nobody() {\n    setup();\n"
               "    c = Circle::at(vector(0, 0, 0), -5);\n    teleport(a, vector(0, 0, 0));\n    wait(0.25);\n"
               "    assert(!c.contains(a));\n}\n")
    src.append("#[test(players: 2)]\nfn probe_z8_held_by_one_ffa_team_all() {\n    setup();\n"
               "    teleport(a, vector(1, 0, 0));\n    wait(0.25);\n    assert(c.holders(Team::AllTeams) == 1);\n}\n")
    return Program("limits_zone", "".join(src))


# -------------------------------------------------------------- math, array

def math_limits() -> Program:
    src = ["use std::math::*;\nuse std::array::*;\nglobal x: Number;\nglobal n: Number;\n"
           "global arr: Array<Number>;\n\n"]
    # M9: percent of a whole of 0 is 0 (documented).
    src.append("#[test]\nfn limit_m9_percent_whole_0() {\n    x = 5;\n    n = 0;\n    wait(0.016);\n"
               "    assert_eq(percent(x, n), 0);\n    assert_eq(percent(5, 0), 0);\n}\n")
    # M11: folding and the simulator agree at the 1e8 ceiling (num.ceiling-value,
    # N4): 1e8 + j*8 (one 32-bit step is 8 there), constant against variable.
    for j in STEPS:
        v = 100000000 + j * 8
        tag = "exact" if j == 0 else f"{'m' if j < 0 else 'p'}{abs(j)}"
        src.append(f"#[test]\nfn limit_m11_fold_equals_run_{tag}() {{\n    x = {v};\n    wait(0.016);\n"
                   f"    assert(clamp({v}, 0, 200000000) == clamp(x, 0, 200000000));\n"
                   f"    assert(lerp(0, {v}, 0.5) == lerp(0, x, 0.5));\n"
                   f"    assert(wrap({v}, 7) == wrap(x, 7));\n}}\n")
    # M7 sign near the == band (num.eq-tolerance, unknown): probes.
    for v in ("0.000001", "0.00001", "0.00002", "-0.000001", "-0.00002"):
        want = "1" if not v.startswith("-") else "-1"
        src.append(f"#[test]\nfn probe_m7_sign_of_{v.replace('-', 'm').replace('.', '_')}() {{\n"
                   f"    x = {v};\n    wait(0.016);\n    assert_eq(sign(x), {want});\n}}\n")
    # Undefined arguments: probes, each asserting the reading "0, as x/0 is 0".
    for name, call in (("m6_wrap_by_0", "wrap(x, 0)"), ("m8_snap_by_0", "snap(x, 0)"),
                       ("m3_inverse_lerp_equal_ends", "inverse_lerp(2, 2, x)"),
                       ("m4_remap_equal_ends", "remap(x, 2, 2, 0, 10)")):
        src.append(f"#[test]\nfn probe_{name}_is_0() {{\n    x = 7;\n    wait(0.016);\n"
                   f"    assert_eq({call}, 0);\n}}\n")
    src.append("#[test]\nfn probe_m6_wrap_negative_n_in_n_to_0() {\n    x = 7;\n    wait(0.016);\n"
               "    assert(wrap(x, -3) <= 0 && wrap(x, -3) > -3);\n}\n")
    src.append("#[test]\nfn probe_m1_clamp_inverted_gives_hi() {\n    x = 5;\n    wait(0.016);\n"
               "    assert_eq(clamp(x, 10, 0), 0);\n}\n")
    src.append("#[test]\nfn probe_m5_approach_negative_amount_stays() {\n    x = 0;\n    wait(0.016);\n"
               "    assert_eq(approach(x, 10, -1), 0);\n}\n")
    src.append("#[test]\nfn probe_m8_snap_half_rounds_away_from_zero() {\n    x = 2.5;\n    wait(0.016);\n"
               "    assert_eq(snap(x, 1), 3);\n    x = -2.5;\n    wait(0.016);\n    assert_eq(snap(x, 1), -3);\n}\n")
    # A1: empty arrays (documented: all_where true, sum_by 0) and lengths 1..3.
    src.append("#[test]\nfn limit_a1_empty() {\n    arr = [];\n    wait(0.016);\n"
               "    assert_eq(count_where(arr, |v| v > 0), 0);\n    assert(!any_where(arr, |v| v > 0));\n"
               "    assert(all_where(arr, |v| v > 0));\n    assert_eq(sum_by(arr, |v| v), 0);\n}\n")
    for k in (1, 2, 3):
        lit = "[" + ", ".join(str(i + 1) for i in range(k)) + "]"
        src.append(f"#[test]\nfn limit_a1_length_{k}() {{\n    arr = {lit};\n    wait(0.016);\n"
                   f"    assert_eq(count_where(arr, |v| v > 0), {k});\n    assert(all_where(arr, |v| v > 0));\n"
                   f"    assert_eq(sum_by(arr, |v| v), {k * (k + 1) // 2});\n}}\n")
    # A2: the game's array length cap (1000, sim.array-len): probes at 997..1003.
    for j in STEPS:
        size = 1000 + j
        src.append(f"#[test(seconds: 30)]\nfn probe_a2_sum_by_{size}_ones() {{\n    arr = [];\n"
                   f"    while count_of(arr) < {size} && x < {size + 5} {{\n        arr.push(1);\n"
                   f"        x += 1;\n        if x % 100 == 0 {{ wait(0.016); }}\n    }}\n"
                   f"    assert_eq(sum_by(arr, |v| v), {size});\n}}\n")
    return Program("limits_math_array", "".join(src))


# ----------------------------------------------------------- caps of `show`

def show_limits() -> Program:
    """`Countdown::show`, `Cooldown::show_bar` and `std::hud`'s functions each
    take one text slot, `Circle::show` one entity slot (std-costs.md); at the
    cap they make nothing and report nothing (S1, S2). Fill to 125..128 texts
    (or entities), call, read the counts."""
    src = ["use std::timer::Countdown;\nuse std::zone::Circle;\nuse std::hud::{team_scores, match_time};\n"
           "use std::entity::{texts_free, entities_free};\n"
           "global cd: Countdown = Countdown::done();\n"
           "global c: Circle = Circle::at(vector(0, 0, 0), 5);\nglobal i: Number;\nglobal before: Number;\n\n"
           "fn fill_texts(n: Number) {\n    i = 0;\n    while i < n {\n"
           "        create_hud_text(visible_to: null, header: \"\", location: HudLocation::Right, "
           "sort_order: 60, reevaluation: HudReevaluation::None);\n        i += 1;\n"
           "        if i % 8 == 0 { wait(0.016); }\n    }\n    wait(0.1);\n}\n"
           "fn fill_entities(n: Number) {\n    i = 0;\n    while i < n {\n"
           "        create_effect(visible_to: null, type: Effect::Sphere, color: Color::Red, "
           "position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);\n        i += 1;\n"
           "        if i % 8 == 0 { wait(0.016); }\n    }\n    wait(0.1);\n}\n\n"]
    calls = {
        "countdown_show": "cd.show(\"T\");",
        "hud_team_scores": "team_scores();",
        "hud_match_time": "match_time();",
    }
    for label, call in calls.items():
        for have in (125, 126, 127, 128):
            want = min(have + 1, 128)
            src.append(f"#[test(seconds: 30)]\nfn limit_s1_{label}_at_{have}() {{\n    fill_texts({have});\n"
                       f"    assert_eq(text_count(), {have});\n    before = texts_free(0);\n"
                       f"    {call}\n    wait(0.1);\n    assert_eq(text_count(), {want});\n"
                       f"    assert_eq(texts_free(0), {128 - want});\n}}\n")
    for have in (125, 126, 127, 128):
        want = min(have + 1, 128)
        src.append(f"#[test(seconds: 30)]\nfn limit_s2_circle_show_at_{have}() {{\n    fill_entities({have});\n"
                   f"    assert_eq(entity_count(), {have});\n    c.show(Color::Red);\n    wait(0.1);\n"
                   f"    assert_eq(entity_count(), {want});\n    assert_eq(entities_free(0), {128 - want});\n}}\n")
    return Program("limits_show_caps", "".join(src))


def vec_limits() -> Program:
    src = ["use std::vec::*;\nglobal v: Vector;\nglobal d: Number;\n\n"]
    # V7: rotate_y and on_circle measure angles the same way (Q-V2): turning the
    # point at 0 degrees by +90 lands on the point at +90.
    src.append("#[test]\nfn probe_v7_rotate_y_agrees_with_on_circle() {\n    v = on_circle(vector(0, 0, 0), 1, 0);\n"
               "    d = 90;\n    wait(0.016);\n"
               "    assert(distance_between(rotate_y(v, d), on_circle(vector(0, 0, 0), 1, d)) < 0.001);\n}\n")
    # V3: flat_direction of two points on one vertical line (Q-V1): reads as (0,0,0).
    src.append("#[test]\nfn probe_v3_flat_direction_vertical_is_zero() {\n    v = vector(2, 5, 3);\n    wait(0.016);\n"
               "    assert(distance_between(flat_direction(vector(2, 0, 3), v), vector(0, 0, 0)) < 0.001);\n}\n")
    # V5: within at the radius, and 1..3 cm either side.
    for j in STEPS:
        r = 5 + j * 0.01
        prefix = "probe" if j == 0 else "limit"
        tag = "exact" if j == 0 else f"{'m' if j < 0 else 'p'}{abs(j)}"
        want = "true" if j >= 0 else "false"
        src.append(f"#[test]\nfn {prefix}_v5_within_radius_{tag}() {{\n    d = {num(r)};\n    wait(0.016);\n"
                   f"    assert_eq(within(vector(3, 0, 4), vector(0, 0, 0), d), {want});\n}}\n")
    return Program("limits_vec", "".join(src))


def players_limits() -> Program:
    """std::players at its edges: an empty team, the last living player, all dead."""
    src = ["use std::players::*;\nglobal a: Player;\nglobal b: Player;\nglobal c: Player;\n\n"
           "fn three() {\n    a = players_in_slot(0, Team::Team1);\n    b = players_in_slot(0, Team::Team2);\n"
           "    c = players_in_slot(1, Team::Team2);\n    teleport(a, vector(0, 0, 0));\n"
           "    teleport(b, vector(3, 0, 0));\n    teleport(c, vector(20, 0, 0));\n    wait(0.25);\n}\n\n"]
    # P1: nearest_enemy is "the living enemy nearest to p" (the defect: Closest
    # Player To counts the dead, geometry G6). A regression row: it fails today.
    src.append("#[test(players: 4)]\nfn limit_p1_nearest_enemy_skips_dead() {\n    three();\n"
               "    assert(nearest_enemy(a) == b);\n    kill(b, a);\n    wait(0.25);\n"
               "    assert(nearest_enemy(a) == c);\n}\n")
    src.append("#[test(players: 4)]\nfn limit_p1_nearest_enemy_null_when_all_dead() {\n    three();\n"
               "    kill(b, a);\n    kill(c, a);\n    kill(players_in_slot(1, Team::Team2), a);\n    wait(0.25);\n"
               "    assert(nearest_enemy(a) == null);\n}\n")
    src.append("#[test(players: 4)]\nfn limit_p2_living_enemies_and_allies() {\n    three();\n"
               "    assert_eq(count_of(living_enemies(a)), 2);\n    kill(b, a);\n    wait(0.25);\n"
               "    assert_eq(count_of(living_enemies(a)), 1);\n    assert_eq(count_of(living_allies(c)), 0);\n"
               "    assert(!array_contains(living_allies(a), a));\n}\n")
    # P3: last_alive and team_wiped at 2, 1, 0 living; team_wiped of an empty team is false.
    src.append("#[test(players: 4)]\nfn limit_p3_last_alive_and_wiped() {\n    three();\n"
               "    assert(!last_alive(c));\n    assert(!team_wiped(Team::Team2));\n    kill(b, a);\n    wait(0.25);\n"
               "    assert(last_alive(c));\n    assert(!last_alive(b));\n    kill(c, a);\n    wait(0.25);\n"
               "    assert(team_wiped(Team::Team2));\n    assert(!last_alive(c));\n}\n")
    src.append("#[test(players: 1)]\nfn limit_p3_empty_team_not_wiped() {\n    assert(!team_wiped(Team::Team2));\n"
               "    assert(random_living(Team::Team2) == null);\n}\n")
    # P4: enemies_near at the radius +- 1..3 cm (included at the radius, `<=`).
    for j in STEPS:
        r = 3 + j * 0.01
        prefix = "probe" if j == 0 else "limit"
        tag = "exact" if j == 0 else f"{'m' if j < 0 else 'p'}{abs(j)}"
        want = 1 if j >= 0 else 0
        src.append(f"#[test(players: 4)]\nfn {prefix}_p4_enemies_near_{tag}() {{\n    three();\n"
                   f"    assert_eq(count_of(enemies_near(a, {num(r)})), {want});\n}}\n")
    # P5: random_living is null once all of a team are dead.
    src.append("#[test(players: 4)]\nfn limit_p5_random_living_dead_team() {\n    three();\n    kill(b, a);\n"
               "    kill(c, a);\n    kill(players_in_slot(1, Team::Team2), a);\n    wait(0.25);\n"
               "    assert(random_living(Team::Team2) == null);\n}\n")
    # P6 probe: a full-health player reads 100 (Q-P3: rounding of the percentage).
    src.append("#[test(players: 4)]\nfn probe_p6_health_percent_full_is_100() {\n    three();\n"
               "    assert_eq(health_percent(a), 100);\n}\n")
    return Program("limits_players", "".join(src))


def programs() -> list[Program]:
    return [timer_limits(), round_limits(), zone_limits(), math_limits(), show_limits(),
            vec_limits(), players_limits()]
