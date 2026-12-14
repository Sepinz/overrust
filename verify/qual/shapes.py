"""Programs round that of round 3, finding 1: what a subroutine is decides what its names mean.

A subroutine reads a player variable without naming a player ("In a player rule, a bare player variable
means the event player's", docs/language.md), so the program is right as long as only player rules run
it. `valid` says so; a program a global initialiser also reaches may be refused, but must be refused or
compiled in the end. Tests are kept apart from the mode."""

import random
from dataclasses import dataclass

READS = ["let a = scores.len();", "let a = kills;", "let a = kills * 2 + total;", "let a = spot.x * 2;",
         "let a = scores[0];", "let a = scores.sum();", "let a = scores.filter(|x| x > 1).len();",
         "let a = [kills, total][0];", "let s = spot;\n    let a = s.x;", "let mut a = 0;\n    for x in scores {\n"
         "        a += x;\n    }", "let mut a = 1;\n    if kills > 2 {\n        let q = kills;\n        a = q * q;\n    }",
         "let mut a = 1;\n    match kills {\n        1 => {\n            a = kills + 1;\n        }\n"
         "        _ => {\n        }\n    }", "let a = total * 2;", "let a = aim;\n    let a = kills;"]
USES = ["total = a * a;", "total += a;", "total = a * a;\n    kills = a;", "total = a + scores.len();"]
DECLS = ["struct Spot { x: Number, y: Number }", "global ready: Number;", "global total: Number;",
         "player kills: Number = 3;", "player scores: [Number] = [1, 2, 3];", "player spot: Spot = Spot { x: 1, y: 2 };",
         "player aim: Player;"]
EVENTS = ["died", "each_player", "joined", "took_damage", "final_blow", "left"]


@dataclass
class Shape:
    files: dict         # the mode, without a test
    tests: list         # lists of lines, each one test
    valid: bool
    declared: set


def shape(seed):
    r = random.Random(f"shape/{seed}")
    parts = []
    for i in range(r.randint(1, 3)):
        lines = ["#[subroutine]", f"fn s{i}() {{", "    " + r.choice(READS)]
        if r.random() < 0.7:
            lines.append(f"    wait({r.choice([0.1, 1])});")
        param = r.random() < 0.3
        if param:
            lines[1] = f"fn s{i}(n: Number) {{"
        lines.append("    " + r.choice(USES) + (" total += n;" if param else ""))
        if i and r.random() < 0.4:
            lines.append(f"    s{i - 1}({parts[i - 1][1]});")
        parts.append((lines, "3" if param else ""))
    if len(parts) > 1 and r.random() < 0.4:         # mutual recursion, ended by a global
        parts[0][0].append("    if total < 0 {")
        parts[0][0].append(f"        s1({parts[1][1]});")
        parts[0][0].append("    }")
        if not any("s0(" in x for x in parts[1][0][1:]):
            parts[1][0].append(f"    s0({parts[0][1]});")
    out = [*DECLS, *[x for lines, _ in parts for x in [*lines, "}"]]]
    calls = [f"s{i}({arg});" for i, (_, arg) in enumerate(parts)]
    act = ["struct Act { v: Number }", "impl Act {", "    fn go(self) {", f"        {calls[-1]}", "    }", "}"]
    helper = ["fn helper() -> Number {", f"    {calls[-1]}", "    return 1;", "}"]
    outer = ["#[subroutine]", "fn outer() {", f"    {calls[0]}", "}"]
    ways = [*calls, "(Act { v: 1 }).go();", "let h = helper();\n    total += h;", "outer();"]
    seen = r.sample(EVENTS[:-1], r.randint(1, 2))
    if r.random() < 0.3:
        seen = [*seen, "left"] if r.random() < 0.6 else ["left"]
    rules = [(e, r.choice(ways)) for e in seen]
    # A subroutine nobody runs is nobody's: reading a bare player variable there is rightly an error.
    ran = {i for _, way in rules for i in reached(way, parts)}
    rules += [("each_player", calls[i]) for i in range(len(parts)) if i not in ran]
    out += [*act, *helper, *(outer if any("outer" in way for _, way in rules) else [])]
    if not any("outer" in way for _, way in rules):
        ways.pop()
    for i, (e, way) in enumerate(rules):
        out += [f'rule "{e} {i}" on {e}(team: All, player: All) {{', "    " + way, "}"]
    valid = True
    if r.random() < 0.15:
        out.append("player warm: Number = helper();")
    if r.random() < 0.15:
        out.append("global cold: Number = helper();")
        valid = False
    tests = []
    for i in range(r.randint(1, 3)):
        tests.append(["#[test]", f"fn checks_{i}() {{", "    " + r.choice(ways), "    assert(total == total);", "}"])
    names = {"ready", "total", "kills", "scores", "spot", "spot_x", "spot_y", "aim", "warm", "cold"}
    return Shape({"main.ovr": "\n".join(out) + "\n"}, tests, valid, names)


def reached(way, parts):
    """The subroutines a call runs, itself or through others."""
    last = len(parts) - 1
    todo = [last] if "go" in way or "helper" in way else [0] if "outer" in way else [int(way[1])]
    seen = set()
    while todo:
        i = todo.pop()
        if i not in seen:
            seen.add(i)
            todo += [j for j in range(len(parts)) if any(x.strip().startswith(f"s{j}(") for x in parts[i][0])]
    return seen
