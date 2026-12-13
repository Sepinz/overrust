"""The experiments of load harness v2: what workload A and workload B are.

Every experiment compares two workloads in one paste. The harness
alternates them in blocks (A B B A A B B A) and gates the workloads with
the global `gk` (experiment index * 4 + block kind: 1 for A, 2 for B, 3
for a behaviour run). An experiment contributes rules that exist all the
time (gated by `gk` or by flags its hooks set), and hooks the harness
runs at fixed points:

* `begin` when the experiment starts, `end` when it ends (or when the load
  guard stops it);
* `on_a`, `on_b`, `on_r` when the block kind changes to A, B or "run";
* `bstart`, `bend` at the start and end of every block.

Hooks contain no `Wait` (they run in subroutines). Bots are requested by
setting `bwant`, `bt` (team) and `bh` (hero); the harness creates them
after the hook, half a second after any `Destroy All Dummy Bots`.

Ids say what is measured: `P:<key>` a price (key of the prices file),
`A18`..`A20` how the game evaluates conditions, `S12`..`S14` the first
run's condition stages again, `O2`..`O10` a v0.9 pass (A = before the
pass, B = after it), `X:team` a control.

Sizes. `reps` is what gen.py scales: repetitions per tick for a per-tick
loop, the number of rules for a rule-based workload. `unit` is how many
occurrences of the measured construct one repetition holds, so the
occurrences per tick are `reps * unit` (shown on screen as `n=`). `prior`
is the expected |B - A| per 1000 occurrences a second, in load units: a
first guess from the first run (runtime/gen.py, N = 100: a loop pass about
1.6, a Custom String about 2.2, a plain action below the noise). gen.py
picks `reps` so that the expected difference is `target` load units, and
a previous session's prices replace the guesses.

Generic work. The cost model prices a surcharge class (custom_string,
raycast, ...) over the generic actions and values it also counts (see
`crates/overrust-workshop/src/sim/work.rs`). A `P:` experiment's B - A
holds, besides the construct, the generic work B has over A: `extra`,
per occurrence, as the simulator counts it (`overrust cost --json`: the
peak tick of a rule running A, and of one running B). decode.py takes the
prices of those classes off, so that the cost model does not count them
twice: a raycast's B adds the raycast and five values (the call and its
other four arguments) over A's one value.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Callable

from wtext import GLOBAL, each_player, rule, sum_of

TICKS_PER_SECOND = 62.5
BOTS = 4
LOOP_VAR = "i"

# The first run's expensive conditions (runtime/gen.py), for S12 and S14.
EXPENSIVE_GLOBAL = (
    "Distance Between(Vector(Global.a, 2, 3), Vector(4, 5, 6))"
    " + Distance Between(Vector(Global.b, 5, 4), Vector(1, 2, 3)) == -1"
)
EXPENSIVE_PLAYER = (
    "Distance Between(Position Of(Event Player), Vector(1, 2, 3))"
    " + Distance Between(Position Of(Event Player), Vector(3, 2, 1)) == -1"
)
# Terms of the long conditions of P:condition_value, A18 and A19.
TERMS = 11


@dataclass(frozen=True)
class Codes:
    """Values of `gk` while experiment `index` runs a block of each kind."""

    index: int

    @property
    def a(self) -> int:
        return self.index * 4 + 1

    @property
    def b(self) -> int:
        return self.index * 4 + 2

    @property
    def r(self) -> int:
        return self.index * 4 + 3


@dataclass
class Part:
    rules: list[str] = field(default_factory=list)
    begin: list[str] = field(default_factory=list)
    on_a: list[str] = field(default_factory=list)
    on_b: list[str] = field(default_factory=list)
    on_r: list[str] = field(default_factory=list)
    bstart: list[str] = field(default_factory=list)
    bend: list[str] = field(default_factory=list)
    end: list[str] = field(default_factory=list)
    vars: list[str] = field(default_factory=list)
    shared: list[str] = field(default_factory=list)


@dataclass(frozen=True)
class Exp:
    id: str
    session: str
    what: str
    build: Callable[[Codes, int], Part]
    unit: float = 1.0
    prior: float = 0.0
    lo: int = 1
    hi: int = 1000
    behaviour: bool = False
    extra: tuple[tuple[str, float], ...] = ()

    def reps(self, target: float, price: float | None = None) -> int:
        """Repetitions for an expected difference of `target` load units."""
        p = self.prior if price is None or price <= 0 else price
        if p <= 0 or self.lo == self.hi:
            return self.lo
        want = target / (p * self.unit * TICKS_PER_SECOND / 1000)
        return max(self.lo, min(self.hi, round(want)))

    def per_tick(self, reps: int) -> float:
        return reps * self.unit


def unrolled(reps: int) -> tuple[int, int]:
    """(passes, copies per pass) of a loop that repeats a body `reps`
    times: the body is copied up to 8 times so that the loop's own cost
    stays small next to the body's."""
    for u in (8, 4, 2):
        if reps >= 4 * u and reps % u == 0:
            return reps // u, u
    return reps, 1


def round_reps(reps: int) -> int:
    """`reps` rounded so that the loop unrolls evenly."""
    if reps >= 32:
        return round(reps / 8) * 8
    if reps >= 16:
        return round(reps / 4) * 4
    return reps


def loop_rule(name: str, code: int, body: list[str], reps: int,
              post: list[str] | None = None, event: list[str] | None = None, wait: float = 0.016) -> str:
    """A rule that, while `gk == code`, repeats `body` `reps` times every
    tick (every `wait` seconds)."""
    passes, copies = unrolled(reps)
    actions = [f"For Global Variable({LOOP_VAR}, 0, {passes}, 1);", *(body * copies), "End;",
               *(post or []), f"Wait({wait:g}, Ignore Condition);", "Loop If Condition Is True;"]
    return rule(name, event or GLOBAL, [f"Global.gk == {code};"], actions)


def ab_loop(id_: str, a: list[str], b: list[str], post: list[str] | None = None,
            event: list[str] | None = None, wait: float = 0.016,
            **hooks: list[str]) -> Callable[[Codes, int], Part]:
    """An experiment whose A and B are loops of `a` and `b`, every tick or
    every `wait` seconds."""

    def build(c: Codes, reps: int) -> Part:
        rules = [loop_rule(f"{id_} A", c.a, a, reps, post, event, wait),
                 loop_rule(f"{id_} B", c.b, b, reps, post, event, wait)]
        return Part(rules=rules, **hooks)

    return build


def bots(team: str, hero: str = "Zenyatta", n: int = BOTS) -> list[str]:
    """Hook actions that replace the bots with `n` bots of `hero` in `team`."""
    return ["Destroy All Dummy Bots;", "Global.bots = Empty Array;", f"Global.bwant = {n};",
            f"Global.bt = {team};", f"Global.bh = Hero({hero});"]


NO_BOTS = ["Destroy All Dummy Bots;", "Global.bots = Empty Array;"]


# ------------------------------------------------------------ prices


def _condition_check(c: Codes, reps: int) -> Part:
    # Each Player rules of team 1 exist for the bots only while the bots
    # are in team 1 (B). The condition reads a value that changes every
    # tick, so it must be checked every tick under any model. (Every other
    # calibration experiment keeps its bots in team 2.)
    rules = [rule(f"P:condition_check {k}", each_player("Team 1"), ["Total Time Elapsed < 0;"], [])
             for k in range(reps)]
    return Part(rules=rules, on_a=bots("Team 2"), on_b=bots("Team 1"), end=NO_BOTS)


def _condition_value(c: Codes, reps: int) -> Part:
    long = f"({sum_of('Total Time Elapsed', TERMS)}) < 0;"
    rules = []
    for k in range(reps):
        rules.append(rule(f"P:condition_value A {k}", GLOBAL, [f"Global.gk == {c.a};", "Total Time Elapsed < 0;"], []))
        rules.append(rule(f"P:condition_value B {k}", GLOBAL, [f"Global.gk == {c.b};", long], []))
    return Part(rules=rules)


# Pairs a tick of P:entity_pair, as measured in game (see PRICES).
ENTITY_PAIR_DOSE = 9


def _entity_pair() -> list[str]:
    return ['Create HUD Text(Null, Custom String("e"), Null, Null, Right, 99, Color(White), Color(White), '
            "Color(White), None, Default Visibility);", "Destroy HUD Text(Last Text ID);"]


# Texts that P:reevaluation keeps alive: below the 128-text limit, with
# room for the harness's own report texts.
REEVAL_TEXTS = 100
# Terms of each of the three sums its re-evaluated string formats.
REEVAL_TERMS = 11


def _reevaluation(c: Codes, reps: int) -> Part:
    # The same texts in A and B, made when the block starts; B's string is
    # re-evaluated every tick, A's not. Below the map, seen by nobody's eye
    # but visible to all, so the game cannot skip them as hidden.
    term = sum_of("Total Time Elapsed", REEVAL_TERMS)

    def texts(reevaluation: str) -> list[str]:
        return ["Destroy All In-World Text;", f"For Global Variable(i9, 0, {reps}, 1);",
                f'Create In-World Text(All Players(All Teams), Custom String("{{0}} {{1}} {{2}}", {term}, {term}, '
                f"{term}), Vector(0, -500, 0), 1, Do Not Clip, {reevaluation}, Color(White), Default Visibility);",
                "End;"]

    return Part(on_a=texts("None"), on_b=texts("String"), end=["Destroy All In-World Text;"], vars=["i9"])


PRICES = [
    Exp("P:action", "calibration", "B: Global.x = 1   A: nothing (same loop)",
        ab_loop("P:action", [], ["Global.x = 1;"]), prior=0.3, lo=64,
        extra=(("value", 1),)),
    Exp("P:value", "calibration", "B: x = a + b + a + b + a   A: x = a   (8 values more)",
        ab_loop("P:value", ["Global.x = Global.a;"],
                ["Global.x = Global.a + Global.b + Global.a + Global.b + Global.a;"]), unit=8, prior=0.1, lo=32),
    Exp("P:custom_string", "calibration", 'B: x = Custom String("{0}", a)   A: x = a',
        ab_loop("P:custom_string", ["Global.x = Global.a;"], ['Global.x = Custom String("{0}", Global.a);']),
        prior=2.2, lo=16, extra=(("value", 4),)),
    Exp("P:call_subroutine", "calibration", "B: Call Subroutine(an empty subroutine)   A: nothing",
        ab_loop("P:call_subroutine", [], ["Call Subroutine(se);"]), prior=0.5, lo=32, extra=(("action", 1),)),
    Exp("P:start_rule", "calibration", "B: Start Rule(an empty subroutine, Restart Rule)   A: nothing",
        ab_loop("P:start_rule", [], ["Start Rule(sr, Restart Rule);"]), prior=1.0, lo=16, hi=500,
        extra=(("action", 1), ("value", 1))),
    Exp("P:raycast", "calibration", "B: x = Ray Cast Hit Position(p0, p1, Null, Null, False), 4 m down   A: x = p0",
        ab_loop("P:raycast", ["Global.x = Global.p0;"],
                ["Global.x = Ray Cast Hit Position(Global.p0, Global.p1, Null, Null, False);"]),
        prior=2.0, lo=8, hi=500, extra=(("value", 5),)),
    Exp("P:array_element", "calibration", "B: x = Filtered Array(arr, element > 10), 20 elements   A: x = arr",
        ab_loop("P:array_element", ["Global.x = Global.arr;"],
                ["Global.x = Filtered Array(Global.arr, Current Array Element > 10);"]), unit=20, prior=0.2, lo=8,
        extra=(("value", 81 / 20),)),
    # No P:nearest_walkable: one Nearest Walkable Position takes about a
    # whole tick (1 a second: average load 143; 4 a second: 255), and the
    # game closed the server at 4 a tick (probe.py walkable, 2026-12-01).
    # A fixed dose: n=9 a tick, the dose of the published +22.6 (2026-12-01,
    # docs/qualification/v0.9.0.md). The first guess sized it at n=96, which
    # averaged 222 in game and was stopped by the load guard; see
    # docs/qualification/errata-entity-pair-dose.md.
    Exp("P:entity_pair", "calibration", "B: Create HUD Text (seen by nobody) and Destroy HUD Text   A: nothing",
        ab_loop("P:entity_pair", [], _entity_pair()), prior=3.0, lo=ENTITY_PAIR_DOSE, hi=ENTITY_PAIR_DOSE,
        extra=(("action", 2), ("value", 19), ("custom_string", 1))),
    # S6: what a living entity keeps evaluating, priced per re-evaluated
    # value (`reevaluation`, not a surcharge: no generic value besides). A
    # unit is one text's string: a Custom String of three sums of 11
    # terms, 65 values a tick by the simulator's count (`overrust cost`),
    # with one custom_string surcharge (1/65 a unit).
    Exp("P:reevaluation", "calibration",
        f"B: {REEVAL_TEXTS} in-world texts re-evaluating a string of 3 sums of {REEVAL_TERMS} terms   "
        "A: the same texts, not re-evaluated",
        _reevaluation, unit=65, prior=0.1, lo=REEVAL_TEXTS, hi=REEVAL_TEXTS,
        extra=(("custom_string", 1 / 65),)),
    Exp("P:condition_check", "calibration",
        "B: 4 bots in team 1, where Each Player rules check `Total Time Elapsed < 0`   A: the bots in team 2",
        _condition_check, unit=BOTS, prior=0.6, lo=25, hi=150, extra=(("condition_value", 4),)),
    Exp("P:condition_value", "calibration",
        f"B: gate, then a sum of {TERMS} Total Time Elapsed < 0   A: gate, then Total Time Elapsed < 0",
        _condition_value, unit=2 * TERMS - 2, prior=0.1, lo=25, hi=90),
]


# ------------------------------------------------------------ controls and condition checks


def _team(c: Codes, reps: int) -> Part:
    return Part(on_a=bots("Team 2"), on_b=bots("Team 1"), end=NO_BOTS)


def _a18_rules() -> list[str]:
    long = f"({sum_of('Global.c18', TERMS)}) == -1;"
    rules = [rule(f"A18 {k}", GLOBAL, ["Global.g18 == 1;", long], []) for k in range(100)]
    rules.append(rule("A19 same value", GLOBAL, ["Global.w18 == 1;"],
                      ["Global.c18 = 0;", "Wait(0.016, Ignore Condition);", "Loop If Condition Is True;"]))
    rules.append(rule("A19 new value", GLOBAL, ["Global.w18 == 2;"],
                      ["Global.c18 += 1;", "Wait(0.016, Ignore Condition);", "Loop If Condition Is True;"]))
    return rules


SHARED: dict[str, Callable[[], list[str]]] = {"a18": _a18_rules}


def _a18(write: int) -> Callable[[Codes, int], Part]:
    def build(c: Codes, reps: int) -> Part:
        off = ["Global.g18 = 0;", "Global.w18 = 0;", "Global.c18 = 0;"]
        return Part(on_a=off, on_b=["Global.g18 = 1;", f"Global.w18 = {write};"], end=off, shared=["a18"])

    return build


def _s12(c: Codes, reps: int) -> Part:
    rules = [rule(f"S12 gated {k}", GLOBAL, ["Global.g12 == 1;", EXPENSIVE_GLOBAL + ";"], []) for k in range(50)]
    return Part(rules=rules, on_a=["Global.g12 = 0;"], on_b=["Global.g12 = 1;"], end=["Global.g12 = 0;"])


def _s14(c: Codes, reps: int) -> Part:
    rules = [rule(f"S14 ana {k}", each_player("Team 2", "Ana"), [EXPENSIVE_PLAYER + ";"], []) for k in range(50)]
    return Part(rules=rules, on_a=bots("Team 2", "Zenyatta"), on_b=bots("Team 2", "Ana"), end=NO_BOTS)


def _a20(c: Codes, reps: int) -> Part:
    bot = "First Of(Global.bots)"
    above = "Global.m20"
    rules = [
        rule("A20 driver", GLOBAL, [f"Global.gk == {c.r};"], [
            "Global.h20 -= 1;",
            "If(Global.h20 <= 0);",
            "Global.s20 = 1 - Global.s20;",
            "Global.t20 += Global.s20;",
            f"Teleport({bot}, If-Then-Else(Global.s20 == 1, Global.hi20, Global.lo20));",
            "Global.h20 = Global.hold20[Global.q20 % 10];",
            "Global.q20 += 1;",
            "End;",
            "Wait(0.016, Ignore Condition);",
            "Loop If Condition Is True;",
        ]),
        rule("A20 Position Of", GLOBAL, [f"Global.gk == {c.r};", f"X Component Of(Position Of({bot})) > {above};"],
             ["Global.p20 += 1;"]),
        rule("A20 Update Every Frame", GLOBAL,
             [f"Global.gk == {c.r};", f"X Component Of(Update Every Frame(Position Of({bot}))) > {above};"],
             ["Global.u20 += 1;"]),
        rule("A20 raycast", GLOBAL, [f"Global.gk == {c.r};",
                                     f"X Component Of(Ray Cast Hit Position(Position Of({bot}) + Vector(0, 2, 0), "
                                     f"Position Of({bot}) - Vector(0, 2, 0), Null, Null, False)) > {above};"],
             ["Global.r20 += 1;"]),
    ]
    begin = [
        "Global.lo20 = Nearest Walkable Position(Position Of(Host Player) + Vector(-1.5, 0, 6));",
        "Global.hi20 = Nearest Walkable Position(Position Of(Host Player) + Vector(1.5, 0, 6));",
        "Global.m20 = (X Component Of(Global.lo20) + X Component Of(Global.hi20)) / 2;",
        "Global.hold20 = Array(1, 2, 1, 3, 1, 1, 4, 2, 1, 3);",
        *bots("Opposite Team Of(Team Of(Host Player))", n=1),
    ]
    bstart = ["Global.t20 = 0;", "Global.p20 = 0;", "Global.u20 = 0;", "Global.r20 = 0;", "Global.h20 = 1;",
              "Global.s20 = 0;"]
    slot = "Global.hk * 8 + Global.hb * 4"
    bend = [f"Global.bm[{slot}] = Global.t20;", f"Global.bm[{slot} + 1] = Global.p20;",
            f"Global.bm[{slot} + 2] = Global.u20;", f"Global.bm[{slot} + 3] = Global.r20;",
            "Global.nv[Global.hk] = Global.hb * 4 + 4;"]
    return Part(rules=rules, begin=begin, bstart=bstart, bend=bend, end=NO_BOTS)


CHECKS = [
    Exp("X:team", "calibration", "B: 4 bots in team 1   A: the same bots in team 2 (control for P:condition_check)",
        _team),
    Exp("A18", "calibration", f"B: 100 rules on a global that never changes ({TERMS} terms)   A: the same rules gated off",
        _a18(0)),
    Exp("A19s", "calibration", "B: as A18, the global written with the same value every tick   A: gated off",
        _a18(1)),
    Exp("A19n", "calibration", "B: as A18, the global written with a new value every tick   A: gated off",
        _a18(2)),
    Exp("A20", "calibration",
        "a bot jumps 3 m left and right; rises seen by rules on Position Of, Update Every Frame and a raycast",
        _a20, behaviour=True),
    Exp("S12", "calibration", "B: 50 rules' first condition true (gate open)   A: gate closed", _s12),
    Exp("S13", "calibration", "B: 4 Zenyatta bots   A: no bots",
        lambda c, r: Part(on_a=NO_BOTS, on_b=bots("Team 2"), end=NO_BOTS)),
    Exp("S14", "calibration", "B: 4 Ana bots, 50 Each Player rules for Ana   A: 4 Zenyatta bots", _s14),
]


# ------------------------------------------------------------ optimisations


def _o3(c: Codes, reps: int) -> Part:
    # Before: an Each Player rule of team 1 for every hero, with a hero
    # condition. After: the hero in the event filter (team 2 here, so the
    # bots can be moved under one form or the other). The other
    # experiments keep their bots in team 2.
    rules = []
    for k in range(reps):
        rules.append(rule(f"O3 condition {k}", each_player("Team 1"), ["Hero Of(Event Player) == Hero(Ana);"], []))
        rules.append(rule(f"O3 filter {k}", each_player("Team 2", "Ana"), [], []))
    return Part(rules=rules, on_a=bots("Team 1"), on_b=bots("Team 2"), end=NO_BOTS)


def _o4(c: Codes, reps: int) -> Part:
    # A runs once for each of the five players (host and four bots), B once.
    body = ["Global.x = Global.a + Global.b;"]
    rules = [loop_rule("O4 A", c.a, body, reps, event=each_player()), loop_rule("O4 B", c.b, body, reps)]
    return Part(rules=rules, begin=bots("Team 2"), end=NO_BOTS)


def _o8(c: Codes, reps: int) -> Part:
    def texts(reevaluation: str) -> list[str]:
        return ["Destroy All In-World Text;", f"For Global Variable(i8, 0, {reps}, 1);",
                'Create In-World Text(All Players(All Teams), Custom String("O8"), Vector(0, -500, 0), 1, '
                f"Do Not Clip, {reevaluation}, Color(White), Default Visibility);", "End;"]

    return Part(on_a=texts("Visible To Position and String"), on_b=texts("Visible To"),
                end=["Destroy All In-World Text;"], vars=["i8"])


EXPENSIVE_AND = "Count Of(Filtered Array(Global.arr, Current Array Element > 10)) > 100"
O6_LOOP = ["Global.cnt6 = 0;", "For Global Variable(j6, 0, 20, 1);", "If(Global.arr[Global.j6] > 10);",
           "Global.cnt6 += 1;", "End;", "End;"]
WHOLE_EXPERIMENT_BOTS = {"begin": bots("Team 2"), "end": NO_BOTS}
O7_ISSUE = ["Start Scaling Player(Global.bots, 1, True);",
            "Start Accelerating(Global.bots, Vector(0, 0, 0), 0, 0, To World, Direction Rate and Max Speed);"]

OPTIMISATIONS = [
    Exp("O2", "optimisations", "A: x = (expensive && zero)   B: x = (zero && expensive)",
        ab_loop("O2", [f"Global.x = ({EXPENSIVE_AND}) && Global.zero;"],
                [f"Global.x = Global.zero && ({EXPENSIVE_AND});"]), unit=1, prior=4.0, lo=8, hi=500),
    Exp("O3", "optimisations", "A: bots under Each Player rules with Hero Of(Event Player) == Hero(Ana)   "
        "B: the same bots under rules filtered to Ana", _o3, unit=BOTS, prior=0.6, lo=25, hi=90),
    Exp("X:team", "optimisations", "B: 4 bots in team 1   A: the same bots in team 2 (control for O3)", _team),
    Exp("O4", "optimisations", "A: an Each Player rule (host and 4 bots) that uses no player value   B: one global rule",
        _o4, unit=BOTS, prior=0.6, lo=16, hi=500),
    Exp("O6", "optimisations", "A: a For loop counts elements > 10 of 20   B: Count Of(Filtered Array(...))",
        ab_loop("O6", O6_LOOP, ["Global.cnt6 = Count Of(Filtered Array(Global.arr, Current Array Element > 10));"]),
        prior=40, lo=4, hi=200),
    Exp("O7", "optimisations",
        "A: Start Scaling Player and Start Accelerating re-issued on 4 bots   B: issued once, same loop",
        # 8 re-issues every 4 ticks, fixed: the game closed the server at 8
        # (and 136) every tick, at an average load of about 125, below the
        # guard's cap; 8 every 4 ticks ran in two sessions (2026-12-01).
        ab_loop("O7", O7_ISSUE, [], on_b=O7_ISSUE, wait=0.064, **WHOLE_EXPERIMENT_BOTS),
        unit=0.25, prior=2.4, lo=8, hi=8),
    Exp("O8", "optimisations", "A: 60 in-world texts re-evaluating constant position and string   B: Visible To only",
        _o8, lo=60, hi=60),
    Exp("O9", "optimisations", "A: Filtered Array(All Players, Is Alive)   B: All Living Players (5 players)",
        ab_loop("O9", ["Global.x = Filtered Array(All Players(All Teams), Is Alive(Current Array Element));"],
                ["Global.x = All Living Players(All Teams);"], **WHOLE_EXPERIMENT_BOTS), prior=1.0, lo=16, hi=500),
    Exp("O10", "optimisations", "A: Inspector recording on   B: off; both append to an array every repetition",
        ab_loop("O10", ["Modify Global Variable(ar10, Append To Array, Global.i);"],
                ["Modify Global Variable(ar10, Append To Array, Global.i);"], post=["Global.ar10 = Empty Array;"],
                on_a=["Enable Inspector Recording;"], on_b=["Disable Inspector Recording;"],
                end=["<inspector default>", "Global.ar10 = Empty Array;"]), prior=0.5, lo=32, hi=500),
]

# ------------------------------------------------------------ load sitting 2 (S7b)
#
# What the S7a refit (verify/load/refit.py, docs/design/simulator-fidelity.md)
# could not separate from the figures of 2026-12-01, each a contrast the
# first sittings never made. Read through the simulated work of every paste
# (load_series.rs), not through `extra`: no load2 experiment is a price on
# its own, the refit prices them all together.

ARR2_ROWS = 10
LONG = 500  # elements of the long array of L2:append_long
SHORT = 10


def _condition_value_terms(terms: int) -> Callable[[Codes, int], Part]:
    # P:condition_value with another length of sum: whether a condition's
    # cost grows linearly with its values.
    def build(c: Codes, reps: int) -> Part:
        long = f"({sum_of('Total Time Elapsed', terms)}) < 0;"
        rules = []
        for k in range(reps):
            rules.append(rule(f"L2:condition_value_{terms} A {k}", GLOBAL,
                              [f"Global.gk == {c.a};", "Total Time Elapsed < 0;"], []))
            rules.append(rule(f"L2:condition_value_{terms} B {k}", GLOBAL, [f"Global.gk == {c.b};", long], []))
        return Part(rules=rules)

    return build


CHECKS_FEW = 20  # team 1's rules; team 2 has five times as many
CONDITIONS_EACH = 5


def _checks_values(c: Codes, reps: int) -> Part:
    # The same condition values, in few rules or in many. Each Player rules
    # exist for a player only while it is in their team (P:condition_check's
    # mechanism): team 1 has 20 rules of five conditions (four true, the
    # last false), team 2 100 rules of one. With the 4 bots in team 1 (A)
    # or team 2 (B), B makes four times A's rule checks with the same
    # condition values. Every condition reads Total Time Elapsed, so each
    # rule is re-checked every tick under any model. X:team is the control.
    true = ["Total Time Elapsed > 0;"] * (CONDITIONS_EACH - 1)
    rules = [rule(f"L2:checks_values few {k}", each_player("Team 1"), [*true, "Total Time Elapsed < 0;"], [])
             for k in range(CHECKS_FEW)]
    rules += [rule(f"L2:checks_values many {k}", each_player("Team 2"), ["Total Time Elapsed < 0;"], [])
              for k in range(CHECKS_FEW * CONDITIONS_EACH)]
    return Part(rules=rules, on_a=bots("Team 1"), on_b=bots("Team 2"), end=NO_BOTS)


def _s12_form(id_: str, second: str) -> Callable[[Codes, int], Part]:
    # S12 again with another second condition, on globals nothing writes
    # while the gate is open. S12's own form (Distance Between of Vectors)
    # showed +6.9 in game; A18's (a sum of globals) nothing.
    def build(c: Codes, reps: int) -> Part:
        rules = [rule(f"{id_} gated {k}", GLOBAL, ["Global.g12 == 1;", second + ";"], []) for k in range(50)]
        return Part(rules=rules, on_a=["Global.g12 = 0;"], on_b=["Global.g12 = 1;"], end=["Global.g12 = 0;"],
                    vars=["c12"])

    return build


ARR2 = ["Global.arr2 = Array(" + ", ".join(["Global.arr"] * ARR2_ROWS) + ");"]


def _append_long(c: Codes, reps: int) -> Part:
    # Append one element and remove it again, on a long array (B) or a short
    # one (A): whether an array operation costs by the array's length.
    def fill(var: str, n: int) -> list[str]:
        return [f"Global.{var} = Empty Array;", f"For Global Variable(j2, 0, {n}, 1);",
                f"Modify Global Variable({var}, Append To Array, Global.j2);", "End;"]

    def body(var: str, n: int) -> list[str]:
        return [f"Modify Global Variable({var}, Append To Array, Global.a);",
                f"Modify Global Variable({var}, Remove From Array By Index, {n});"]

    rules = [loop_rule("L2:append_long A", c.a, body("arrS", SHORT), reps),
             loop_rule("L2:append_long B", c.b, body("arrL", LONG), reps)]
    return Part(rules=rules, begin=fill("arrS", SHORT) + fill("arrL", LONG),
                end=["Global.arrS = Empty Array;", "Global.arrL = Empty Array;"], vars=["arrS", "arrL", "j2"])


LOAD2 = [
    Exp("L2:action_value", "load2", "B: x = a; y = b   A: x = a + b   (one action more, one value less)",
        ab_loop("L2:action_value", ["Global.x = Global.a + Global.b;"], ["Global.x = Global.a;", "Global.y = Global.b;"],
                vars=["y"]),
        prior=0.1, lo=64),
    Exp("L2:condition_value_5", "load2",
        "B: gate, then a sum of 5 Total Time Elapsed < 0   A: gate, then Total Time Elapsed < 0",
        _condition_value_terms(5), unit=2 * 5 - 2, prior=0.1, lo=25, hi=90),
    Exp("L2:condition_value_21", "load2",
        "B: gate, then a sum of 21 Total Time Elapsed < 0   A: gate, then Total Time Elapsed < 0",
        _condition_value_terms(21), unit=2 * 21 - 2, prior=0.1, lo=25, hi=90),
    Exp("L2:checks_values", "load2",
        f"B: 4 bots under {CHECKS_FEW * CONDITIONS_EACH} Each Player rules of 1 condition   A: under {CHECKS_FEW} "
        f"of {CONDITIONS_EACH} (the same condition values, five times the rule checks)", _checks_values),
    # A third copy of X:team (calibration and optimisations have one each):
    # the same experiment, so parse.BY_ID and SESSIONS_OF resolve it to the
    # calibration one, and refit.differences checks that their work agrees.
    Exp("X:team", "load2", "B: 4 bots in team 1   A: the same bots in team 2 (control for L2:checks_values)", _team),
    Exp("L2:S12_sum", "load2", f"as S12, the second condition a sum of {TERMS} globals never written (A18's form)",
        _s12_form("L2:S12_sum", f"({sum_of('Global.c12', TERMS)}) == -1")),
    Exp("L2:S12_vector", "load2", "as S12, the second condition Vector(a, 2, 3) == Vector(4, 5, 6)",
        _s12_form("L2:S12_vector", "Vector(Global.a, 2, 3) == Vector(4, 5, 6)")),
    Exp("L2:S12_distance", "load2", "as S12, the second condition Distance Between(p0, p1) == -1",
        _s12_form("L2:S12_distance", "Distance Between(Global.p0, Global.p1) == -1")),
    Exp("L2:reissue_2", "load2", "as O7 with 2 re-issues every 4 ticks (O7: 8)",
        ab_loop("L2:reissue_2", O7_ISSUE, [], on_b=O7_ISSUE, wait=0.064, **WHOLE_EXPERIMENT_BOTS),
        unit=0.25, lo=2, hi=2),
    Exp("L2:reissue_4", "load2", "as O7 with 4 re-issues every 4 ticks (O7: 8)",
        ab_loop("L2:reissue_4", O7_ISSUE, [], on_b=O7_ISSUE, wait=0.064, **WHOLE_EXPERIMENT_BOTS),
        unit=0.25, lo=4, hi=4),
    Exp("L2:bots_2", "load2", "B: 2 Zenyatta bots   A: no bots (S13 has 4)",
        lambda c, r: Part(on_a=NO_BOTS, on_b=bots("Team 2", n=2), end=NO_BOTS)),
    Exp("L2:index_read", "load2", "B: x = arr[7]   A: x = a",
        ab_loop("L2:index_read", ["Global.x = Global.a;"], ["Global.x = Global.arr[7];"]), prior=0.1, lo=32),
    Exp("L2:index_read2", "load2", f"B: x = arr2[3][7] ({ARR2_ROWS} rows of 20)   A: x = a",
        ab_loop("L2:index_read2", ["Global.x = Global.a;"], ["Global.x = Global.arr2[3][7];"], begin=ARR2,
                end=["Global.arr2 = Empty Array;"], vars=["arr2"]), prior=0.1, lo=32),
    Exp("L2:index_write", "load2", "B: arr[7] = a   A: x = a",
        ab_loop("L2:index_write", ["Global.x = Global.a;"], ["Global.arr[7] = Global.a;"]), prior=0.1, lo=32),
    Exp("L2:index_write2", "load2",
        "B: arr2[3][7] = a, as OverRust writes it (t2 = arr2[3]; t2[7] = a; arr2[3] = t2)   A: x = a",
        ab_loop("L2:index_write2", ["Global.x = Global.a;"],
                ["Global.t2 = Global.arr2[3];", "Global.t2[7] = Global.a;", "Global.arr2[3] = Global.t2;"],
                begin=ARR2, end=["Global.arr2 = Empty Array;"], vars=["arr2", "t2"]), prior=0.3, lo=16, hi=200),
    Exp("L2:append_long", "load2",
        f"B: append to and remove from an array of {LONG}   A: the same on an array of {SHORT}",
        # Fixed and small: if the game's cost grows with the length, 16 a
        # tick already touch 8,000 elements.
        _append_long, lo=16, hi=16),
]

# Re-run in load sitting 2 (verify/GUIDE.md row 8) and decoded with it:
# P:reevaluation's first figure, a second session of S12, S13 and O7.
LOAD2_RERUNS = ("P:reevaluation", "S12", "S13", "O7")

EXPERIMENTS: list[Exp] = PRICES + CHECKS + OPTIMISATIONS + LOAD2
SESSIONS = ("calibration", "optimisations", "load2")

# Variables the experiments use (besides the harness's own).
EXPERIMENT_VARS = ["x", "a", "b", "zero", "arr", "p0", "p1", "p2", LOOP_VAR, "bots", "bwant", "bt", "bh", "bj",
                   "g12", "g18", "w18", "c18", "lo20", "hi20", "m20", "hold20", "h20", "s20", "t20", "q20",
                   "p20", "u20", "r20", "cnt6", "j6", "ar10"]


def session(name: str) -> list[Exp]:
    return [e for e in EXPERIMENTS if e.session == name]


def uses_bots(e: Exp) -> bool:
    """Whether the experiment's hooks create bots."""
    part = e.build(Codes(0), e.lo)
    hooks = part.begin + part.on_a + part.on_b + part.on_r + part.bstart
    return any(line.startswith("Global.bwant = ") for line in hooks)


def noise_group(e: Exp) -> str:
    """The experiments whose pair differences share one noise: `bots`
    (bots created, moved or replaced: their own noise) and `loops` (the
    rest, O8's in-world texts included)."""
    return "bots" if uses_bots(e) else "loops"
