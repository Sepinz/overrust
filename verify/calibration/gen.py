"""Generates the element-count calibration files and decodes the results.

The Workshop editor shows only one number for a whole mode: its element
count. To learn the cost of several constructs from one number, each file
repeats construct 1 once, construct 2 ten times, construct 3 a hundred
times and construct 4 a thousand times. If every construct costs 0 to 9
elements, the digits of (count - empty count) are the four costs. `cal3`
repeats the constructs of `cal1` in the reverse order, which checks the
decoding: both must give the same costs.

Usage:
  python verify/calibration/gen.py                     write cal0..cal3.ow
  python verify/calibration/gen.py decode C0 C1 C2 C3  decode the counts
"""

from __future__ import annotations

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent

# (name, action line, cost predicted by OverRust's model)
CONSTRUCTS = {
    "set_global": ("Global.a = Global.b;", 2),
    "set_number": ("Global.a = 7;", 2),
    "set_true": ("Global.a = True;", 1),
    "set_team": ("Global.a = Team 1;", 2),
    "custom_string": ('Global.a = Custom String("ab {0}", Global.b);', 6),  # the two omitted Nulls count
    "player_var": ("Global.a = Event Player.b;", 3),
    "if_end": ("If(Global.a == Global.b);\n\t\tEnd;", 7),
    "if_else_end": ("If(Global.a == Global.b);\n\t\tElse;\n\t\tEnd;", 8),
}

# Constructs of each file, repeated 1, 10, 100 and 1000 times.
FILES = {
    "cal1": ["set_team", "set_true", "set_number", "set_global"],
    "cal2": ["if_else_end", "if_end", "player_var", "custom_string"],
    "cal3": ["set_global", "set_number", "set_true", "set_team"],
}

HEADER = """variables
{
\tglobal:
\t\t0: a
\t\t1: b
\tplayer:
\t\t0: b
}

rule("OverRust element calibration")
{
\tevent
\t{
\t\tOngoing - Global;
\t}
"""


def program(names: list[str]) -> str:
    lines: list[str] = []
    for k, name in enumerate(names):
        action = CONSTRUCTS[name][0]
        lines.extend([f"\t\t{action}"] * (10**k))
    if not lines:
        return HEADER + "}\n"
    return HEADER + "\n\tactions\n\t{\n" + "\n".join(lines) + "\n\t}\n}\n"


def write() -> None:
    (HERE / "cal0.ow").write_text(program([]), encoding="utf-8", newline="\n")
    for f, names in FILES.items():
        (HERE / f"{f}.ow").write_text(program(names), encoding="utf-8", newline="\n")
        predicted = sum(CONSTRUCTS[n][1] * 10**k for k, n in enumerate(names))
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
        predicted = CONSTRUCTS[name][1]
        agree = len(set(costs)) == 1
        ok &= agree
        mark = "" if costs[0] == predicted else "   <- OverRust's model says " + str(predicted)
        print(f"{name:14} {costs[0] if agree else costs}{mark}")
    if not ok:
        print("cal1 and cal3 disagree: the decoding is not reliable")
    return 0 if ok else 1


def main() -> int:
    if len(sys.argv) > 1 and sys.argv[1] == "decode":
        return decode([int(x) for x in sys.argv[2:6]])
    write()
    return 0


if __name__ == "__main__":
    sys.exit(main())
