"""Adversarial Workshop programs for subroutine inlining and outlining (M3-a).

Each case is a small mode whose behaviour is visible: rules append to `Global.log` and set markers, so
`overrust compare` sees any change in order, count or values. The cases stress control flow that moving
actions into or out of a subroutine can change: Abort, Abort If, Loop, Loop If, Skip, Skip If, Wait (both
kinds), If/Else/End, While/End, For, Start Rule against Call Subroutine, recursion, call depth, and event
values read inside a callee called from different events. `scaling()` gives series for compile time and
resources.

No game behaviour is assumed here: the cases are compared in the simulator only, default goal against size
goal (and against no optimisation), on the same compiler. What the game does with each construct is a separate
question for a sitting.
"""

HEAD_VARS = ["log", "a", "b", "c", "n", "m", "done", "t"]
PVARS = ["p", "q", "hits"]


def program(subs, rules):
    """subs: names; rules: list of rule texts. Returns Workshop text."""
    gv = "\n".join(f"\t\t{i}: {v}" for i, v in enumerate(HEAD_VARS))
    pv = "\n".join(f"\t\t{i}: {v}" for i, v in enumerate(PVARS))
    out = ["settings\n{\n\tmain\n\t{\n\t\tDescription: \"m3a adversarial\"\n\t}\n}\n",
           f"variables\n{{\n\tglobal:\n{gv}\n\tplayer:\n{pv}\n}}\n"]
    if subs:
        out.append("subroutines\n{\n" + "\n".join(f"\t{i}: {s}" for i, s in enumerate(subs)) + "\n}\n")
    out.extend(rules)
    return "\n".join(out)


def rule(name, actions, event="Ongoing - Global;", conditions=None):
    acts = "\n".join(f"\t\t{a}" for a in actions)
    cond = ""
    if conditions:
        cond = "\n\tconditions\n\t{\n" + "\n".join(f"\t\t{c};" for c in conditions) + "\n\t}\n"
    return f'rule("{name}")\n{{\n\tevent\n\t{{\n\t\t{event}\n\t}}\n{cond}\n\tactions\n\t{{\n{acts}\n\t}}\n}}\n'


def sub(name, actions):
    return rule(f"sub {name}", actions, event=f"Subroutine;\n\t\t{name};")


def log(x):
    return f"Modify Global Variable(log, Append To Array, {x});"


PLAYER = "Ongoing - Each Player;\n\t\tAll;\n\t\tAll;"


def cases():
    c = {}

    # 1. Abort inside a subroutine: ends the subroutine or the caller? Inlining must keep whichever it is.
    c["abort-in-sub"] = program(["s"], [
        sub("s", [log(1), "Abort If(Global.a == 0);", log(2)]),
        rule("caller A", ["Global.a = 0;", "Call Subroutine(s);", log(3)]),
        rule("caller B", ["Wait(0.1, Ignore Condition);", "Global.a = 1;", "Call Subroutine(s);", log(4)]),
    ])
    # 2. Plain Abort as the last action, one caller (the simplest inlining candidate).
    c["abort-last-one-caller"] = program(["s"], [
        sub("s", [log(1), "Abort;"]),
        rule("caller", ["Call Subroutine(s);", log(2), "Global.done = 1;"]),
    ])
    # 3. Loop inside a subroutine.
    c["loop-in-sub"] = program(["s"], [
        sub("s", ["Global.n += 1;", log("Global.n"), "Wait(0.05, Ignore Condition);", "Loop If(Global.n < 4);"]),
        rule("caller", ["Call Subroutine(s);", log(100)]),
    ])
    # 4. Skip that jumps over the end of the inlined body would be wrong; Skip counts inside a callee.
    c["skip-in-sub"] = program(["s"], [
        sub("s", [log(1), "Skip If(Global.a == 0, 1);", log(2), log(3)]),
        rule("caller", ["Call Subroutine(s);", log(4), log(5)]),
        rule("caller2", ["Wait(0.1, Ignore Condition);", "Global.a = 1;", "Call Subroutine(s);", log(6)]),
    ])
    # 5. Skip in the caller jumping over the call (one action that becomes many when inlined).
    c["skip-over-call"] = program(["s"], [
        sub("s", [log(1), log(2), log(3)]),
        rule("caller", ["Skip If(Global.a == 0, 1);", "Call Subroutine(s);", log(9)]),
        rule("caller2", ["Wait(0.1, Ignore Condition);", "Global.a = 1;",
                         "Skip If(Global.a == 1, 1);", "Call Subroutine(s);", log(8)]),
    ])
    # 6. If / Else / End with the call inside a branch, and an If left open in the callee.
    c["if-open-in-sub"] = program(["s"], [
        sub("s", ["If(Global.a == 1);", log(1), "Else;", log(2)]),
        rule("caller", ["Call Subroutine(s);", log(3), "Global.a = 1;", "Call Subroutine(s);", log(4)]),
    ])
    c["call-in-branch"] = program(["s"], [
        sub("s", [log(1), "If(Global.b == 0);", log(2), "End;"]),
        rule("caller", ["If(Global.a == 0);", "Call Subroutine(s);", "Else;", log(7), "End;", log(3)]),
    ])
    # 7. While and For in the callee; Break and Continue inside them.
    c["while-break-in-sub"] = program(["s"], [
        sub("s", ["Global.n = 0;", "While(Global.n < 10);", "Global.n += 1;", "If(Global.n == 3);", "Continue;",
                  "End;", "If(Global.n == 6);", "Break;", "End;", log("Global.n"), "End;"]),
        rule("caller", ["Call Subroutine(s);", log(100), "Call Subroutine(s);", log(200)]),
    ])
    c["for-in-sub"] = program(["s"], [
        sub("s", ["For Global Variable(m, 0, 3, 1);", log("Global.m"), "End;"]),
        rule("caller", ["For Global Variable(t, 0, 2, 1);", "Call Subroutine(s);", "End;", log(9)]),
    ])
    # 8. Recursion, bounded.
    c["recursion"] = program(["s"], [
        sub("s", ["Global.n += 1;", log("Global.n"), "If(Global.n < 5);", "Call Subroutine(s);", "End;",
                  log(-1)]),
        rule("caller", ["Call Subroutine(s);", log(100)]),
    ])
    # 9. Start Rule (runs beside the caller) and Call Subroutine (runs inside it) of one subroutine.
    c["start-and-call"] = program(["s"], [
        sub("s", [log(1), "Wait(0.1, Ignore Condition);", log(2)]),
        rule("caller", ["Start Rule(s, Do Nothing);", log(3), "Call Subroutine(s);", log(4),
                        "Start Rule(s, Restart Rule);", "Start Rule(s, Restart Rule);", log(5)]),
    ])
    # 10. Event Player inside a callee reached from a player rule and from a global rule, after a wait.
    c["event-player-two-callers"] = program(["s"], [
        sub("s", ["Event Player.hits += 1;", "Wait(0.05, Ignore Condition);", "Event Player.p = Event Player.hits;",
                  log("Event Player.hits")]),
        rule("each player", ["Call Subroutine(s);"], event=PLAYER),
        rule("global", ["Wait(0.2, Ignore Condition);", "Call Subroutine(s);", log(77)]),
    ])
    # 11. Depth three, each level writing Event Player and waiting.
    c["depth3-event-player"] = program(["s1", "s2", "s3"], [
        sub("s1", ["Event Player.p += 1;", "Call Subroutine(s2);", "Event Player.q += 1;"]),
        sub("s2", ["Wait(0.02, Ignore Condition);", "Call Subroutine(s3);", "Event Player.p += 10;"]),
        sub("s3", ["Event Player.hits += 100;", log("Event Player.hits")]),
        rule("each player", ["Call Subroutine(s1);", log("Event Player.p")], event=PLAYER),
    ])
    # 12. A wait that aborts when its condition goes false (Abort When False) in a callee of a conditioned rule.
    c["wait-abort-when-false"] = program(["s"], [
        sub("s", [log(1), "Wait(0.3, Abort When False);", log(2)]),
        rule("cond rule", ["Call Subroutine(s);", log(3)], conditions=["Global.a == 0"]),
        rule("flip", ["Wait(0.1, Ignore Condition);", "Global.a = 1;", log(4)]),
    ])
    # 13. Outlining candidates: the same sequence in many rules, with control flow inside it.
    seq_abort = [log(1), "Global.b += 1;", "Abort If(Global.b > 2);", log(2), "Global.c += Global.b;", log(3)]
    c["outline-abort"] = program([], [rule(f"r{i}", [log(10 + i), *seq_abort, log(20 + i)]) for i in range(6)])
    seq_loop = ["Global.n += 1;", log("Global.n"), "Wait(0.02, Ignore Condition);", "Global.c += 1;", log(5),
                "Loop If(Global.n < 3);"]
    c["outline-loop"] = program([], [rule(f"r{i}", [log(30 + i), *seq_loop]) for i in range(6)])
    seq_skip = [log(1), "Skip If(Global.a == 0, 2);", log(2), log(3), log(4), "Global.c += 1;"]
    c["outline-skip"] = program([], [rule(f"r{i}", [*seq_skip, log(40 + i)]) for i in range(6)])
    seq_ep = ["Event Player.hits += 1;", "Event Player.p = Event Player.hits * 2;", "Wait(0.02, Ignore Condition);",
              "Event Player.q = Event Player.p + 1;", log("Event Player.q"), "Global.c += 1;"]
    c["outline-event-player"] = program([], [rule(f"r{i}", seq_ep, event=PLAYER) for i in range(5)])
    seq_if = ["If(Global.a == 0);", log(1), "Global.c += 1;", "Else;", log(2), "End;", "Global.b += 1;", log(3)]
    c["outline-if"] = program([], [rule(f"r{i}", [*seq_if, "Global.a = 1 - Global.a;"]) for i in range(6)])
    c["outline-while"] = program([], [rule(f"r{i}", ["Global.n = 0;", "While(Global.n < 3);", "Global.n += 1;",
                                                     log("Global.n"), "Global.c += 1;", "End;", log(50 + i)])
                                      for i in range(6)])
    return c


def scaling():
    """Series for compile time and resources: rules sharing one sequence, and many single-caller subroutines."""
    out = {}
    body = ["Global.a += 1;", "Global.b = Global.a * 2;", log("Global.b"), "Global.c += Global.b;",
            "Global.n = Global.c % 7;", log("Global.n"), "Global.t += 1;", log("Global.t")]
    for n in (25, 100, 400, 1000):
        out[f"scale-shared-{n}"] = program([], [rule(f"r{i}", [log(i), *body]) for i in range(n)])
    for n in (16, 64, 120, 127, 128):
        subs = [f"s{i}" for i in range(n)]
        rules = [sub(s, [log(i), "Global.c += 1;", "Abort If(Global.c > 1000000);", log(-i)])
                 for i, s in enumerate(subs)]
        rules.append(rule("caller", [f"Call Subroutine({s});" for s in subs]))
        out[f"scale-subs-{n}"] = program(subs, rules)
    return out
