"""Writes the nesting probes (verify/nesting/*.ow).

    python verify/nesting/gen.py [--check]

The game refused `verify/struct-arrays.ow` ("Cannot nest more than 1 level
for some of the values in this script", 2026-12-09) because an array
function with a per-element argument stood inside that argument of
another. The compiler no longer writes such a program, so these probes are
written here by hand: one small paste per case, because the game refuses a
whole paste on its first bad value. Each paste that imports shows one line
of text, `probe <id>   reads <value>   expected <value>`, which must agree.
What each case decides is in verify/README.md (Nesting probes) and
docs/qualification/phase2-nesting.md.

The values are the ones the simulator gives: a test
(crates/overrust-compiler/tests/nesting_probes.rs) runs every paste in it,
and checks that each one the compiler would refuse is nested and each
control is not. --check fails if a written paste is out of date.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent

A = "Global.a"  # 1 2 3 4 5
B = "Global.b"  # 2 4
R = "Global.r"  # 3 5 2 (a radius per zone)
E = "Current Array Element"
I = "Current Array Index"

# (id, what it decides, where, expression or condition, expected).
# `where`: set (an assignment), if (an If), elif (an Else If), while,
# until (Wait Until), cond (a rule condition), hud (in the text itself).
CASES: list[tuple[str, str, str, str, str]] = [
    # Controls: no function inside another's per-element argument.
    ("c0", "no array function at all", "set", f"Count Of({A})", "5"),
    ("c1", "one function in the array argument of another",
     "set", f"Count Of(Filtered Array(Mapped Array({A}, {I}), {E} > 1))", "3"),
    ("c2", "three functions chained through the array argument",
     "set", f"Count Of(Filtered Array(Filtered Array(Mapped Array({A}, {I} + 1), {E} > 1), {E} < 5))", "3"),
    ("c3", "two functions side by side",
     "set", f"Count Of(Filtered Array({A}, {E} > 1)) + Count Of(Filtered Array({B}, {E} > 2))", "5"),
    # One level inside a per-element argument, by function.
    ("s1", "Filtered Array inside Filtered Array",
     "set", f"Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, {E} > 2)) > 0))", "5"),
    ("s2", "Is True For Any inside Is True For Any",
     "set", f"Is True For Any({A}, Is True For Any({B}, {E} > 3))", "True"),
    ("s3", "Is True For All inside Is True For Any",
     "set", f"Is True For Any({A}, Is True For All({B}, {E} > 1))", "True"),
    ("s4", "Mapped Array inside Mapped Array",
     "set", f"First Of(Mapped Array({A}, Count Of(Mapped Array({B}, {I}))))", "2"),
    ("s5", "Sorted Array inside Sorted Array",
     "set", f"Count Of(Sorted Array({A}, Count Of(Sorted Array({B}, {E}))))", "5"),
    ("s6", "Sorted Array inside Filtered Array",
     "set", f"Count Of(Filtered Array({A}, {E} == Last Of(Sorted Array({B}, {E}))))", "1"),
    ("s7", "the shape the game refused in struct-arrays.ow: Sorted and Mapped Array inside Is True For Any, in an index",
     "set", f"Is True For Any({A}, {R}[Last Of(Sorted Array(Mapped Array({R}, {I}), {R}[{E}]))] == {E})", "True"),
    ("s8", "inside the branch of an If-Then-Else in a per-element argument",
     "set", f"Count Of(Filtered Array({A}, ({E} > 2) ? Is True For Any({B}, {E} > 3) : False))", "3"),
    ("s9", "inside an array index in a per-element argument",
     "set", f"Count Of(Filtered Array({A}, {B}[Count Of(Filtered Array({B}, {E} > 2))] == 4))", "5"),
    ("s10", "inside arithmetic in a Mapped Array",
     "set", f"First Of(Mapped Array({A}, {E} + Count Of(Filtered Array({B}, {E} > 2))))", "2"),
    # Two levels inside a per-element argument.
    ("d1", "Filtered Array, Is True For Any and Filtered Array, each inside the last one's per-element argument",
     "set", f"Count Of(Filtered Array({A}, Is True For Any({B}, Count Of(Filtered Array({A}, {E} > 4)) > 0)))", "5"),
    ("d2", "a function inside the per-element argument, with another in its own array argument",
     "set", f"Count Of(Filtered Array({A}, Count Of(Filtered Array(Mapped Array({B}, {I}), {E} >= 0)) > 0))", "5"),
    ("d3", "Is True For Any three deep",
     "set", f"Is True For Any({A}, Is True For Any({B}, Is True For Any({A}, {E} > 4)))", "True"),
    # A nest in the array argument of another function.
    ("a1", "a nest (one inside a per-element argument) inside the array argument of a Filtered Array",
     "set", f"Count Of(Filtered Array(Filtered Array({A}, Count Of(Filtered Array({B}, {E} > 2)) > 0), {E} > 1))", "4"),
    ("a2", "a nest inside the array argument of a Filtered Array, as a Mapped Array",
     "set", f"Count Of(Filtered Array(Mapped Array({A}, Count Of(Filtered Array({B}, {E} > 2))), {E} > 0))", "5"),
    # The inner function's array argument reads the outer element or index.
    ("r1", "inner array argument reads the outer Current Array Element",
     "set", f"Count Of(Filtered Array({A}, Is True For Any(Array({E}, 9), {E} == 3)))", "1"),
    ("r2", "inner array argument reads the outer Current Array Index",
     "set", f"Count Of(Filtered Array({A}, Is True For Any(Array({I}), {E} == 2)))", "1"),
    # Where the nest stands.
    ("p1", "in a rule condition", "cond",
     f"Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, {E} > 2)) > 0)) == 5", "1"),
    ("p2", "in an If condition", "if", f"Is True For Any({A}, Is True For Any({B}, {E} > 3))", "1"),
    ("p3", "in an Else If condition", "elif", f"Is True For Any({A}, Is True For Any({B}, {E} > 3))", "1"),
    ("p4", "in a While condition", "while",
     f"Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, {E} > 2)) > 0)) < 3", "1"),
    ("p5", "in a Wait Until condition", "until",
     f"Is True For Any({A}, Is True For Any({B}, {E} > 3))", "1"),
    # Values whose declared type is not the one their place takes (no
    # nesting). The game refused t1 (numerics.ow, 2026-12-09) and t4
    # (2026-12-10) and imported a Vector or a String where an array goes and
    # a Number where a Bool goes (render.ow), and t2, t3, t5 to t8, t10 and
    # t11 (2026-12-10); t9 imported but reads 0, not 1 (a Player where an
    # array goes is not a one-element array: a simulator point). The
    # simulator's reading may differ from the game's: only the import is
    # decided.
    ("t1", "a Vector where a Number goes (refused on 2026-12-09)",
     "set", "Absolute Value(Vector(5, 0, 0))", "5"),
    ("t2", "a Bool where a Number goes",
     "set", "Absolute Value(1 == 1)", "1"),
    ("t3", "an array where a Number goes",
     "set", "Absolute Value(Empty Array)", "0"),
    ("t4", "a String where a Number goes",
     "set", "Absolute Value(Custom String(\"5\"))", "0"),
    # Values declared Any are never checked by the compiler's rule, so a
    # vector that reaches a Number place through one is not moved (t5, t6).
    ("t5", "a Vector from Multiply (declared Any) where a Number goes",
     "set", "Absolute Value(Vector(5, 0, 0) * Vector(1, 1, 1))", "5"),
    ("t6", "a Vector from Value In Array (declared Any) where a Number goes",
     "set", "Absolute Value(Array(Vector(5, 0, 0))[0])", "5"),
    # What the compiler leaves alone, by extrapolation from render.ow (an
    # array place took a Vector and a String, a Bool place took a Number):
    # a Number, a Bool and a Player where an array goes, a Number as the
    # condition of an If and of a While.
    ("t7", "a Number where an array goes", "set", f"First Of(Count Of({A}))", "5"),
    ("t8", "a Bool where an array goes", "set", f"First Of(Count Of({A}) > 1)", "True"),
    ("t9", "a Player where an array goes", "set", "Count Of(Host Player)", "1"),
    ("t10", "a Number as the condition of an If", "if", f"Count Of({A})", "1"),
    ("t11", "a Number as the condition of a While", "while", "Absolute Value(Global.ready - 1)", "1"),
    ("p6", "in the text of a HUD, which the game reads again every tick", "hud",
     f"Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, {E} > 2)) > 0))", "5"),
]

SETTINGS = """settings
{
    main {
        Description: "OverRust nesting probe %(id)s: %(what)s. If it imports, one line of text reads the value."
    }
    modes {
        Skirmish {
        }
        General {
            Game Mode Start: Immediately
        }
    }
}

variables
{
	global:
		0: a
		1: b
		2: r
		3: result
		4: ready
}

"""

HUD_ARGS = 'Null, Null, Top, 0, Color(White), Color(White), Color(White), Visible To and String, Default Visibility'


def hud(text: str, *args: str) -> str:
    a = ", ".join((f'Custom String("{text}"', *args)) + ")"
    return f"Create HUD Text(All Players(All Teams), {a}, {HUD_ARGS});"


def rule(name: str, conditions: list[str], actions: list[str]) -> str:
    out = f'rule("{name}")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n'
    if conditions:
        out += "\tconditions\n\t{\n" + "".join(f"\t\t{c};\n" for c in conditions) + "\t}\n\n"
    out += "\tactions\n\t{\n" + "".join(f"\t\t{a}\n" for a in actions) + "\t}\n}\n"
    return out


def paste(case: tuple[str, str, str, str, str]) -> str:
    cid, what, where, expr, expected = case
    setup = rule("setup", [], [
        f"{A} = Array(1, 2, 3, 4, 5);",
        f"{B} = Array(2, 4);",
        f"{R} = Array(3, 5, 2);",
        "Global.ready = 1;",
    ])
    report = hud(f"probe {cid}   reads {{0}}   expected {expected}", "Global.result")
    if where == "set":
        probe = rule("probe", ["Global.ready == 1"], [f"Global.result = {expr};"])
    elif where == "cond":
        probe = rule("probe", ["Global.ready == 1", expr], ["Global.result = 1;"])
    elif where == "if":
        probe = rule("probe", ["Global.ready == 1"],
                     [f"If({expr});", "\tGlobal.result = 1;", "End;"])
    elif where == "elif":
        probe = rule("probe", ["Global.ready == 1"], [
            "If(False);", "\tGlobal.result = 2;", f"Else If({expr});", "\tGlobal.result = 1;", "End;"])
    elif where == "while":
        probe = rule("probe", ["Global.ready == 1"],
                     [f"While({expr});", "\tWait(0.25, Ignore Condition);", "End;", "Global.result = 1;"])
    elif where == "until":
        probe = rule("probe", ["Global.ready == 1"], [f"Wait Until({expr}, 3);", "Global.result = 1;"])
    elif where == "hud":
        probe = rule("probe", ["Global.ready == 1"], [
            hud(f"probe {cid}   reads {{0}}   expected {expected}", expr)])
        report = ""
    else:
        raise ValueError(where)
    head = rule("report", ["Global.ready == 1"], ["Wait(1, Ignore Condition);", report]) if report else ""
    return SETTINGS % {"id": cid, "what": what} + setup + "\n" + probe + ("\n" + head if head else "")


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args(argv)
    stale = []
    for case in CASES:
        path = HERE / f"{case[0]}.ow"
        text = paste(case)
        if args.check:
            have = path.read_text(encoding="utf-8").replace("\r\n", "\n") if path.exists() else ""
            if have != text:
                stale.append(path.name)
            continue
        path.write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {path.name}")
    if stale:
        print(f"out of date: {', '.join(stale)}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
