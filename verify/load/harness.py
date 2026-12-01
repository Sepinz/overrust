"""The load harness v2: the rules around the experiments.

One main rule runs the session: a baseline block (the harness alone),
every experiment's blocks, and a second baseline block. A block lasts
`block` seconds. `Server Load Average` (an average over the last 2 s) is
sampled every 2 s; the first `drop` samples of a block are dropped, so the
kept samples start 4 s after the switch: the first 2 s window holds the
switch itself (bots joining, rules starting), and the second guards
against the game's average lagging behind its window. The kept samples
are adjacent 2 s windows, so the block mean is the load over the last
16 s of the block. `bf` records, per block, the first kept sample minus
the mean of the others: a settle diagnostic for the Inspector (a block
still settling shows a large `bf`).

Every block starts by running its kind's `apply` hook, also when the
kind is the same as the block before (B then B): bots are destroyed and
created again, texts re-created, so A and B blocks pay the same
switching cost. The hooks are idempotent: applied twice with the same
kind they leave the same state.

The session runs on one map (wtext.MAP) and, after the countdown, forces
the host to Soldier: 76, so that sessions can be compared.

The screen shows everything in the left column, in small text, so that
nothing sits under the game's own banners at the top: four status lines
(what runs, the time left, the bots and the view, the highest load seen),
the baseline line and one line per experiment with its block means (or,
after pressing Interact, the spread of each block's samples: max - min).
HUD texts are created once per change and never re-evaluated, so the
harness's own steady load is the same in every block.

The highest-load line is a diagnostic: the game closes a server whose
Workshop load it judges excessive, and on 2026-12-01 it did so at
readouts far below any steady level (start-up transients grow with the
number of rules). It shows the highest `Server Load Peak` and `Server
Load Average` since the measurement started, and the highest peak before
it (the start-up), sampled every quarter second by a rule whose cost is
the same in every block.
"""

from __future__ import annotations

from dataclasses import dataclass, field

from experiments import Codes, EXPERIMENT_VARS, Exp, Part, SHARED
from wtext import GLOBAL, cstr, one_decimal, rule, settings, subroutine, variables

PATTERN = [1, 2, 2, 1, 1, 2, 2, 1]  # A B B A A B B A
RUN_BLOCKS = 2  # blocks of a behaviour experiment
SLOTS = 8  # numbers per experiment line
SAMPLE = 2  # seconds between samples (the window of Server Load Average)

HARNESS_VARS = ["gk", "exp", "kind", "fk", "fb", "bf", "hk", "hb", "hj", "dk", "view", "halt", "guard", "last", "peak", "sum",
                "cnt", "mn", "mx", "mean", "left", "tb", "nbl", "phase", "names", "isr", "pat", "kn", "bm", "bs",
                "nv", "dd", "hl", "hid", "tid", "baseid", "bpos", "mxp", "mxa", "sup", "base", "nbase", "sa", "na", "sb", "nb", "lg", "lt"]
SUBROUTINES = ["se", "sr", "apply", "begin", "bstart", "bend", "endx", "draw", "top"]


@dataclass(frozen=True)
class Options:
    session: str = "calibration"
    block: int = 20
    drop: int = 2
    target: float = 20.0
    cap: float = 180.0
    inspector: bool = False
    prices: dict[str, float] = field(default_factory=dict)

    @property
    def samples(self) -> int:
        return self.block // SAMPLE


@dataclass(frozen=True)
class Planned:
    exp: Exp
    reps: int
    part: Part

    @property
    def label(self) -> str:
        if self.exp.behaviour:
            return f"{self.exp.id} true/pos/uef/ray"
        if self.exp.unit and self.exp.prior:
            return f"{self.exp.id} n={self.exp.per_tick(self.reps):g}"
        return self.exp.id

    @property
    def blocks(self) -> int:
        return RUN_BLOCKS if self.exp.behaviour else len(PATTERN)


def plan(exps: list[Exp], opts: Options) -> list[Planned]:
    from experiments import round_reps

    out = []
    for k, e in enumerate(exps):
        key = e.id.split(":", 1)[1] if e.id.startswith("P:") else e.id
        reps = e.reps(opts.target, opts.prices.get(key))
        if e.lo != e.hi and e.prior:
            reps = max(e.lo, min(e.hi, round_reps(reps)))
        out.append(Planned(e, reps, e.build(Codes(k), reps)))
    return out


def seconds(planned: list[Planned], opts: Options) -> float:
    """Length of the session after the countdown, in seconds."""
    blocks = 2 + sum(p.blocks for p in planned)
    waits = 0
    for p in planned:
        waits += any("bwant" in a for a in p.part.begin)
        # Every block runs its kind's hook.
        waits += p.blocks * any("bwant" in a for a in p.part.on_a + p.part.on_b)
    return blocks * opts.block + waits * 0.5 + 1


# ------------------------------------------------------------ the main rule


def sample_block(opts: Options, nblocks: str) -> list[str]:
    """Waits one block, sampling the load; leaves its mean in `mean` and
    the spread of its kept samples in `mx - mn`. Stops the experiment if
    the load passes the cap."""
    return [
        "Modify Global Variable(lg, Append To Array, Global.gk);",
        "Modify Global Variable(lt, Append To Array, Round To Integer(Total Time Elapsed, To Nearest));",
        "Global.sum = 0;", "Global.cnt = 0;", "Global.mn = 9999;", "Global.mx = -9999;",
        "Global.tb -= 1;",
        f"For Global Variable(hj, 0, {opts.samples}, 1);",
        f"Wait({SAMPLE}, Ignore Condition);",
        "Global.last = Server Load Average;",
        "Global.peak = Server Load Peak;",
        f"If(Global.hj >= {opts.drop});",
        "If(Global.cnt == 0);", "Global.fk = Global.last;", "End;",
        "Global.sum += Global.last;", "Global.cnt += 1;",
        "Global.mn = Min(Global.mn, Global.last);", "Global.mx = Max(Global.mx, Global.last);",
        "End;",
        f"Global.left = {opts.block} - {SAMPLE} * (Global.hj + 1);",
        f"If(Global.kind != 0 && (Global.last > {opts.cap:g} || Global.guard == 1));",
        "Global.halt = 1;", "Global.hl[Global.hk] = 1;", "Global.gk = -1;", "Global.kind = 0;",
        "Call Subroutine(endx);",
        f"Global.tb -= {nblocks} - Global.hb - 1;",
        "Break;",
        "End;",
        "Call Subroutine(top);",
        "End;",
        "Global.mean = Global.sum / Global.cnt;",
        "Global.fb = If-Then-Else(Global.cnt > 1, Global.fk - (Global.sum - Global.fk) / (Global.cnt - 1), 0);",
    ]


BOT_SNIPPET = [
    "If(Global.bwant > 0);",
    "Wait(0.5, Ignore Condition);",
    "For Global Variable(bj, 0, 5, 1);",
    "If(Count Of(Global.bots) < Global.bwant && Players In Slot(Global.bj, Global.bt) == Null);",
    "Create Dummy Bot(Global.bh, Global.bt, Global.bj, Global.bpos[Global.bj], Vector(0, 0, 1));",
    "Modify Global Variable(bots, Append To Array, Last Created Entity);",
    "End;",
    "End;",
    "Set Status(Global.bots, Null, Invincible, 9999);",
    "Global.bwant = 0;",
    "End;",
]


def baseline_block(opts: Options, index: int) -> list[str]:
    return [
        "Global.exp = -1;", "Global.kind = 0;", "Global.gk = -1;", "Global.hb = 0;", "Global.nbl = 1;",
        *sample_block(opts, "1"),
        f"Global.base[{index}] = Global.mean;", f"Global.base[{index + 2}] = Global.mx - Global.mn;",
        f"Global.nbase = {index + 1};", "Global.dk = -1;", "Call Subroutine(draw);",
    ]


def experiment_loop(opts: Options, n: int) -> list[str]:
    nblocks = f"If-Then-Else(Global.isr[Global.hk], {RUN_BLOCKS}, {len(PATTERN)})"
    return [
        f"For Global Variable(hk, 0, {n}, 1);",
        "Global.exp = Global.hk;", "Global.halt = 0;", "Global.guard = 0;",
        "Global.sa = 0;", "Global.na = 0;", "Global.sb = 0;", "Global.nb = 0;",
        f"Global.nbl = {nblocks};",
        "Call Subroutine(begin);",
        "For Global Variable(hb, 0, Global.nbl, 1);",
        "If(Global.halt == 0);",
        "Global.kind = If-Then-Else(Global.isr[Global.hk], 3, Global.pat[Global.hb]);",
        "Global.gk = Global.hk * 4 + Global.kind;",
        "Call Subroutine(apply);",
        *BOT_SNIPPET,
        "Call Subroutine(bstart);",
        *sample_block(opts, "Global.nbl"),
        "If(Global.kind == 1 || Global.kind == 2);",
        f"Global.bm[Global.hk * {SLOTS} + Global.hb] = Global.mean;",
        f"Global.bs[Global.hk * {SLOTS} + Global.hb] = Global.mx - Global.mn;",
        f"Global.bf[Global.hk * {SLOTS} + Global.hb] = Global.fb;",
        "End;",
        "If(Global.kind == 1);", "Global.sa += Global.mean;", "Global.na += 1;", "End;",
        "If(Global.kind == 2);", "Global.sb += Global.mean;", "Global.nb += 1;", "End;",
        "If(Global.na > 0 && Global.nb > 0);",
        "Global.dd[Global.hk] = Global.sb / Global.nb - Global.sa / Global.na;",
        "End;",
        "Global.nv[Global.hk] = Global.hb + 1;",
        "Call Subroutine(bend);",
        "Global.dk = Global.hk;", "Call Subroutine(draw);",
        "End;",
        "End;",
        "Global.kind = 0;", "Global.gk = -1;",
        "Call Subroutine(endx);",
        "End;",
    ]


def main_rule(planned: list[Planned], opts: Options) -> str:
    n = len(planned)
    total_blocks = 2 + sum(p.blocks for p in planned)
    a: list[str] = ["Disable Built-In Game Mode Completion;"]
    if not opts.inspector:
        a.append("Disable Inspector Recording;")
    a += ["Global.a = 3;", "Global.b = 4;", "Global.zero = 0;",
          "Global.arr = Array(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20);",
          f"Global.pat = Array({', '.join(map(str, PATTERN))});",
          "Global.bots = Empty Array;", "Global.lg = Empty Array;", "Global.lt = Empty Array;",
          "Global.tid = Array(-1, -1, -1, -1, -1);", "Global.baseid = -1;",
          "Global.names = Empty Array;", "Global.isr = Empty Array;", "Global.kn = Empty Array;"]
    for name in ("baseline", "A", "B", "run"):
        a.append(f"Modify Global Variable(kn, Append To Array, {cstr(name)});")
    for p in planned:
        a.append(f"Modify Global Variable(names, Append To Array, {cstr(p.label)});")
        a.append(f"Modify Global Variable(isr, Append To Array, {int(p.exp.behaviour)});")
    a += [f"For Global Variable(dk, 0, {n}, 1);", "Global.hid[Global.dk] = -1;", "Global.nv[Global.dk] = 0;",
          "End;",
          "Global.phase = 0;", "Global.left = -1;", "Call Subroutine(top);",
          # Has Spawned: rules run during hero select, where the host may count
          # as alive and outside a spawn room (sitting of 2026-12-01).
          "Wait Until(Has Spawned(Host Player) && Is Alive(Host Player) && !Is In Spawn Room(Host Player), 99999);",
          "For Global Variable(hj, 0, 10, 1);", "Global.left = 10 - Global.hj;", "Call Subroutine(top);",
          "Wait(1, Ignore Condition);", "End;",
          "Start Forcing Player To Be Hero(Host Player, Hero(Soldier: 76));",
          "Wait(1, Ignore Condition);",
          "Global.p0 = Position Of(Host Player) + Vector(0, 1.5, 0);",
          "Global.p1 = Global.p0 + Vector(0, -4, 0);",
          "Global.p2 = Global.p0 + Vector(1, 3, 1);",
          # Where bots stand, found once and spread out: one Nearest Walkable
          # Position saturates its tick (peak 255), and a burst of 8 closed
          # the server (probe.py walkable, 2026-12-01).
          "Global.bpos = Empty Array;",
          "For Global Variable(bj, 0, 5, 1);",
          "Global.bpos[Global.bj] = Nearest Walkable Position(Position Of(Host Player) + Vector(Global.bj * 2 - 4, 0, 5));",
          "Wait(0.5, Ignore Condition);", "End;",
          f"Global.tb = {total_blocks};", "Global.phase = 1;",
          f"For Global Variable(dk, -1, {n}, 1);", "Call Subroutine(draw);", "End;",
          *baseline_block(opts, 0),
          *experiment_loop(opts, n),
          *baseline_block(opts, 1),
          "Destroy All Dummy Bots;",
          "Global.phase = 2;", "Call Subroutine(top);"]
    if not opts.inspector:
        a += ["Enable Inspector Recording;", "Global.bm = Global.bm;", "Global.bs = Global.bs;", "Global.bf = Global.bf;",
              "Global.base = Global.base;", "Global.names = Global.names;", "Global.lg = Global.lg;",
              "Global.lt = Global.lt;"]
    return rule(f"OverRust load harness v2: {opts.session}", GLOBAL, [], a)


# ------------------------------------------------------------ the screen


def _value(j: int) -> str:
    """Slot `j` of line `dk`: a block mean, or its spread in the spread view."""
    index = f"Global.dk * {SLOTS} + {j}"
    pick = f"If-Then-Else(Global.view == 0, Global.bm[{index}], Global.bs[{index}])"
    return f"If-Then-Else(Global.nv[Global.dk] > {j}, {one_decimal(pick)}, {cstr('-')})"


def experiment_line() -> str:
    v = [_value(j) for j in range(SLOTS)]
    d = (f"If-Then-Else(Global.hl[Global.dk] == 1, {cstr('STOPPED')}, "
         f"{one_decimal('Global.dd[Global.dk]')})")
    first = cstr("| {0} {1} {2}", v[0], v[1], cstr("{0} {1}", v[2], v[3]))
    second = cstr("| {0} {1} {2}", v[4], v[5], cstr("{0} {1} | d {2}", v[6], v[7], d))
    return cstr("{0} {1} {2}", "Global.names[Global.dk]", first, second)


def baseline_line() -> str:
    def v(j: int) -> str:
        pick = f"If-Then-Else(Global.view == 0, Global.base[{j}], Global.base[{j + 2}])"
        return f"If-Then-Else(Global.nbase > {j}, {one_decimal(pick)}, {cstr('-')})"

    view = f"If-Then-Else(Global.view == 0, {cstr('means')}, {cstr('spread: max - min')})"
    return cstr("baseline | {0} | {1}   ({2})", v(0), v(1), view)


def hud(text: str, where: str, sort: str, color: str = "Color(White)") -> str:
    return (f"Create HUD Text(All Players(All Teams), Null, Null, {text}, {where}, {sort}, Color(White), "
            f"Color(White), {color}, None, Default Visibility);")


TOP_LINES = 5  # status lines above the baseline line


def draw_sub(n: int) -> str:
    color = "If-Then-Else(Global.hl[Global.dk] == 1, Color(Red), Color(White))"
    line = experiment_line()
    return subroutine("draw", [
        "If(Global.dk < 0);",
        "If(Global.baseid != -1);", "Destroy HUD Text(Global.baseid);", "End;",
        hud(baseline_line(), "Left", str(TOP_LINES), "Color(Yellow)"),
        "Global.baseid = Last Text ID;",
        "Else;",
        "If(Global.hid[Global.dk] != -1);", "Destroy HUD Text(Global.hid[Global.dk]);", "End;",
        hud(line, "Left", f"Global.dk + {TOP_LINES + 1}", color),
        "Global.hid[Global.dk] = Last Text ID;",
        "End;",
    ])


def top_sub(n: int, opts: Options) -> str:
    """The status lines. The first two sit level with the game clock at
    the top centre, so they stay short (about 45 characters at most)."""
    title = f"OverRust load v2: {opts.session}"
    name = f"If-Then-Else(Global.exp < 0, {cstr('baseline')}, Global.names[Global.exp])"
    where = cstr("{0} ({1} of {2})", name, "Global.exp + 1", str(n))
    block = cstr("{0}: {1}   {2}", cstr("block {0} of {1}", "Global.hb + 1", "Global.nbl"), "Global.kn[Global.kind]",
                 cstr("{0} s left", "Global.left"))
    mins = f"Round To Integer((Global.tb * {opts.block} + Global.left) / 60, Up)"
    loads = cstr("load {0}   peak {1}", one_decimal("Global.last"), one_decimal("Global.peak"))
    status = cstr("about {0} min left   {1}", mins, loads)
    bots = "Count Of(Filtered Array(All Players(All Teams), Is Dummy Bot(Current Array Element)))"
    view = f"If-Then-Else(Global.view == 0, {cstr('the spread')}, {cstr('the means')})"
    hint = cstr("bots {0}   press Interact to show {1}", bots, view)
    countdown = f"If-Then-Else(Global.left < 0, {cstr('waiting')}, {cstr('starting in {0} s', 'Global.left')})"
    highest = cstr("highest load: peak {0}   average {1}   {2}", one_decimal("Global.mxp"), one_decimal("Global.mxa"),
                   cstr("(start-up peak {0})", one_decimal("Global.sup")))

    def line(k: int, text: str, color: str = "Color(White)") -> list[str]:
        """Status line `k`: small text in the left column, above the
        baseline line."""
        return [f"If(Global.tid[{k}] != -1);", f"Destroy HUD Text(Global.tid[{k}]);", "End;",
                f"Create HUD Text(All Players(All Teams), Null, Null, {text}, Left, {k}, Color(White), "
                f"Color(White), {color}, None, Default Visibility);",
                f"Global.tid[{k}] = Last Text ID;"]

    def by_phase(waiting: str, running: str, done: str) -> str:
        return f"If-Then-Else(Global.phase == 0, {waiting}, If-Then-Else(Global.phase == 1, {running}, {done}))"

    return subroutine("top", [
        *line(0, by_phase(cstr(title), where, cstr("done: screenshot, press Interact, screenshot")),
              "Color(Yellow)"),
        *line(1, by_phase(cstr("step out of the spawn room, stand still"), block,
                          cstr("one screenshot per view; send both"))),
        *line(2, by_phase(countdown, status, cstr(title))),
        *line(3, hint, "Color(Sky Blue)"),
        *line(4, highest),
    ])


def maxima_rule(opts: Options) -> str:
    """The highest load seen: before the measurement (`sup`, the start-up)
    and since it started (`mxp`, `mxa`). Shown by `top`; never drawn
    here, so its cost is the same in every block.

    Also the fast guard: four times a second, an experiment block whose
    average load passes the cap is stopped at once (`gk = -1` ends its
    loops; the average, as bot changes spike the peak), and `guard` tells
    the sampler to give the experiment up. The sampler alone looks every
    2 s. The guard cannot save a construct that saturates the server at
    once: that starves every rule, this one included (Nearest Walkable
    Position at 16 a tick, 2026-12-01). Such constructs are capped below
    their cliff in experiments.py instead."""
    return rule("harness: highest load", GLOBAL, [], [
        "Wait(0.25, Ignore Condition);",
        "If(Global.phase == 0);",
        "Global.sup = Max(Global.sup, Server Load Peak);",
        "Else If(Global.phase == 1);",
        "Global.mxp = Max(Global.mxp, Server Load Peak);",
        "Global.mxa = Max(Global.mxa, Server Load Average);",
        f"If(Global.kind != 0 && Server Load Average > {opts.cap:g});",
        "Global.gk = -1;", "Global.guard = 1;",
        "End;",
        "End;",
        "Loop;",
    ])


def view_rule(n: int) -> str:
    return rule("harness: Interact switches means / spread", GLOBAL,
                ["Is Button Held(Host Player, Button(Interact)) == True;"],
                ["Global.view = 1 - Global.view;", f"For Global Variable(dk, -1, {n}, 1);",
                 "Call Subroutine(draw);", "End;", "Call Subroutine(top);"])


# ------------------------------------------------------------ hooks


def hook_sub(name: str, planned: list[Planned], pick, key: str, opts: Options) -> str:
    """A subroutine running each experiment's `pick(part)` actions when
    `Global.<key>` equals the value `key` picks for it."""
    default = "Enable Inspector Recording;" if opts.inspector else "Disable Inspector Recording;"
    actions: list[str] = []
    for k, p in enumerate(planned):
        for value, lines in pick(k, p.part):
            if lines:
                lines = [default if line == "<inspector default>" else line for line in lines]
                actions += [f"If(Global.{key} == {value});", *lines, "End;"]
    return subroutine(name, actions)


def hooks(planned: list[Planned], opts: Options) -> list[str]:
    def kinds(k: int, part: Part):
        c = Codes(k)
        return [(c.a, part.on_a), (c.b, part.on_b), (c.r, part.on_r)]

    return [
        hook_sub("apply", planned, kinds, "gk", opts),
        hook_sub("begin", planned, lambda k, part: [(k, part.begin)], "exp", opts),
        hook_sub("bstart", planned, lambda k, part: [(k, part.bstart)], "exp", opts),
        hook_sub("bend", planned, lambda k, part: [(k, part.bend)], "exp", opts),
        hook_sub("endx", planned, lambda k, part: [(k, part.end)], "exp", opts),
    ]


# ------------------------------------------------------------ the paste


def description(opts: Options, minutes: float) -> str:
    return (f"OverRust load harness v2, {opts.session} session, about {minutes:.0f} minutes. "
            "Step out of the spawn room and stand still until the first line says done.")


def program(planned: list[Planned], opts: Options) -> str:
    n = len(planned)
    names = list(HARNESS_VARS) + [v for v in EXPERIMENT_VARS]
    for p in planned:
        names += [v for v in p.part.vars if v not in names]
    shared = sorted({s for p in planned for s in p.part.shared})
    minutes = (seconds(planned, opts) + 15) / 60
    parts = [settings(description(opts, minutes)), variables(names, SUBROUTINES),
             subroutine("se", []), subroutine("sr", []),
             main_rule(planned, opts), view_rule(n), maxima_rule(opts), draw_sub(n), top_sub(n, opts),
             *hooks(planned, opts)]
    for s in shared:
        parts += SHARED[s]()
    for p in planned:
        parts += p.part.rules
    return "\n".join(parts)
