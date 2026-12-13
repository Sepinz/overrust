"""Probes by kind (sitting of 2026-12-12), imported by gen.py.

One rule per paste, its condition never true (nothing runs), dominated by
one kind of thing, each in two sizes: about 40 and 85 KB by the current
model, so the slope is read and not one point. `cost` is the model's bytes
for one repeat of the line (crates/overrust-workshop/src/rule_size.rs).
The model is calibrated mainly on number-heavy rules; these pastes are the
other kinds, to be read before the model is refitted.
"""

from __future__ import annotations

import hashlib

GLOBAL = "Ongoing - Global;"
EACH = "Ongoing - Each Player;\n\t\tAll;\n\t\tAll;"


def arr(item: str, k: int = 20) -> str:
    return "Global.a = Array(" + ", ".join([item] * k) + ");"


def words(n: int) -> str:
    unit = "abcdefghij klmnopqrst uvwxyz "
    return (unit * (n // len(unit) + 1))[:n]


# (id, what it measures, event, line, model bytes of one line)
KINDS = [
    ("refg", "global variable reads, 20 per action", GLOBAL, arr("Global.b"), 20 * 10 + 19 + 10 + 30),
    ("refp", "player variable reads, 20 `Event Player.x` per action", EACH, arr("Event Player.x"), 20 * 29 + 19 + 10 + 30),
    ("acts", "many small actions, `Disable Inspector Recording`", GLOBAL, "Disable Inspector Recording;", 30),
    ("vals", "value calls, 20 `Null` per action", GLOBAL, arr("Null"), 21 * 19 + 10 + 30),
    ("lits", "enum literals, 20 `Hero(Ana)` per action", GLOBAL, arr("Hero(Ana)"), 21 * 19 + 20 * 30 + 10 + 30),
    ("strs", "short strings, a 4-character Custom String per action", GLOBAL,
     'Global.a = Custom String("' + words(4) + '");', 4 * 19 + 10 + 4 + 10 + 30),
    ("strl", "long strings, a 128-character Custom String per action", GLOBAL,
     'Global.a = Custom String("' + words(128) + '");', 4 * 19 + 10 + 128 + 10 + 30),
    ("deep", "deep nesting, 12 nested Add per action", GLOBAL,
     "Global.a = " + "Add(" * 12 + "Global.b" + ", 1)" * 12 + ";", 12 * 19 + 12 * 31 + 20 + 30),
    ("cmt", "action comments, a 60-character comment per action (the model ignores comments)", GLOBAL,
     '"' + words(60) + '"\n\t\tGlobal.a = 1;', 71 + 60),
    ("dact", "disabled actions, `disabled Global.a = 1;`", GLOBAL, "disabled Global.a = 1;", 71),
]
SIZES = [("a", 40), ("b", 85)]


def count_for(kb: float, cost: float) -> int:
    return round(kb * 1000 / cost)


def rule_text(pid: str, event: str, line: str, n: int, disabled_conditions: int = 0) -> str:
    s = 'rule("size %s")\n{\n\tevent\n\t{\n\t\t%s\n\t}\n\n' % (pid, event)
    s += "\tconditions\n\t{\n\t\tGlobal.never == 1;\n"
    s += "\t\tdisabled Global.b == 1;\n" * disabled_conditions
    s += "\t}\n\n\tactions\n\t{\n"
    s += ("\t\t" + line + "\n") * n
    s += "\t}\n}\n"
    return s


def kind_pastes(settings: str) -> dict[str, tuple[str, str, float]]:
    """name -> (text, what it measures, the model's KB)."""
    out = {}
    for kid, what, event, line, cost in KINDS:
        for sz, kb in SIZES:
            n = count_for(kb, cost)
            pid = f"k-{kid}-{sz}"
            text = settings % {"id": pid, "what": f"{what}, {n} times"}
            out[pid + ".ow"] = (text + rule_text(pid, event, line, n), f"{what}; {n} times", n * cost / 1000)
    for sz, kb in SIZES:
        n = count_for(kb, 120)
        pid = f"k-dcond-{sz}"
        text = settings % {"id": pid, "what": f"{n} disabled conditions"}
        out[pid + ".ow"] = (text + rule_text(pid, GLOBAL, "Global.a = 1;", 1, n), f"disabled conditions, the model ignores them; {n}", n * 0.12)
    text = settings % {"id": "k-empty", "what": "an empty rule, the fixed cost of a rule"}
    text += 'rule("size k-empty")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n}\n'
    out["k-empty.ow"] = (text, "an empty rule (the fixed cost of a rule; expect 0 to 1 KB)", 0.0)
    return out


def manifest(shape_pastes: dict[str, str], kinds: dict[str, tuple[str, str, float]]) -> str:
    rows = ["name\tsha256\tsized_kb\twhat it measures"]
    for name, body in shape_pastes.items():
        rows.append(f"{name}\t{hashlib.sha256(body.encode()).hexdigest()}\t-\tnumber-heavy shape probe (question 8)")
    for name, (body, what, kb) in kinds.items():
        rows.append(f"{name}\t{hashlib.sha256(body.encode()).hexdigest()}\t{kb:.1f}\t{what}")
    return "\n".join(rows) + "\n"


# Narrower probes (k2), after the readings of 2026-12-12 (k-* all read): the
# cost of a global variable read, of a bare subroutine name and of a player
# variable read, each at sizes the game should accept (10 to 50 KB by the
# model fitted to those readings, not to the old model of the k-* sizes).
# The refused k-refg and k-refp-b pastes gave no figure. Import k-empty.ow
# between pastes: after a "CUSTOM GAME SETTINGS TOO LARGE" the next import
# fails the same way, whatever its size (see README.md).
FIT = {"global": 37.5, "player": 30.8, "ref": 34.4, "value": 16.2, "step": 9.6}
K2 = [
    # (id, what, event, line, model bytes of one line, sizes in KB)
    ("refg", "global variable reads, 20 per action", GLOBAL, arr("Global.b"),
     20 * FIT["global"] + FIT["value"] + FIT["ref"] + FIT["step"], (10, 25, 50)),
    ("refp", "player variable reads, 20 `Event Player.x` per action", EACH, arr("Event Player.x"),
     20 * (FIT["player"] + FIT["value"]) + FIT["value"] + FIT["ref"] + FIT["step"], (20, 40)),
    ("refs", "bare subroutine names, `Call Subroutine(sub)`", GLOBAL, "Call Subroutine(sub);",
     FIT["ref"] + FIT["step"], (20, 50)),
]


def kind2_pastes(settings: str) -> dict[str, tuple[str, str, float]]:
    out = {}
    for kid, what, event, line, cost, sizes in K2:
        for letter, kb in zip("abc", sizes):
            n = count_for(kb, cost)
            pid = f"k2-{kid}-{letter}"
            text = settings % {"id": pid, "what": f"{what}, {n} times"}
            if kid == "refs":
                text += "subroutines\n{\n\t0: sub\n}\n\n"
                body = rule_text(pid, event, line, n)
                body += 'rule("sub")\n{\n\tevent\n\t{\n\t\tSubroutine;\n\t\tsub;\n\t}\n}\n'
            else:
                body = rule_text(pid, event, line, n)
            out[pid + ".ow"] = (text + body, f"{what}; {n} times", n * cost / 1000)
    return out


def manifest2(pastes: dict[str, tuple[str, str, float]]) -> str:
    rows = ["name\tsha256\tsized_kb\twhat it measures"]
    for name, (body, what, kb) in pastes.items():
        rows.append(f"{name}\t{hashlib.sha256(body.encode()).hexdigest()}\t{kb:.1f}\t{what}")
    return "\n".join(rows) + "\n"
