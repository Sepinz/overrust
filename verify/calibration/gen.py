"""Generates the element-count calibration files and decodes the results.

The Workshop editor shows only one number for a whole mode: its element
count. To learn the cost of several constructs from one number, each file
repeats construct 1 once, construct 2 ten times, construct 3 a hundred
times and construct 4 a thousand times. If every construct costs 0 to 9
elements, the digits of (count - empty count) are the four costs. `cal3`
repeats the constructs of `cal1` in the reverse order, which checks the
decoding: both must give the same costs.

Usage:
  python verify/calibration/gen.py                        write cal0..cal5.ow
  python verify/calibration/gen.py decode C0 C1 C2 C3 C4 C5  decode the counts
"""

from __future__ import annotations

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent

NL = "\n"
TAB = "\t"

# name -> (kind, text, cost predicted by OverRust's model). `action` lines go
# in the main rule's actions, `condition` lines in its conditions, `rule`
# texts after it.
CONSTRUCTS = {
    "set_global": ("action", "Global.a = Global.b;", 2),
    "set_number": ("action", "Global.a = 7;", 2),
    "set_true": ("action", "Global.a = True;", 1),
    "set_team": ("action", "Global.a = Team 1;", 2),
    # The two Nulls the text leaves out still count.
    "custom_string": ("action", 'Global.a = Custom String("ab {0}", Global.b);', 6),
    # Not `Event Player`: the game refuses it in an `Ongoing - Global` rule
    # ("The 'Event Player' value is not allowed", seen pasting cal2).
    "player_var": ("action", "Global.a = Host Player.b;", 3),
    "if_end": ("action", "If(Global.a == Global.b);" + NL + TAB * 2 + "End;", 7),
    "if_else_end": (
        "action",
        "If(Global.a == Global.b);" + NL + TAB * 2 + "Else;" + NL + TAB * 2 + "End;",
        8,
    ),
    "call_sub": ("action", "Call Subroutine(s);", 1),
    "wait": ("action", "Wait(1, Ignore Condition);", 2),
    "condition": ("condition", "Global.a == Global.b;", 3),
    "empty_rule": (
        "rule",
        NL.join(['rule("x")', "{", TAB + "event", TAB + "{", TAB * 2 + "Ongoing - Global;", TAB + "}", "}", ""]),
        1,
    ),
}

# Constructs of each file, repeated 1, 10, 100 and 1000 times.
FILES = {
    "cal1": ["set_team", "set_true", "set_number", "set_global"],
    # Three constructs only: a thousand `Custom String` (or If / Else / End)
    # actions make the game refuse the paste ("Custom game settings too
    # large", 2026-11-29). `player_var` goes in a file of its own.
    "cal2": ["if_else_end", "custom_string", "if_end"],
    "cal3": ["set_global", "set_number", "set_true", "set_team"],
    "cal4": ["call_sub", "empty_rule", "condition", "wait"],
    "cal5": ["player_var"],
}

# Every file, the empty one included, declares subroutine `s` and has an
# empty subroutine rule, so `Call Subroutine(s)` has something to call.
HEADER = NL.join(
    [
        "variables",
        "{",
        TAB + "global:",
        TAB * 2 + "0: a",
        TAB * 2 + "1: b",
        TAB + "player:",
        TAB * 2 + "0: b",
        "}",
        "",
        "subroutines",
        "{",
        TAB + "0: s",
        "}",
        "",
        'rule("s")',
        "{",
        TAB + "event",
        TAB + "{",
        TAB * 2 + "Subroutine;",
        TAB * 2 + "s;",
        TAB + "}",
        "}",
        "",
        "",
    ]
)


def section(name: str, lines: list[str]) -> str:
    body = NL.join(TAB * 2 + line for line in lines)
    return NL + TAB + name + NL + TAB + "{" + NL + body + NL + TAB + "}" + NL


def program(names: list[str]) -> str:
    parts: dict[str, list[str]] = {"action": [], "condition": [], "rule": []}
    for k, name in enumerate(names):
        kind, text, _ = CONSTRUCTS[name]
        parts[kind].extend([text] * (10**k))
    out = HEADER + 'rule("OverRust element calibration")' + NL + "{" + NL
    out += TAB + "event" + NL + TAB + "{" + NL + TAB * 2 + "Ongoing - Global;" + NL + TAB + "}" + NL
    if parts["condition"]:
        out += section("conditions", parts["condition"])
    if parts["action"]:
        out += section("actions", parts["action"])
    out += "}" + NL
    for r in parts["rule"]:
        out += NL + r
    return out


def write() -> None:
    (HERE / "cal0.ow").write_text(program([]), encoding="utf-8", newline="\n")
    for f, names in FILES.items():
        (HERE / f"{f}.ow").write_text(program(names), encoding="utf-8", newline="\n")
        predicted = sum(CONSTRUCTS[n][2] * 10**k for k, n in enumerate(names))
        print(f"{f}.ow: OverRust predicts empty count + {predicted}")


def decode(counts: list[int]) -> int:
    base = counts[0]
    found: dict[str, list[int]] = {}
    for (f, names), total in zip(FILES.items(), counts[1:]):
        delta = total - base
        digits = [(delta // 10**k) % 10 for k in range(len(names))]
        if delta >= 10 ** len(names) or delta < 0:
            print(f"{f}: delta {delta} does not decode (a construct costs 10 or more?)")
        for name, d in zip(names, digits):
            found.setdefault(name, []).append(d)
    ok = True
    for name, costs in found.items():
        predicted = CONSTRUCTS[name][2]
        agree = len(set(costs)) == 1
        ok &= agree
        mark = "" if costs[0] == predicted else f"   <- OverRust's model says {predicted}"
        print(f"{name:14} {costs[0] if agree else costs}{mark}")
    if not ok:
        print("cal1 and cal3 disagree: the decoding is not reliable")
    return 0 if ok else 1


def main() -> int:
    if len(sys.argv) > 1 and sys.argv[1] == "decode":
        return decode([int(x) for x in sys.argv[2:]])
    write()
    return 0


if __name__ == "__main__":
    sys.exit(main())
