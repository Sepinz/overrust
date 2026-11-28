"""Generates the server-load calibration mode and decodes its results.

The Workshop editor counts elements; the running game reports its own
load through `Server Load`, `Server Load Average` and `Server Load Peak`.
This mode measures that load while one workload at a time runs, so that
OverRust's simulated work can be calibrated against what the server
actually spends. Every workload repeats one construct N times per tick in
a `For` loop. Stage S1 is the loop alone, so the cost of a construct is
its stage's load minus S1's, per iteration per second.

Three stages test how the game treats rule conditions, the largest share
of simulated work in most modes:

* S12 opens a gate that 50 rules check first, before an expensive second
  condition. If the game stops at the first false condition, the load
  rises only in S12; if it evaluates every condition, it is the same in
  every stage.
* S13 creates four Zenyatta bots, S14 four Ana bots instead. 50
  `Each Player` rules for Ana bots with one expensive condition exist, so
  S14 minus S13 is the cost of checking 200 rule instances' conditions,
  if the game checks them every tick.

Usage:
  python verify/runtime/gen.py                         write runtime.ow
  python verify/runtime/gen.py decode M0 M1 ... M14    decode the means
"""

from __future__ import annotations

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
NL = "\n"
TAB = "\t"

# Iterations of the construct per tick (62.5 ticks a second).
N = 100
TICKS_PER_SECOND = 62.5
# Rules in each condition group.
GROUP = 50
# Samples of `Server Load` per stage, one every SAMPLE_GAP seconds, after
# WARMUP seconds.
WARMUP = 4
SAMPLES = 16
SAMPLE_GAP = 0.25

EXPENSIVE_GLOBAL = (
    "Distance Between(Vector(Global.a, 2, 3), Vector(4, 5, 6))"
    " + Distance Between(Vector(Global.b, 5, 4), Vector(1, 2, 3)) == -1"
)
EXPENSIVE_PLAYER = (
    "Distance Between(Position Of(Event Player), Vector(1, 2, 3))"
    " + Distance Between(Position Of(Event Player), Vector(3, 2, 1)) == -1"
)

# (label, construct lines inside the loop, setup lines before the stage)
STAGES: list[tuple[str, list[str], list[str]]] = [
    ("idle", [], []),
    ("empty loop", ["<loop>"], []),
    ("x = 1", ["Global.x = 1;"], []),
    ("x = a + b", ["Global.x = Global.a + Global.b;"], []),
    ("x = a+b+a+b+a", ["Global.x = Global.a + Global.b + Global.a + Global.b + Global.a;"], []),
    ("call empty subroutine", ["Call Subroutine(s);"], []),
    ("If a == b / End", ["If(Global.a == Global.b);", "End;"], []),
    ("custom string", ['Global.x = Custom String("{0}", Global.a);'], []),
    ("distance between", ["Global.x = Distance Between(Vector(1, 2, 3), Vector(4, 5, 6));"], []),
    (
        "filter all players",
        ["Global.x = Filtered Array(All Players(All Teams), Is Alive(Current Array Element));"],
        [],
    ),
    ("count of all players", ["Global.x = Count Of(All Players(All Teams));"], []),
    ("x = a (array of 10)", ["Global.x = Global.arr;"], ["Global.arr = Array(1, 2, 3, 4, 5, 6, 7, 8, 9, 10);"]),
    ("conditions: gate open", [], ["Global.gate = 1;"]),
    ("4 Zenyatta bots", [], ["Global.gate = 0;"] + [
        f"Create Dummy Bot(Hero(Zenyatta), Team 2, {s}, Position Of(Host Player) + Vector({2 * s}, 0, 3), Vector(0, 0, 1));"
        for s in range(1, 5)
    ]),
    ("4 Ana bots", [], ["Destroy All Dummy Bots;", "Wait(1, Ignore Condition);"] + [
        f"Create Dummy Bot(Hero(Ana), Team 2, {s}, Position Of(Host Player) + Vector({2 * s}, 0, 3), Vector(0, 0, 1));"
        for s in range(1, 5)
    ]),
]

SETTINGS = """settings
{
\tmain
\t{
\t\tDescription: "OverRust server-load calibration. Wait about 2 minutes without moving, then send a screenshot."
\t}
\tmodes
\t{
\t\tSkirmish
\t\t{
\t\t}
\t\tGeneral
\t\t{
\t\t\tGame Mode Start: Immediately
\t\t}
\t}
}
"""

VARIABLES = """variables
{
\tglobal:
\t\t0: stage
\t\t1: a
\t\t2: b
\t\t3: x
\t\t4: i
\t\t5: j
\t\t6: sum
\t\t7: mean
\t\t8: avg
\t\t9: peak
\t\t10: gate
\t\t11: arr
}

subroutines
{
\t0: s
}
"""


def rule(name: str, event: list[str], conditions: list[str], actions: list[str]) -> str:
    out = f'rule("{name}")' + NL + "{" + NL + TAB + "event" + NL + TAB + "{" + NL
    out += "".join(TAB * 2 + e + NL for e in event) + TAB + "}" + NL
    if conditions:
        out += NL + TAB + "conditions" + NL + TAB + "{" + NL
        out += "".join(TAB * 2 + c + NL for c in conditions) + TAB + "}" + NL
    if actions:
        out += NL + TAB + "actions" + NL + TAB + "{" + NL
        depth = 2
        for a in actions:
            if a in ("End;",):
                depth -= 1
            out += TAB * depth + a + NL
            if a.startswith(("For Global Variable", "If(", "While(")):
                depth += 1
        out += TAB + "}" + NL
    return out + "}" + NL


def workload(k: int, label: str, body: list[str]) -> str:
    inner = [] if body == ["<loop>"] else body
    actions = [f"For Global Variable(i, 0, {N}, 1);", *inner, "End;",
               "Wait(0.016, Ignore Condition);", "Loop If Condition Is True;"]
    return rule(f"load S{k}: {label}", ["Ongoing - Global;"], [f"Global.stage == {k};"], actions)


def main_rule() -> str:
    a = [
        "Disable Built-In Game Mode Completion;",
        "Global.a = 3;",
        "Global.b = 4;",
        "Global.mean = Empty Array;",
        "Global.avg = Empty Array;",
        "Global.peak = Empty Array;",
        "Wait Until(Is Alive(Host Player), 99999);",
        "Create HUD Text(All Players(All Teams), Custom String(\"OverRust server-load calibration   stage {0} of {1}\", "
        f"Global.stage, {len(STAGES) - 1}), Custom String(\"keep still for about 2 minutes, then take a screenshot\"), "
        "Null, Top, 0, Color(White), Color(Yellow), Color(White), Visible To and String, Default Visibility);",
    ]
    for k, (label, _, setup) in enumerate(STAGES):
        a += [f"Global.stage = {k};", *setup, f"Wait({WARMUP}, Ignore Condition);", "Global.sum = 0;",
              f"For Global Variable(j, 0, {SAMPLES}, 1);", f"Wait({SAMPLE_GAP}, Ignore Condition);",
              "Global.sum += Server Load;", "End;",
              f"Global.mean[{k}] = Global.sum / {SAMPLES};",
              f"Global.avg[{k}] = Server Load Average;",
              f"Global.peak[{k}] = Server Load Peak;",
              "Create HUD Text(All Players(All Teams), Null, Null, Custom String(\"S{0} "
              f"{label}   mean {{1}}   avg {{2}}\", {k}, Global.mean[{k}], Global.avg[{k}]), Left, {k}, "
              "Color(White), Color(White), Color(Sky Blue), Visible To and String, Default Visibility);"]
    a += ["Global.stage = 99;", "Destroy All Dummy Bots;",
          "Create HUD Text(All Players(All Teams), Custom String(\"done: please send a screenshot\"), Null, Null, "
          "Top, 1, Color(Green), Color(White), Color(White), Visible To and String, Default Visibility);"]
    return rule("OverRust runtime calibration", ["Ongoing - Global;"], [], a)


def program() -> str:
    parts = [SETTINGS, VARIABLES, rule("s", ["Subroutine;", "s;"], [], []), main_rule()]
    parts += [workload(k, label, body) for k, (label, body, _) in enumerate(STAGES) if body]
    for g in range(GROUP):
        parts.append(rule(f"gated {g}", ["Ongoing - Global;"], ["Global.gate == 1;", EXPENSIVE_GLOBAL + ";"], []))
    for g in range(GROUP):
        parts.append(rule(f"ana {g}", ["Ongoing - Each Player;", "Team 2;", "Ana;"], [EXPENSIVE_PLAYER + ";"], []))
    return NL.join(parts)


def decode(means: list[float]) -> None:
    if len(means) != len(STAGES):
        sys.exit(f"expected {len(STAGES)} numbers (S0 to S{len(STAGES) - 1}), got {len(means)}")
    per_second = N * TICKS_PER_SECOND
    loop = means[1]
    print(f"idle load {means[0]:.2f}, loop of {N} per tick {loop:.2f}")
    print(f"{'construct':24} {'load':>7} {'over loop':>10} {'per 1000/s':>11} {'vs x = 1':>9}")
    unit = (means[2] - loop) / per_second * 1000 or float("nan")
    for k in range(2, 12):
        d = means[k] - loop
        cost = d / per_second * 1000
        print(f"{STAGES[k][0]:24} {means[k]:7.2f} {d:10.2f} {cost:11.3f} {cost / unit:9.2f}")
    print(f"loop overhead per 1000 iterations/s: {(loop - means[0]) / per_second * 1000:.3f}")
    gate = means[12] - means[11]
    print(f"gate open (S12 - S11): {gate:+.2f}  -> "
          + ("conditions stop at the first false one" if gate > 0.5 else "no sign of stopping at the first false condition (or below noise)"))
    bots = means[14] - means[13]
    print(f"200 Ana rule instances (S14 - S13): {bots:+.2f}  -> "
          + ("conditions are checked every tick" if bots > 0.5 else "no measurable cost of checking conditions (or below noise)"))


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "decode":
        decode([float(x) for x in sys.argv[2:]])
    else:
        (HERE / "runtime.ow").write_text(program(), encoding="utf-8", newline="\n")
        print(f"wrote runtime.ow: {len(STAGES)} stages, about {len(STAGES) * (WARMUP + SAMPLES * SAMPLE_GAP + 1):.0f} s")
