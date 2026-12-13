"""Writes the rule-size probes (verify/rulesize/r*.ow).

    python verify/rulesize/gen.py [--check]

The game limits a rule to under 98 KB as it measures it (Script
Diagnostics, "size of largest rule"), and its figure is not the rule's
text: outline.ow's largest rule is 29 KB of text and measured 72 KB. The
model in `crates/overrust-workshop/src/rule_size.rs` has a cost per kind of
value (numbers, value calls, enum literals) fitted to four readings of large
rules, calibrated mainly on number-heavy rules, and guesses for references,
strings and actions. r1 to r14 are number-heavy shapes; the k-*.ow pastes
(kinds.py, with MANIFEST.tsv) are one kind each, in two sizes. Each holds
one big rule that does nothing (its condition is never true), so a paste
needs only to be imported and Script Diagnostics read. Nothing is started.

What to read for each paste: "size of largest rule" (KB), and "total
element count". If a paste is refused ("custom game settings too large"),
note that; the import still applies the rules, so Script Diagnostics can
still be read, as it was on 2026-12-11. The questions and the model's
prediction for each are in docs/design/phase3-work-packages.md (RS1) and
verify/README.md (Rule-size readings).

--check fails if a written paste is out of date.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent

# The model of crates/overrust-workshop/src/rule_size.rs (bytes), used to
# size the ladder; the pastes do not depend on it otherwise.
NUMBER, VALUE, LITERAL, REFERENCE, STEP = 31, 19, 30, 10, 30

SETTINGS = """settings
{
    main {
        Description: "OverRust rule-size probe %(id)s: %(what)s. Import it, open Workshop > Script Diagnostics and read the size of the largest rule. Nothing runs."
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
		2: never
	player:
		0: x
		1: y
}

"""


def numbers(k: int) -> str:
    return "Array(" + ", ".join(str(i % 90 + 10) for i in range(k)) + ")"


def text(n: int) -> str:
    # Plain letters and spaces, no braces or quotes.
    word = "abcdefghij klmnopqrst uvwxyz "
    return (word * (n // len(word) + 1))[:n]


# Each shape: (id, what, conditions, action line, number of actions).
SHAPES: list[tuple[str, str, int, str, int]] = [
    # A number, a reference and an action each: the cost of an action.
    ("r1", "600 actions, each `Global.a = 1`", 0, "Global.a = 1;", 600),
    # No number: references only.
    ("r2", "600 actions, each `Global.a = Global.b`", 0, "Global.a = Global.b;", 600),
    # 20 numbers in an action, and in a fifth of the actions with five
    # times the numbers: what an action costs against a number.
    ("r3", "100 actions, each an Array of 20 numbers", 0,
     "Global.a = " + numbers(20) + ";", 100),
    ("r4", "20 actions, each an Array of 100 numbers", 0,
     "Global.a = " + numbers(100) + ";", 20),
    # Strings: 100 actions of a Custom String of 120 characters.
    ("r5", "100 actions, each `Global.a = Custom String` of 120 characters", 0,
     'Global.a = Custom String("' + text(120) + '");', 100),
    # An enum literal inside a value: Hero(Ana).
    ("r6", "400 actions, each `Global.a = Hero(Ana)`", 0, "Global.a = Hero(Ana);", 400),
    # Conditions: 100 of `Global.b == 1`, one action.
    ("r7", "100 conditions, each `Global.b == 1`", 100, "Global.a = 1;", 1),
]

# A ladder to the limit: the Array(20) action of r3, repeated, sized by the
# model to a figure in KB (the game's reading may differ by a few KB).
LADDER = [("r8", 80), ("r9", 90), ("r10", 94), ("r11", 96), ("r12", 98), ("r13", 100)]

# And the same in enum literals: an Array of 20 Hero(Ana), about 90 KB.
HEROES = ("r14", 90)


def ladder_actions(kb: float, per_action: float) -> int:
    return round(kb * 1000 / per_action)


def paste(pid: str, what: str, conds: int, action: str, n: int) -> str:
    s = SETTINGS % {"id": pid, "what": what}
    s += 'rule("size %s")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n' % pid
    s += "\tconditions\n\t{\n\t\tGlobal.never == 1;\n"
    s += "".join("\t\tGlobal.b == 1;\n" for _ in range(conds))
    s += "\t}\n\n\tactions\n\t{\n"
    s += "".join("\t\t" + action + "\n" for _ in range(n))
    s += "\t}\n}\n"
    return s


def all_pastes() -> dict[str, str]:
    out = {}
    for pid, what, conds, action, n in SHAPES:
        out[pid + ".ow"] = paste(pid, what, conds, action, n)
    act = "Global.a = " + numbers(20) + ";"
    per = 20 * NUMBER + VALUE + REFERENCE + STEP
    for pid, kb in LADDER:
        n = ladder_actions(kb, per)
        out[pid + ".ow"] = paste(pid, f"{n} Array-of-20-numbers actions, about {kb} KB by the model", 0, act, n)
    pid, kb = HEROES
    act = "Global.a = Array(" + ", ".join(["Hero(Ana)"] * 20) + ");"
    per = 21 * VALUE + 20 * LITERAL + REFERENCE + STEP
    n = ladder_actions(kb, per)
    out[pid + ".ow"] = paste(pid, f"{n} Array-of-20-Hero(Ana) actions, about {kb} KB by the model", 0, act, n)
    return out


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    check = ap.parse_args().check
    bad = 0
    sys.path.insert(0, str(HERE))
    import kinds  # noqa: PLC0415

    shapes = all_pastes()
    kind = kinds.kind_pastes(SETTINGS)
    files = dict(shapes)
    files.update({k: v[0] for k, v in kind.items()})
    files["MANIFEST.tsv"] = kinds.manifest(shapes, kind)
    k2 = kinds.kind2_pastes(SETTINGS)
    files.update({k: v[0] for k, v in k2.items()})
    files["MANIFEST-k2.tsv"] = kinds.manifest2(k2)
    for name, body in files.items():
        path = HERE / name
        if check:
            have = path.read_text(encoding="utf-8").replace("\r\n", "\n") if path.exists() else None
            if have != body:
                print(f"out of date: {name}")
                bad += 1
        else:
            path.write_text(body, encoding="utf-8", newline="\n")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
