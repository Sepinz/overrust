"""Seeded property programs for std's stable modules.

Each program is a set of `#[test]` functions run by `overrust test`. Inside a
test, every case counts a failure instead of stopping, and the test ends with
`assert_eq(first, -1)`: the failing message names the first bad case index,
which `cases` maps back to its inputs.

Pure functions (math, vec, array) are checked twice per case: with literal
arguments (the compiler may fold them) and with arguments read from globals
after a wait (evaluated by the simulator). Both are compared with refs.py.
Stateful types (timer, round, zone) are checked against a shadow the test
keeps from the documented behaviour of each call.

Deterministic: one random.Random(seed) per program, no other randomness.
"""

from __future__ import annotations

import math
import random
from dataclasses import dataclass, field

from . import refs

TICK = 0.016


@dataclass
class Program:
    name: str
    source: str
    cases: dict[str, list[str]] = field(default_factory=dict)  # test -> case descriptions


def num(x: float) -> str:
    s = f"{x:.4f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def vec(v) -> str:
    return f"vector({num(v[0])}, {num(v[1])}, {num(v[2])})"


def tol(want: float) -> str:
    return num(1e-3 + 1e-4 * abs(want))


HEADER = """\
global bad_fold: Number;
global first_fold: Number;
global bad_run: Number;
global first_run: Number;
global g0: Number;
global g1: Number;
global g2: Number;
global g3: Number;
global g4: Number;
global v0: Vector;
global v1: Vector;
global v2: Vector;
global arr: Array<Number>;
"""

PROLOGUE = "    bad_fold = 0;\n    first_fold = -1;\n    bad_run = 0;\n    first_run = -1;\n"
EPILOGUE = "    assert_eq(first_fold, -1);\n    assert_eq(first_run, -1);\n"


def _count(path: str, k: int) -> str:
    return f"bad_{path} += 1; if first_{path} < 0 {{ first_{path} = {k}; }}"


def _num_check(expr: str, want: float, path: str, k: int) -> str:
    return f"    if abs(({expr}) - ({num(want)})) > {tol(want)} {{ {_count(path, k)} }}\n"


def _bool_check(expr: str, want: bool, path: str, k: int) -> str:
    w = "true" if want else "false"
    return f"    if ({expr}) != {w} {{ {_count(path, k)} }}\n"


def _vec_check(expr: str, want, path: str, k: int) -> str:
    return (f"    if distance_between({expr}, {vec(want)}) > {tol(max(map(abs, want)))} "
            f"{{ {_count(path, k)} }}\n")


# --------------------------------------------------------------------- math

MATH_SPECS = {
    # name: (arity, input sampler, reference, guard)
    "clamp": 3, "lerp": 3, "inverse_lerp": 3, "remap": 5, "approach": 3,
    "wrap": 2, "sign": 1, "snap": 2, "percent": 2, "between": 3,
}


def _sample_math(name: str, rng: random.Random):
    r = lambda lo=-200, hi=200: round(rng.uniform(lo, hi), 3)  # noqa: E731
    if name == "clamp":
        lo = r(); hi = lo + round(rng.uniform(0, 100), 3)
        return [r(), lo, hi]
    if name == "lerp":
        return [r(), r(), round(rng.uniform(-1, 2), 3)]
    if name == "inverse_lerp":
        a = r(); b = a + rng.choice([-1, 1]) * round(rng.uniform(1, 100), 3)
        return [a, b, r()]
    if name == "remap":
        a = r(); b = a + rng.choice([-1, 1]) * round(rng.uniform(1, 100), 3)
        return [r(), a, b, r(), r()]
    if name == "approach":
        return [r(), r(), round(rng.uniform(0, 50), 3)]
    if name == "wrap":
        return [r(-1000, 1000), round(rng.uniform(0.5, 90), 3)]
    if name == "sign":
        x = r()
        return [x if abs(x) > 1e-2 else 1.5]
    if name == "snap":
        return [r(), round(rng.uniform(0.25, 20), 3)]
    if name == "percent":
        return [r(0, 500), round(rng.uniform(1, 500), 3)]
    if name == "between":
        lo = r(); hi = lo + round(rng.uniform(0, 100), 3)
        return [r(), lo, hi]
    raise KeyError(name)


def _math_ok(name: str, args, want) -> bool:
    """Skip cases at a boundary where float rounding decides (limit tests own those)."""
    if want is None:
        return False
    if name == "wrap":
        x, n = args
        q = x / n
        return abs(q - round(q)) > 1e-3
    if name == "between":
        x, lo, hi = args
        return min(abs(x - lo), abs(x - hi)) > 1e-2
    return True


def math_program(seed: int, n: int = 25) -> Program:
    rng = random.Random(seed)
    out = ["use std::math::*;\n", HEADER]
    cases: dict[str, list[str]] = {}
    for name in MATH_SPECS:
        test = f"math_{name}"
        body = [f"#[test(seconds: 30)]\nfn {test}() {{\n", PROLOGUE]
        descr = []
        k = 0
        while k < n:
            args = _sample_math(name, rng)
            want = getattr(refs, name)(*args)
            if not _math_ok(name, args, want):
                continue
            lits = ", ".join(num(a) for a in args)
            gvars = ", ".join(f"g{i}" for i in range(len(args)))
            body.append("    " + " ".join(f"g{i} = {num(a)};" for i, a in enumerate(args)) + "\n")
            body.append("    wait(0.016);\n")
            check = _bool_check if isinstance(want, bool) else _num_check
            body.append(check(f"{name}({lits})", want, "fold", k))
            body.append(check(f"{name}({gvars})", want, "run", k))
            descr.append(f"{name}({lits}) == {want}")
            k += 1
        body.append(EPILOGUE + "}\n")
        out.extend(body)
        cases[test] = descr
    return Program(f"props_math_{seed}", "".join(out), cases)


# ---------------------------------------------------------------------- vec

def _rv(rng: random.Random, span: float = 100.0):
    return tuple(round(rng.uniform(-span, span), 2) for _ in range(3))


def vec_program(seed: int, n: int = 20) -> Program:
    rng = random.Random(seed)
    out = ["use std::vec::*;\n", HEADER]
    cases: dict[str, list[str]] = {}

    def emit(test: str, make):
        body = [f"#[test(seconds: 30)]\nfn {test}() {{\n", PROLOGUE]
        descr = []
        k = 0
        while k < n:
            item = make()
            if item is None:
                continue
            setup, fold_checks, run_checks, d = item
            body.append(setup)
            body.append("    wait(0.016);\n")
            body.extend(c.replace("@K", str(k)) for c in fold_checks)
            body.extend(c.replace("@K", str(k)) for c in run_checks)
            descr.append(d)
            k += 1
        body.append(EPILOGUE + "}\n")
        out.extend(body)
        cases[test] = descr

    def two():
        a, b = _rv(rng), _rv(rng)
        return a, b, f"    v0 = {vec(a)}; v1 = {vec(b)};\n"

    def m_flat():
        a, _, s = two()
        return s, [_vec_check(f"flat({vec(a)})", refs.flat(a), "fold", "@K")], \
            [_vec_check("flat(v0)", refs.flat(a), "run", "@K")], f"flat{a}"

    def m_flat_distance():
        a, b, s = two()
        w = refs.flat_distance(a, b)
        return s, [_num_check(f"flat_distance({vec(a)}, {vec(b)})", w, "fold", "@K")], \
            [_num_check("flat_distance(v0, v1)", w, "run", "@K")], f"flat_distance{a},{b}"

    def m_flat_direction():
        a, b, s = two()
        w = refs.flat_direction(a, b)
        if w is None:
            return None
        return s, [_vec_check(f"flat_direction({vec(a)}, {vec(b)})", w, "fold", "@K")], \
            [_vec_check("flat_direction(v0, v1)", w, "run", "@K")], f"flat_direction{a},{b}"

    def m_midpoint():
        a, b, s = two()
        w = refs.midpoint(a, b)
        return s, [_vec_check(f"midpoint({vec(a)}, {vec(b)})", w, "fold", "@K")], \
            [_vec_check("midpoint(v0, v1)", w, "run", "@K")], f"midpoint{a},{b}"

    def m_within():
        a, b, s = two()
        rad = round(rng.uniform(0, 250), 2)
        if abs(refs.dist(a, b) - rad) < 0.05:
            return None
        w = refs.within(a, b, rad)
        s += f"    g0 = {num(rad)};\n"
        return s, [_bool_check(f"within({vec(a)}, {vec(b)}, {num(rad)})", w, "fold", "@K")], \
            [_bool_check("within(v0, v1, g0)", w, "run", "@K")], f"within{a},{b},{rad}"

    def m_in_box():
        p = _rv(rng, 60)
        c1, c2 = _rv(rng, 50), _rv(rng, 50)
        lo = tuple(min(x, y) for x, y in zip(c1, c2))
        hi = tuple(max(x, y) for x, y in zip(c1, c2))
        if any(min(abs(x - l), abs(x - h)) < 0.05 for x, l, h in zip(p, lo, hi)):
            return None
        w = refs.in_box(p, lo, hi)
        s = f"    v0 = {vec(p)}; v1 = {vec(lo)}; v2 = {vec(hi)};\n"
        return s, [_bool_check(f"in_box({vec(p)}, {vec(lo)}, {vec(hi)})", w, "fold", "@K")], \
            [_bool_check("in_box(v0, v1, v2)", w, "run", "@K")], f"in_box{p},{lo},{hi}"

    def m_rotate_y():
        # Convention-free: height kept, ground length kept, unsigned turn = |degrees| folded.
        v = _rv(rng)
        if refs.flat_len(v) < 1:
            return None
        deg = round(rng.uniform(-720, 720), 2)
        turn = refs.folded_angle(deg)
        if turn < 1 or turn > 179:
            return None
        s = f"    v0 = {vec(v)}; g0 = {num(deg)};\n"
        out_f = f"rotate_y({vec(v)}, {num(deg)})"
        checks_f = [
            _num_check(f"{out_f}.y", v[1], "fold", "@K"),
            _num_check(f"distance_between(vector({out_f}.x, 0, {out_f}.z), vector(0, 0, 0))",
                       refs.flat_len(v), "fold", "@K"),
            f"    if abs(angle_between_vectors(vector({vec(v)}.x, 0, {vec(v)}.z), vector({out_f}.x, 0, {out_f}.z)) - {num(turn)}) > 0.05 {{ {_count('fold', '@K')} }}\n",
        ]
        out_r = "rotate_y(v0, g0)"
        checks_r = [
            _num_check(f"{out_r}.y", v[1], "run", "@K"),
            _num_check(f"distance_between(vector({out_r}.x, 0, {out_r}.z), vector(0, 0, 0))",
                       refs.flat_len(v), "run", "@K"),
            f"    if abs(angle_between_vectors(vector(v0.x, 0, v0.z), vector({out_r}.x, 0, {out_r}.z)) - {num(turn)}) > 0.05 {{ {_count('run', '@K')} }}\n",
        ]
        return s, checks_f, checks_r, f"rotate_y{v},{deg} turn {turn}"

    def m_on_circle():
        c = _rv(rng)
        rad = round(rng.uniform(0.5, 40), 2)
        deg = round(rng.uniform(-360, 360), 2)
        s = f"    v0 = {vec(c)}; g0 = {num(rad)}; g1 = {num(deg)};\n"
        f_out = f"on_circle({vec(c)}, {num(rad)}, {num(deg)})"
        r_out = "on_circle(v0, g0, g1)"
        mk = lambda out, path, cen: [  # noqa: E731
            _num_check(f"{out}.y", c[1], path, "@K"),
            _num_check(f"distance_between({out}, {cen})", rad, path, "@K"),
        ]
        return s, mk(f_out, "fold", vec(c)), mk(r_out, "run", "v0"), f"on_circle{c},{rad},{deg}"

    for name, make in [("flat", m_flat), ("flat_distance", m_flat_distance),
                       ("flat_direction", m_flat_direction), ("midpoint", m_midpoint),
                       ("within", m_within), ("in_box", m_in_box), ("rotate_y", m_rotate_y),
                       ("on_circle", m_on_circle)]:
        emit(f"vec_{name}", make)
    return Program(f"props_vec_{seed}", "".join(out), cases)


# -------------------------------------------------------------------- array

def array_program(seed: int, n: int = 20) -> Program:
    rng = random.Random(seed)
    out = ["use std::array::*;\n", HEADER]
    body = ["#[test(seconds: 30)]\nfn array_queries() {\n", PROLOGUE]
    descr = []
    for k in range(n):
        length = rng.choice([0, 1, 2, 3, rng.randint(4, 30)])
        xs = [rng.randint(-50, 50) for _ in range(length)]
        t = rng.randint(-40, 40)
        lit = "[" + ", ".join(str(x) for x in xs) + "]"
        body.append(f"    arr = {lit};\n    g0 = {t};\n    wait(0.016);\n" if xs else
                    f"    arr = [];\n    g0 = {t};\n    wait(0.016);\n")
        cnt = sum(1 for x in xs if x > t)
        body.append(_num_check("count_where(arr, |x| x > g0)", cnt, "run", k))
        body.append(_bool_check("any_where(arr, |x| x > g0)", cnt > 0, "run", k))
        body.append(_bool_check("all_where(arr, |x| x > g0)", cnt == len(xs), "run", k))
        body.append(_num_check("sum_by(arr, |x| x * 2 + g0)", sum(2 * x + t for x in xs), "run", k))
        if xs:  # the literal path, where the compiler may fold
            body.append(_num_check(f"count_where({lit}, |x| x > {t})", cnt, "fold", k))
            body.append(_num_check(f"sum_by({lit}, |x| x * 2 + {t})",
                                   sum(2 * x + t for x in xs), "fold", k))
        descr.append(f"xs={xs} t={t}")
    body.append(EPILOGUE + "}\n")
    out.extend(body)
    return Program(f"props_array_{seed}", "".join(out), {"array_queries": descr})


# -------------------------------------------------------------------- timer

TIMER_HEADER = """\
use std::timer::{Countdown, Cooldown, Stopwatch};
global cd: Countdown = Countdown::done();
global co: Cooldown = Cooldown::ready();
global sw: Stopwatch = Stopwatch::started();
global se: Number;
global sc: Number;
global ss: Number;
global now: Number;
global bad_run: Number;
global first_run: Number;
global checks: Number;
"""

# The checks follow the docs' words. Countdown: running until its end; stop
# "ends it now"; extend is used only on a running countdown (its documented
# scope); seconds_left is the remaining time rounded up. Cooldown: ready from
# its moment; fraction = remaining / seconds. Stopwatch: time since started.
# A check within 0.05 s of a boundary is skipped (limit tests own those).
TIMER_CHECK = """\
    now = total_time_elapsed();
    checks += 1;
    if abs(se - now) > 0.05 {
        if cd.is_running() != (now < se) { @BAD }
        if cd.is_done() == cd.is_running() { @BAD }
    }
    if abs(cd.remaining() - max(0, se - now)) > 0.002 { @BAD }
    if abs(max(0, se - now) - round_to_integer(max(0, se - now), Rounding::ToNearest)) > 0.01 {
        if cd.seconds_left() != round_to_integer(max(0, se - now), Rounding::Up) { @BAD }
    }
    if abs(sc - now) > 0.05 {
        if co.is_ready() != (now >= sc) { @BAD }
    }
    if abs(co.remaining() - max(0, sc - now)) > 0.002 { @BAD }
    if abs(co.fraction(@F) - max(0, sc - now) / @F) > 0.002 { @BAD }
    if abs(sw.elapsed() - (now - ss)) > 0.002 { @BAD }
"""


def timer_program(seed: int, sequences: int = 6, steps: int = 30) -> Program:
    rng = random.Random(seed)
    out = [TIMER_HEADER]
    cases: dict[str, list[str]] = {}
    for s in range(sequences):
        test = f"timer_seq_{s}"
        body = [f"#[test(seconds: 120)]\nfn {test}() {{\n",
                "    bad_run = 0;\n    first_run = -1;\n    checks = 0;\n",
                "    now = total_time_elapsed();\n",
                "    cd = Countdown::done();\n    se = now;\n",
                "    co = Cooldown::ready();\n    sc = now;\n",
                "    sw = Stopwatch::started();\n    ss = now;\n"]
        descr = []
        for k in range(steps):
            op = rng.choice(["cd_start", "cd_of", "cd_stop", "cd_extend", "co_start",
                             "co_reset", "sw_restart", "wait", "wait", "wait"])
            secs = round(rng.choice([rng.uniform(0.05, 1.5), rng.uniform(1, 6)]), 3)
            if op == "cd_start":
                body.append(f"    cd.start({num(secs)});\n    se = total_time_elapsed() + {num(secs)};\n")
            elif op == "cd_of":
                body.append(f"    cd = Countdown::of({num(secs)});\n    se = total_time_elapsed() + {num(secs)};\n")
            elif op == "cd_stop":
                body.append("    cd.stop();\n    se = total_time_elapsed();\n")
            elif op == "cd_extend":
                delta = round(rng.uniform(-0.5, 2), 3)
                body.append(f"    if total_time_elapsed() < se - 0.6 {{\n"
                            f"        cd.extend({num(delta)});\n        se += {num(delta)};\n    }}\n")
                op = f"cd_extend({delta}) if running"
            elif op == "co_start":
                body.append(f"    co.start({num(secs)});\n    sc = total_time_elapsed() + {num(secs)};\n")
            elif op == "co_reset":
                body.append("    co.reset();\n    sc = total_time_elapsed();\n")
            elif op == "sw_restart":
                body.append("    sw.restart();\n    ss = total_time_elapsed();\n")
            else:
                ticks = rng.choice([1, 2, 3, 7, 16, 31, 62, 100])
                body.append(f"    wait({num(ticks * TICK)});\n")
                op = f"wait {ticks} ticks"
            if op in ("cd_start", "cd_of", "co_start"):
                op = f"{op}({secs})"
            f = rng.choice([1, 2.5, 6])
            body.append(TIMER_CHECK.replace("@BAD", _count("run", k)).replace("@F", num(f)))
            descr.append(op)
        body.append("    assert_eq(first_run, -1);\n    assert_eq(checks, %d);\n}\n" % steps)
        out.extend(body)
        cases[test] = descr
    return Program(f"props_timer_{seed}", "".join(out), cases)


# -------------------------------------------------------------------- round

ROUND_HEADER = """\
use std::round::Round;
global r: Round = Round::new();
global ph: Number;
global rn: Number;
global since: Number;
global now: Number;
global bad_run: Number;
global first_run: Number;
"""

ROUND_CHECK = """\
    now = total_time_elapsed();
    if r.in_setup() != (ph == 0) { @BAD }
    if r.is_playing() != (ph == 1) { @BAD }
    if r.is_over() != (ph == 2) { @BAD }
    if r.number() != rn { @BAD }
    if abs(r.phase_time() - (now - since)) > 0.002 { @BAD }
"""


def round_program(seed: int, sequences: int = 4, steps: int = 30) -> Program:
    rng = random.Random(seed)
    out = [ROUND_HEADER]
    cases: dict[str, list[str]] = {}
    for s in range(sequences):
        test = f"round_seq_{s}"
        body = [f"#[test(seconds: 120)]\nfn {test}() {{\n",
                "    bad_run = 0;\n    first_run = -1;\n",
                "    r = Round::new();\n    ph = 0;\n    rn = 1;\n    since = total_time_elapsed();\n"]
        descr = []
        for k in range(steps):
            op = rng.choice(["begin", "end", "next", "wait", "wait"])
            if op == "begin":
                body.append("    r.begin();\n    ph = 1;\n    since = total_time_elapsed();\n")
            elif op == "end":
                body.append("    r.end();\n    ph = 2;\n    since = total_time_elapsed();\n")
            elif op == "next":
                body.append("    r.next();\n    ph = 0;\n    rn += 1;\n    since = total_time_elapsed();\n")
            else:
                ticks = rng.choice([1, 5, 30, 90])
                body.append(f"    wait({num(ticks * TICK)});\n")
                op = f"wait {ticks} ticks"
            body.append(ROUND_CHECK.replace("@BAD", _count("run", k)))
            descr.append(op)
        body.append("    assert_eq(first_run, -1);\n}\n")
        out.extend(body)
        cases[test] = descr
    return Program(f"props_round_{seed}", "".join(out), cases)


# --------------------------------------------------------------------- zone

ZONE_HEADER = """\
use std::zone::{Circle, Box};
global c: Circle;
global b: Box;
global ps: Array<Player>;
global bad_run: Number;
global first_run: Number;
"""


def zone_program(seed: int, cases_n: int = 12) -> Program:
    """12 players (6 a team). Positions on the circle's own height, so the
    sphere and ground readings of `contains` agree (that choice is Q-Z1)."""
    rng = random.Random(seed)
    out = [ZONE_HEADER]
    body = ["#[test(players: 12, seconds: 60)]\nfn zone_geometry() {\n",
            "    bad_run = 0;\n    first_run = -1;\n",
            "    ps = [players_in_slot(0, Team::Team1), players_in_slot(1, Team::Team1), "
            "players_in_slot(2, Team::Team1), players_in_slot(3, Team::Team1), "
            "players_in_slot(4, Team::Team1), players_in_slot(5, Team::Team1), "
            "players_in_slot(0, Team::Team2), players_in_slot(1, Team::Team2), "
            "players_in_slot(2, Team::Team2), players_in_slot(3, Team::Team2), "
            "players_in_slot(4, Team::Team2), players_in_slot(5, Team::Team2)];\n",
            "    assert_eq(count_of(ps.filter(|p| p != null)), 12);\n"]
    descr = []
    for k in range(cases_n):
        cy = rng.choice([0, 0, 3.5])
        center = (round(rng.uniform(-50, 50), 2), cy, round(rng.uniform(-50, 50), 2))
        rad = round(rng.uniform(1, 20), 2)
        c1 = tuple(round(rng.uniform(-30, 30), 2) for _ in range(3))
        c2 = tuple(round(rng.uniform(-30, 30), 2) for _ in range(3))
        lo = tuple(min(x, y) for x, y in zip(c1, c2))
        hi = tuple(max(x, y) for x, y in zip(c1, c2))
        positions = []
        for _ in range(12):
            if rng.random() < 0.5:  # near the circle
                ang = rng.uniform(0, 2 * math.pi)
                d = rng.uniform(0, rad * 1.6)
                p = (round(center[0] + d * math.cos(ang), 2), cy, round(center[2] + d * math.sin(ang), 2))
            else:  # in or near the box
                p = tuple(round(rng.uniform(l - 5, h + 5), 2) for l, h in zip(lo, hi))
            positions.append(p)
        body.append(f"    c = Circle::at({vec(center)}, {num(rad)});\n")
        body.append(f"    b = Box::between({vec(c1)}, {vec(c2)});\n")
        for i, p in enumerate(positions):
            body.append(f"    teleport(ps[{i}], {vec(p)});\n")
        body.append("    wait(0.25);\n")
        inside_c = []
        for i, p in enumerate(positions):
            same_plane = p[1] == cy
            d = refs.dist(p, center)
            if same_plane and abs(d - rad) > 0.05:
                body.append(_bool_check(f"c.contains(ps[{i}])", d <= rad, "run", k))
            near_box = any(min(abs(x - l), abs(x - h)) < 0.05 for x, l, h in zip(p, lo, hi))
            if not near_box:
                body.append(_bool_check(f"b.contains(ps[{i}])", refs.in_box(p, lo, hi), "run", k))
            inside_c.append(d <= rad if abs(d - rad) > 0.05 else None)
            inside_b = None if near_box else refs.in_box(p, lo, hi)
            positions[i] = (p, inside_b)
        if all(x is not None for x in inside_c):
            h1 = sum(1 for x in inside_c[:6] if x)
            h2 = sum(1 for x in inside_c[6:] if x)
            body.append(_num_check("c.holders(Team::Team1)", h1, "run", k))
            body.append(_num_check("c.holders(Team::Team2)", h2, "run", k))
            body.append(_num_check("count_of(c.players(Team::Team2))", h2, "run", k))
            body.append(_bool_check("c.held_by_one()", (h1 > 0) != (h2 > 0), "run", k))
        boxes = [ib for _, ib in positions]
        if all(x is not None for x in boxes):
            body.append(_num_check("count_of(b.players(Team::Team1))", sum(1 for x in boxes[:6] if x), "run", k))
        descr.append(f"circle {center} r={rad}; box {lo}..{hi}; players {[p for p, _ in positions]}")
    body.append("    assert_eq(first_run, -1);\n}\n")
    out.extend(body)
    return Program(f"props_zone_{seed}", "".join(out), {"zone_geometry": descr})


ALL = {
    "math": math_program,
    "vec": vec_program,
    "array": array_program,
    "timer": timer_program,
    "round": round_program,
    "zone": zone_program,
}
