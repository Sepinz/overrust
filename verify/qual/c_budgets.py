"""Check 6: at a limit a program compiles, beyond it the refusal is clear, and the output never exceeds it.

`FIXED` are programs whose count is known by construction. `padded` takes a generated program and fills
the slots it leaves free with declared globals, player variables or subroutines, up to 128 exactly: it
must still compile and still give the right results, whatever the compiler needs for itself. One more
may be refused or not (the compiler may do with fewer), but never be right about neither."""

import random
import re

import c_equivalence
import gen
import owtext
from core import Case, Finding, broken, command_of
from tool import Work, first_error

TOP = 128
SEEDS = 300_000
# The errors that say a limit was reached, and what each must mention.
CLEAR = {"E0306": "128", "E0500": "128", "E0309": "128", "E0501": "32768", "E0414": "1000", "E0345": "64",
         "E0326": "128", "E0455": "global"}
DIED = 'rule "d" on died(team: All, player: All) {\n'
LEFT = 'rule "l" on left(team: All, player: All) {\n'


def lines(n, text):
    return "".join(text.format(i=i) + "\n" for i in range(n))


def held(n, scope):
    """A body with n locals alive at once across a wait, each read after it: n slots, and no fewer."""
    return (lines(n, "    let a{i} = " + scope + " + {i};") + "    wait(1);\n" + f"    {scope} = "
            + " + ".join(f"a{i} * a{i}" for i in range(n)) + ";\n")


def shared(n, callers, globals_=0, subs=0, body=None):
    """A subroutine that keeps n locals, run by `callers`, beside declared globals and subroutines."""
    body = held(n, "total") if body is None else body
    calls = {"died": DIED + "    s();\n}\n", "left": LEFT + "    s();\n}\n",
             "init": "fn f() -> Number {\n    s();\n    return 1;\n}\nglobal first: Number = f();\n",
             "pinit": "fn g() -> Number {\n    s();\n    return 1;\n}\nplayer mine: Number = g();\n",
             "global": 'rule "g" {\n    s();\n}\n', "test": "#[test]\nfn t() {\n    s();\n    assert(total == total);\n}\n"}
    used = 1 + ("init" in callers)
    others = lines(subs - 1 if subs else 0, "#[subroutine]\nfn o{i}() {{\n    total += {i};\n}}")
    run = 'rule "o" {\n' + lines(subs - 1 if subs else 0, "    o{i}();") + "}\n" if subs else ""
    return ("global total: Number;\n" + lines(max(0, globals_ - used), "global v{i}: Number;") + others
            + "#[subroutine]\nfn s() {\n" + body + "}\n" + "".join(calls[c] for c in callers) + run)


RULE = 'rule "g" {\n    total = 1;\n}\n'
KEEPS_NOTHING = "    total += 1;\n"


def fixed():
    """(name, source, must it compile: True, False, or None where only a clear answer is asked)"""
    for n in (127, 128, 129, 200):
        yield f"{n} globals", lines(n - 1, "global g{i}: Number;") + "global total: Number;\n" + RULE, n <= TOP
        yield f"{n} player variables", "global total: Number;\n" + lines(n, "player p{i}: Number;") + RULE, n <= TOP
        yield (f"{n} player variables with values", "global total: Number;\n" + lines(n, "player p{i}: Number = {i};")
               + RULE, n <= TOP)
        yield f"{n} subroutines", shared(0, ["global"], subs=n, body=KEEPS_NOTHING), n <= TOP
    for extra in (0, 1):
        many = extra == 0
        yield (f"116 globals, 12 locals, and {extra}", "global total: Number;\n" + lines(115 + extra, "global g{i}: Number;")
               + 'rule "g" {\n' + held(12, "total") + "}\n", many)
        yield (f"116 player variables, 12 locals, and {extra}", "global total: Number;\n"
               + lines(116 + extra, "player p{i}: Number;") + DIED + held(12, "total") + "}\n", many)
        yield (f"1000 elements and {extra}", "global xs: [Number];\nglobal total: Number;\n" + 'rule "g" {\n    xs = ['
               + ", ".join(str(i % 7) for i in range(1000 + extra)) + "];\n    total = xs[3];\n}\n", many)
        yield (f"64 copies and {extra}", "global total: Number;\n#[each(q: " + " | ".join(map(str, range(64 + extra)))
               + ')]\nrule "r{q}" {\n    total = q;\n}\n', many)
        yield f"a title of 128 and {extra}", "global total: Number;\n" + RULE.replace('"g"', f'"{"t" * (128 + extra)}"'), None
    # What a copy needs: the ones that keep nothing must fit wherever the original did.
    for who in (["died", "init"], ["died", "left"], ["died", "global"], ["died", "pinit"], ["died", "test"],
                ["died", "left", "init"], ["died", "pinit", "init", "test"], ["init"], ["left"], ["init", "test"]):
        name = "+".join(who)
        yield f"128 subroutines, one that keeps nothing: {name}", shared(0, who, subs=128, body=KEEPS_NOTHING), True
        alone = "died" not in who or who in (["died", "pinit"], ["died", "test"])
        yield f"128 subroutines, one that keeps 3: {name}", shared(3, who, subs=128), alone or None
        yield f"116 globals and 12 locals: {name}", shared(12, who, 116), alone or None
        yield f"117 globals and 12 locals: {name}", shared(12, who, 117), \
            True if who in (["died", "pinit"], ["died", "test"]) else False if who in (["init"], ["init", "test"]) else None


def cases(ctx, seeds, start=0):
    for name, source, want in fixed():
        for flags in ((), ("--no-opt",), ("--goal", "size"), ("--experimental", "all", "--goal", "size")):
            yield Case("budgets", "/".join([name, *flags]).replace(" ", "-"),
                       lambda c, n=name, s=source, w=want, f=flags: at(c, n, {"main.ovr": s}, w, f))
    yield Case("budgets", "elements", elements)
    for seed in range(start, start + seeds):
        for what in ("globals", "players", "subs"):
            yield Case("budgets", f"padded-{what}/{seed}", lambda c, w=what, s=seed: padded(c, w, s))


def at(ctx, name, files, want, flags=()):
    """Compile a program at a limit: what must fit fits, what cannot is refused clearly."""
    with Work(files) as w:
        r = ctx.patient("compile", lambda limit: ctx.exe.compile(w.path, *flags, "-q", "--no-analysis", limit=limit))
        old = ctx.baseline and ctx.baseline.compile(w.path, *flags, "-q", "--no-analysis")
    if broken(r):
        return [Finding(broken(r), f"{broken(r)}: compile", name, files, command_of(r), r.err[-2000:])]
    if r.code == 0:
        ctx.count("budgets: compiled at a limit")
        over = owtext.over_limits(owtext.parse(r.out))
        if over:
            return [Finding("budget", "the output exceeds a limit", f"{name}: {', '.join(over)}", files, command_of(r), r.out)]
        if want is False:
            return [Finding("budget", "a program beyond a limit compiles", name, files, command_of(r), r.out)]
        return []
    code, text = first_error(r) or ("?", r.err[:300])
    ctx.count("budgets: refused at a limit")
    if old and old.code == 0:
        ctx.notes.setdefault("budgets, rc.4 accepted and this build refuses", {})[" ".join([name, *flags])] = f"{code}: {text}"
    if code not in CLEAR or CLEAR[code] not in r.err.replace(",", ""):
        return [Finding("budget", f"an unclear refusal at a limit: {code}", f"{name}: {text}", files, command_of(r), r.err)]
    if want:
        return [Finding("budget", f"a program within the limits is refused: {code}", f"{name}: {text}", files,
                        command_of(r), r.err)]
    return []


def elements(ctx):
    """Programs either side of 32,768 elements, by what `stats` says one rule more costs."""
    def program(n):
        return {"main.ovr": "global total: Number;\nglobal q: Number;\n" + lines(
            n, 'rule "r{i}" {{\n    wait({i} + 1);\n    total = q * {i} + random_integer(1, 9);\n}}')}

    def size(n):
        with Work(program(n)) as w:
            r = ctx.exe("stats", "main.ovr", "--no-opt", "-q", cwd=w.path)
        m = re.search(r"^elements\s+([\d,]+)", r.out, re.M)
        return int(m.group(1).replace(",", "")) if m else None
    one, two = size(100), size(200)
    each = (two - one) / 100
    most = int((32_768 - one) / each) + 100
    found = []
    for n, want in ((most - 1, True), (most + 2, False)):
        found += at(ctx, f"{n} rules of {each} elements", program(n), want, ("--no-opt",))
    return found


def padded(ctx, what, seed):
    """A program whose free slots are all taken. It is compiled once to count what it uses itself."""
    r = random.Random(f"padded/{what}/{seed}")
    mode = r.choice(["nowait", "player", "lit", "global"])
    program = gen.generate(seed + SEEDS, mode, r.random() < 0.5)
    files, flags = program.text(), r.choice([(), (), ("--no-opt",), ("--goal", "size"), ("--goal", "speed")])
    with Work(files) as w:
        first = ctx.patient("compile", lambda limit: ctx.exe.compile(w.path, *flags, "-q", "--no-analysis", limit=limit))
    if first.code != 0:
        return []                   # `equivalence` judges these
    text = owtext.parse(first.out)
    free = TOP - {"globals": len(text.globals), "players": len(text.players), "subs": len(text.subs)}[what]
    line = {"globals": "global pad{i}: Number;", "players": "player pad{i}: Number;",
            "subs": "#[subroutine]\nfn pad{i}() {{\n    acc += {i};\n}}"}[what]

    def filled(n):
        # A subroutine is in the text whether or not it is called; one rule calls the first all the same.
        return program.text((lines(n, line) + ('rule "pads" when ready == 99 {\n    pad0();\n}\n' if what == "subs" and n
                                               else "")).splitlines())
    ctx.count("budgets: programs filled to 128")
    found = at(ctx, f"{what} filled to 128", filled(free), True, flags)
    if not found:
        found = c_equivalence.judge(ctx, program, filled(free), flags, f"filled {what}")
    return found or at(ctx, f"{what} filled to 129", filled(free + 1), None, flags)
