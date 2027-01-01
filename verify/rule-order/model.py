"""The reference model of the order of rules in a tick, and what it is checked with.

    python verify/rule-order/model.py readings           the model against what the game showed
    python verify/rule-order/model.py write | check      cases.txt from the model; check fails if it is out of date
    python verify/rule-order/model.py play EXE [N] [SEED]  N random programs in EXE's simulator against the model

The model was written from readings in the game alone (e35, e36 and e38.ow;
e22.ow fits), without reading the simulator, and is kept apart from it: if the two
disagree, find out why before changing either; a reading in the game decides.
README.md says what was read and what was not.
"""

from __future__ import annotations

import json
import random
import subprocess
import sys
import tempfile
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import NamedTuple

HERE = Path(__file__).resolve().parent
PLAYERS = 4
TICK = 0.016
CASES = 120
HORIZON = 400  # ticks; every generated program is done long before


class Rule(NamedTuple):
    """`kind`: G global, P each player, S a started subroutine, C a called
    one. It begins when variable `var` is 1, or at once without one."""

    kind: str
    var: int | None
    name: str
    ops: list  # ("log", n) ("wait", ticks) ("set", var) ("start", rule) ("call", rule)


class Turn(NamedTuple):
    """What one pass over the rules of a tick logged."""

    tick: int
    kind: str
    codes: list


def model(rules: list[Rule], players: int = PLAYERS) -> list[Turn]:
    """Each tick, one pass over the player rules, then one over the global
    rules, in list order. A wait that ends, a condition that became true and
    a started subroutine all take their turn at their rule's place. A write
    or start is seen by what comes later in the pass, by the rest in the
    next tick. The entries of player rules are a set (order not read)."""
    called = {r.name: r.ops for r in rules if r.kind == "C"}

    def flat(ops):
        return [y for x in ops for y in (flat(called[x[1]]) if x[0] == "call" else [x])]

    code = {r.name: flat(r.ops) for r in rules}
    written, started, begun = set(), set(), set()
    waiting: dict[str, tuple[int, int]] = {}
    turns = []

    def run(name, at, tick):
        log = []
        for i in range(at, len(code[name])):
            op, x = code[name][i]
            if op == "log":
                log.append(x)
            elif op == "set":
                written.add(x)
            elif op == "start":
                started.add(x)
            else:
                waiting[name] = (i + 1, tick + x)
                break
        return log

    def begins(r, tick):
        if r.kind == "S":
            return r.name in started
        return tick == 0 if r.var is None else r.var in written

    for tick in range(HORIZON):
        for kinds in ("P", "GS"):
            log = []
            for r in (r for r in rules if r.kind in kinds):
                if r.name in waiting:
                    at, due = waiting[r.name]
                    if due <= tick:
                        del waiting[r.name]
                        log += run(r.name, at, tick)
                elif r.name not in begun and begins(r, tick):
                    begun.add(r.name)
                    log += run(r.name, 0, tick)
            if log:
                turns.append(Turn(tick, kinds[0], sorted(log * players) if kinds == "P" else log))
    return [t._replace(tick=t.tick - turns[0].tick) for t in turns]


def program(seed: int) -> tuple[str, list[Rule]]:
    """A random program, and `read` if it keeps to what was read in the game,
    `inferred` if a player rule's write also makes a global rule's condition
    true (taken to run in the same tick)."""
    r = random.Random(seed)
    nv = r.randint(3, 7)
    by_players = {v for v in range(1, nv) if r.random() < 0.35}
    codes = iter(range(1, 1000))
    started: list[int] = []
    called: dict[str, list[str]] = {"G": [], "P": []}

    def log():
        return ("log", next(codes))

    def body(kind, var):
        ops = [log()]
        for _ in range(r.randint(1, 5)):
            x = r.random()
            later = [v for v in range(var + 1, nv) if kind == "G" or v in by_players]
            if x < 0.34:
                ops.append(("wait", r.choice([1, 1, 2, 2, 3, 5])))
            elif x < 0.58 and later:
                ops.append(("set", r.choice(later)))
            elif x < 0.74 and kind == "G" and len(started) < 4:
                ops.append(("start", f"s{len(started)}"))
                started.append(var)
            elif x < 0.88 and called.get(kind):
                ops.append(("call", r.choice(called[kind])))
            ops.append(log())
        return ops

    shared = []
    for kind in "GP":
        for i in range(r.randint(0, 2)):
            shared.append(Rule("C", None, f"c{kind.lower()}{i}", body("C", nv)))
            called[kind].append(shared[-1].name)
    main = [("set", 0), *body("G", 0)]
    rules = []
    for v in range(nv):
        for _ in range(r.choice([0, 1, 1, 2, 3]) if v else r.randint(1, 3)):
            kind = "P" if v not in by_players and r.random() < 0.35 else "G"
            rules.append(Rule(kind, v, f"r{len(rules)}", body(kind, v)))
    i = 0
    while i < len(started):  # a body may start more
        rules.append(Rule("S", None, f"s{i}", body("G", started[i])))
        i += 1
    for v in range(1, nv):
        if r.random() < 0.5:
            main += [("wait", r.choice([1, 2, 4])), ("set", v), log()]
    rules.append(Rule("G", None, "main", main))
    r.shuffle(rules)
    writes = any(op == "set" for x in rules if x.kind == "P" for op, _ in x.ops)
    return ("inferred" if writes else "read"), rules + shared


def readings() -> list[tuple[str, int, list[Rule], list[Turn]]]:
    """readings.txt: `(listing, trials, the paste's rules, what the game showed)`."""
    out = []
    for line in (HERE / "readings.txt").read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#"):
            paste, listing, trials, shown = line.split()
            turns = []
            for group in shown.split("|"):
                tick, codes = group.split(":")
                player = codes.startswith("P")
                turns.append(Turn(int(tick), "P" if player else "G", [40] * len(codes) if player else [int(c) for c in codes]))
            out.append((f"{paste} {listing}", int(trials), paste_rules(paste, listing), turns))
    return out


def paste_rules(paste: str, listing: str) -> list[Rule]:
    """The rules of one case of a paste, a letter each (README.md)."""
    wait, go, begin, chain = ("wait", 10), ("set", 1), ("set", 2), ("set", 3)
    turn = [("log", 1), *([("start", "S")] if "S" in listing else []), ("log", 2)]
    note = {c: ("log", int(c)) for c in "034689"}
    rules = {
        "X": ("G", 0, [wait, go, *turn]),
        "D": ("G", 0, [wait, begin if "Y" in listing else go]),
        "Y": ("G", 2, [go, *turn]),
        "C": ("G", 1, turn),
        "S": ("S", None, [("log", 7)]),
        "N": ("G", 1, [("log", 3), chain]),
        "P": ("P", 1, [("log", 40)]),
        "g": ("G", 0, [wait, ("log", 1)]),
        # Both waits end at one set time. The player rule begins a tick after
        # the write (e36), so its wait is a tick shorter.
        "p": ("P", 0, [("wait", 9), ("log", 40)]),
        "3": ("G", 1, [note["3"]]),
        "0": ("G", 1, [note["0"]]),
        "6": ("G", 0, [wait, note["6"]]) if paste == "e36" else ("G", 1, [note["6"]]),
        "8": ("G", 0, [wait, note["8"]]) if paste == "e36" else ("G", 3, [note["8"]]),
    }
    main = Rule("G", None, "main", [("set", 0)])
    return [main] + [Rule(rules[c][0], rules[c][1], c, rules[c][2]) for c in listing]


def written(name: str, players: int, rules: list[Rule], turns: list[Turn]) -> str:
    """One case of cases.txt."""
    lines = [f"case {name}", f"players {players}"]
    for r in rules:
        ops = "; ".join(f"{op} {x}" for op, x in r.ops)
        lines.append(f"rule {r.kind} {'-' if r.var is None else r.var} {r.name}: {ops}")
    lines += [f"want {t.tick} {t.kind} {' '.join(map(str, t.codes))}" for t in turns]
    return "\n".join(lines) + "\n\n"


def cases() -> str:
    out = "# Written by model.py; do not edit. The game's readings first, then programs\n# with the model's order. crates/overrust-compiler/tests/rule_order.rs plays them.\n\n"
    for name, _, rules, shown in readings():
        out += written(f"game {name}", 3, rules, shown)
    for seed in range(CASES):
        kind, rules = program(seed)
        out += written(f"{kind} {seed}", PLAYERS, rules, model(rules))
    return out.rstrip() + "\n"


def workshop(rules: list[Rule]) -> str:
    """The program as Workshop text. `log` and `at` hold what ran and when."""
    actions = {
        "log": "Modify Global Variable(log, Append To Array, {0}); Modify Global Variable(at, Append To Array, Total Time Elapsed);",
        "set": "Set Global Variable(v{0}, 1);",
        "start": "Start Rule({0}, Do Nothing);",
        "call": "Call Subroutine({0});",
    }
    events = {"G": "Ongoing - Global;", "P": "Ongoing - Each Player; All; All;"}
    subs = [r.name for r in rules if r.kind in "SC"]
    text = "variables { global: 0: log 1: at " + " ".join(f"{i + 2}: v{i}" for i in range(8)) + " }\n"
    if subs:
        text += "subroutines { " + " ".join(f"{i}: {s}" for i, s in enumerate(subs)) + " }\n"
    for r in rules:
        # Half a tick less, so that no rounding of time moves the end.
        ops = [f"Wait({TICK * x - TICK / 2:.3f}, Ignore Condition);" if op == "wait" else actions[op].format(x) for op, x in r.ops]
        if r.name == "main":
            ops = ["Global.log = Empty Array; Global.at = Empty Array; Wait(3, Ignore Condition);", *ops]
        cond = "" if r.var is None else f"conditions {{ Global.v{r.var} == 1; }} "
        event = events.get(r.kind, f"Subroutine; {r.name};")
        text += f'rule("{r.name}") {{ event {{ {event} }} {cond}actions {{ {" ".join(ops)} }} }}\n'
    return text


def same(ran: list[tuple[int, int]], turns: list[Turn]) -> bool:
    """`ran`: tick and code of each entry. A player pass is compared as a set."""
    for t in turns:
        now, ran = ran[: len(t.codes)], ran[len(t.codes) :]
        codes = [c for _, c in now]
        if [tick for tick, _ in now] != [t.tick] * len(t.codes):
            return False
        if (sorted(codes) if t.kind == "P" else codes) != t.codes:
            return False
    return not ran


def play(exe: str, seed: int) -> tuple[str, int]:
    kind, rules = program(seed)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as d:
        (Path(d) / "m.ow").write_text(workshop(rules), encoding="utf-8", newline="\n")
        done = subprocess.run([exe, "simulate", "m.ow", "--seconds", "12", "--json"], cwd=d, capture_output=True, text=True, encoding="utf-8")
    if "{" not in done.stdout:
        return f"{kind}: did not run", seed
    shown = {x["name"]: x["value"] for x in json.loads(done.stdout[done.stdout.index("{") :])["globals"]}
    first = shown["at"][0]
    ran = [(round((t - first) / TICK), c) for t, c in zip(shown["at"], shown["log"])]
    return f"{kind}: {'same' if same(ran, model(rules)) else 'DIFFERS'}", seed


def main(args: list[str]) -> int:
    file = HERE / "cases.txt"
    match args:
        case ["readings"]:
            bad = [name for name, _, rules, shown in readings() if model(rules, 3) != shown]
            print(f"{sum(n for _, n, _, _ in readings())} trials, {len(readings())} cases; the model differs in {bad or 'none'}")
            return bool(bad)
        case ["write"]:
            file.write_text(cases(), encoding="utf-8", newline="\n")
            return 0
        case ["check"]:
            if file.read_text(encoding="utf-8") == cases():
                return 0
            print("cases.txt is out of date: python verify/rule-order/model.py write")
            return 1
        case ["play", exe, *rest] if len(rest) <= 2:
            n, seed = [int(x) for x in rest] + [1000, 0][len(rest) :]
            with ThreadPoolExecutor(8) as pool:
                got = list(pool.map(lambda s: play(exe, s), range(seed, seed + n)))
            print(dict(sorted(Counter(k for k, _ in got).items())))
            bad = [s for k, s in got if not k.endswith("same")]
            if bad:
                print("seeds:", *bad[:20])
            return bool(bad)
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
