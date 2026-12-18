"""Check 1, its second half: what a test says of an expression must not carry over to the mode.

A compiler may share equal expressions, and may learn from a typed result (`fn f(x: Any) -> Bool`) what a
value is. Here the mode asks things of `Any` values that are no Bools or numbers, so that learning a
wrong type changes what it does, and the tests repeat the mode's own expressions through functions with
typed results. The other programs have many repeated pieces of equal worth, so that a pass that breaks a
tie by anything a test shifts gives another text. Each is compiled with every set of flags."""

import random
import re

from c_isolation import Mode, beside, difference, messages, outputs, patient
from core import FLAGS, Case, Finding, command_of, verdict
from tool import Work, simulate

TYPES = {"Bool": "bool", "Number": "num", "Vector": "vec", "String": "text", "Player": "who"}
DECLS = ["struct Box9 { v: Any }", "global cells: [Any];", "global one: Any;", "global two: Any;", "global box: Box9;",
         "global at: Number = 1;", "global shown: [Any];", "global runs: Number;", "global marks: Number;"]
EXPRS = ["cells[0]", "cells[1]", "cells[2]", "cells[at]", "cells[at + 1]", "one", "two", "box.v", "cells.first()",
         "cells.last()"]
# What the mode asks of a value. None of these may be written as if the value were a Bool or a number.
ASKS = ["shown.push(!!{e});", "shown.push(!{e});", "shown.push({e} == true);", "shown.push({e} == false);",
        "shown.push({e} != true);", "shown.push({e} != false);", "shown.push(!({e} == false));",
        "shown.push(!!{e} == !!{f});", "shown.push([!!{e}, !{f}]);", "if {e} == true {\n        runs += 1;\n    }",
        "if !{e} {\n        runs += 10;\n    }", "if !!{e} {\n        runs += 100;\n    } else {\n        marks += 1;\n    }",
        "marks += if !{e} { 1 } else { 1000 };", "shown.push({e} == 0);", "shown.push({e} == {f});",
        "while !!{e} {\n        marks += 1;\n        break;\n    }"]
WHENS = ["!{e}", "!!{e}", "{e} == true", "{e} == false", "{e} != false"]
VALUES = ["0", "5", "[0]", "[]", "\"a\"", "true", "false", "null", "vector(0, 0, 0)", "vector(1, 2, 3)", "-1", "1", "[false]"]
# What a test does with a value through a function of a type. `{b}` is a Bool, `{n}` a number.
CLAIMS = ["assert({b});", "assert(!{b});", "let q = !{b};\n    assert(q);", "if {b} {\n        assert(true);\n    }",
          "if !{b} {\n        assert(true);\n    }", "assert({b} == true);", "assert(both({b}, {b2}));",
          "assert(!both(!{b}, !!{b2}));", "assert({n} + 1 > 0);", "assert_eq({n} * 1, {n2});", "assert({n} == {n2});",
          "let w = [{b}, {b2}];\n    assert(w[0]);", "while {b} {\n        break;\n    }",
          "assert(if {b} { true } else { false });", "wait_until({b}, 0.1);", "let m = max({n}, 0) + {n2};\n    assert(m > 0);"]


def cases(ctx, seeds, start=0):
    for seed in range(start, start + seeds):
        yield Case("carry", f"types/{seed}", lambda c, s=seed: run(c, typed(s), s))
        yield Case("carry", f"ties/{seed}", lambda c, s=seed: run(c, ties(s), s))


def put(template, **parts):
    """`str.format` without its escapes: the templates are code and full of braces."""
    return re.sub(r"\{(\w+)\}", lambda m: parts.get(m.group(1), m.group()), template)


def typed(seed):
    """(the mode's lines, the tests' lines)"""
    r = random.Random(f"carry/{seed}")
    mode = list(DECLS)
    tail = r.random() < 0.5                 # only a function of one expression may stand in a condition
    give = (lambda x: "    " + x) if tail else (lambda x: f"    return {x};")
    for t, short in TYPES.items():
        mode += [f"fn as_{short}(x: Any) -> {t} {{", give("x"), "}", f"fn all_{short}() -> [{t}] {{", give("cells"), "}"]
    mode += ["fn both(a: Bool, b: Bool) -> Bool {", "    return a && b;", "}"]
    used = r.sample(EXPRS, 4)
    value = lambda: r.choice(VALUES)
    mode += ['rule "fill" {', f"    cells = [{', '.join(value() for _ in range(4))}];", f"    one = {value()};",
             f"    two = {value()};", f"    box = Box9 {{ v: {value()} }};", "    wait(1);"]
    for _ in range(6):
        ask = r.choice(ASKS)
        # A function with statements cannot stand in a condition (E0460), and a Bool is no number (E0416).
        typed_ok = ask.startswith("shown.push(") and "== 0" not in ask and "== {f}" not in ask
        pick = (lambda: through(r, r.choice(used))) if typed_ok else (lambda: r.choice(used))
        mode.append("    " + put(ask, e=pick(), f=pick()))
    mode += ["}"]
    for i in range(3):
        mode += [f'rule "when {i}" when {put(r.choice(WHENS), e=r.choice(used))} {{', f"    marks += {10_000 * (i + 1)};", "}"]
    tests = []
    for i in range(r.randint(1, 3)):
        tests += ["#[test]", f"fn claims_{i}() {{"]
        tests += ["    " + claim(r, used, tail) for _ in range(r.randint(1, 5))] + ["}"]
    return mode, tests


def through(r, e):
    """An expression of the mode, as it is or read through a function that declares it a Bool: the
    declaration proves nothing of the value, so `!!` and `!` must still be computed."""
    if r.random() < 0.6:
        return e
    if e.startswith("cells[") and r.random() < 0.6:
        return f"all_bool(){e[5:]}"
    return f"as_bool({e})"


def claim(r, used, tail):
    """A statement of a test about the mode's own expressions, seen as Bools or numbers."""
    def seen(short):
        e = r.choice(used)
        if e.startswith("cells[") and r.random() < 0.6:
            return f"all_{short}(){e[5:]}"
        return f"as_{short}({e})"
    return put(r.choice(CLAIMS if tail else [x for x in CLAIMS if not x.startswith("w")]), b=seen("bool"), b2=seen("bool"), n=seen("num"), n2=seen("num"))


def ties(seed):
    """Groups of statements, each in several places, that save as much as one another when shared."""
    r = random.Random(f"ties/{seed}")
    groups, places = r.randint(4, 9), r.randint(2, 3)
    mode = ["global acc: Number;"] + [f"global {v}{g}: Number;" for g in range(groups) for v in "ab"]
    blocks = [[f"    a{g} += b{g} * {g + 2};", f"    b{g} = a{g} % {g + 5};", f"    acc += a{g} + b{g};",
               f"    small_message(all_players(), \"g{g}\");"] for g in range(groups)]
    parts = [b for b in blocks for _ in range(places)]
    r.shuffle(parts)
    for i in range(0, len(parts), 2):
        sub = r.random() < 0.5
        mode += (["#[subroutine]", f"fn part{i}() {{"] if sub else [f'rule "part {i}" on died(team: All, player: All) {{'])
        mode += [x for p in parts[i:i + 2] for x in p] + ["}"]
        mode += [f'rule "run {i}" on took_damage(team: All, player: All) {{', f"    part{i}();", "}"] if sub else []
    tests = []
    for i in range(r.randint(1, 3)):
        n = r.randint(2, 9999)
        tests += ["#[test]", f"fn counts_{i}() {{", f"    let mut x = {n};"]
        tests += [f"    x {r.choice('+-*')}= {r.randint(2, 999)};" for _ in range(r.randint(1, 6))]
        if r.random() < 0.5:
            tests += ["    " + r.choice(r.choice(blocks)).strip()]
        tests += [f"    assert(x * 3 > {r.randint(1, 9)} || true);", "}"]
    return mode, tests


def run(ctx, program, seed):
    mode, tests = program
    files = {"main.ovr": "\n".join(mode) + "\n"}
    tested = {"main.ovr": "\n".join(mode + tests) + "\n"}
    found = []
    with Work(files) as a, Work(tested) as b:
        for flags in FLAGS:
            r, s = patient(ctx, a, flags), patient(ctx, b, flags)
            ctx.count("carry: texts compared")
            for x, what in ((r, files), (s, tested)):
                if x.code != 0:
                    return [*found, verdict(ctx, x, what, flags)[1]]
            if r.out != s.out:
                found.append(changed(ctx, a, r, s, tested, flags))
                break
        found += optimised(ctx, a, files)
        flags = FLAGS[seed % len(FLAGS)]
        first = {"main.ovr": len(mode) + 1}
        if not found:
            m = Mode(r.out, messages(ctx, a, flags, first), outputs(ctx, a, flags, seed), files, first, flags)
            found += beside(ctx, b, m, "the tests")
    return found


def optimised(ctx, work, files):
    """Without tests: the optimised mode does what the unoptimised one does. A function that declares an
    `Any` a Bool must not let `!!x` become `x`."""
    ends = []
    for flags in ((), ("--no-opt",)):
        r = patient(ctx, work, flags)
        if r.code != 0:
            return [verdict(ctx, r, files, flags)[1]]
        ends.append(simulate(ctx.sim, work.path, r.out, 4, None)[0] or {})
    ctx.count("carry: optimised and unoptimised runs compared")
    other = [f"{n} is {ends[0].get(n)} optimised, {ends[1][n]} not" for n in ends[1]
             if not n.startswith("_") and ends[1][n] != ends[0].get(n)]
    if not other:
        return []
    return [Finding("carry", "the optimiser changes what the mode does", "; ".join(other[:3]), files,
                    "overrust compile main.ovr, and with --no-opt, simulated 4 s", "", unoptimised_differs(ctx))]


def unoptimised_differs(ctx):
    def shows(files):
        with Work(files) as w:
            outs = [ctx.exe.compile(w.path, *f, "-q", "--no-analysis", limit=3) for f in ((), ("--no-opt",))]
            if any(x.code for x in outs):
                return False
            ends = [simulate(ctx.sim, w.path, x.out, 4, None)[0] for x in outs]
        return None not in ends and any(ends[1][n] != ends[0].get(n) for n in ends[1] if not n.startswith("_"))
    return shows


def changed(ctx, work, r, s, tested, flags):
    """The text differs. Whether the mode also does something else is what decides how bad it is."""
    ends = [simulate(ctx.sim, work.path, x.out, 4, None)[0] or {} for x in (r, s)]
    other = [f"{n} is {ends[0][n]} without, {ends[1].get(n)} with" for n in ends[0]
             if not n.startswith("_") and ends[0][n] != ends[1].get(n)]
    what = "a test changes what the mode does" if other else "a test changes the text, not what it does"
    return Finding("carry", what, f"{' '.join(flags) or 'default flags'}: {difference(r.out, s.out)}; {'; '.join(other[:3])}",
                   tested, command_of(s), f"with tests:\n{s.out}\n\nwithout:\n{r.out}", stays(ctx, flags, bool(other)))


def stays(ctx, flags, does):
    """For the reducer: without its tests the program still compiles, to another text or other results."""
    def shows(files):
        lines = files["main.ovr"].splitlines()
        cut = next((i for i, x in enumerate(lines) if x.startswith("#[test")), None)
        if cut is None:
            return False
        with Work({"main.ovr": "\n".join(lines[:cut]) + "\n"}) as a, Work(files) as b:
            r, s = (ctx.exe.compile(w.path, *flags, "-q", "--no-analysis", limit=3) for w in (a, b))
            if r.code or s.code or r.out == s.out:
                return False
            if not does:
                return True
            ends = [simulate(ctx.sim, a.path, x.out, 4, None)[0] or {} for x in (r, s)]
        return any(ends[0][n] != ends[1].get(n) for n in ends[0] if not n.startswith("_"))
    return shows
