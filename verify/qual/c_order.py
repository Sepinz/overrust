"""Argument order: given arguments, then missing defaults, each read once, in the agreed order.

The expected result (the rule agreed for rc.5, after N6): the arguments given are evaluated left to right as
written, named or not; then the missing defaults in parameter order; a default changes no value taken before
it. A Python model of `acc` applies that rule to each generated call, and the simulator's final values must
match it. Cannot see: defaults that read other parameters, calls inside conditions or texts, player rules."""

import random

from core import Case, Finding, command_of, compile_files, pick_flags
from tool import Work, simulate

KINDS = ["fn", "#[subroutine] fn", "assoc", "assoc subroutine"]


def cases(ctx, seeds, start=0):
    for seed in range(start, start + seeds):
        yield Case("order", f"{seed}", lambda c, s=seed: run(c, s))


def given(r):
    """(text, how it acts on acc): a read, a read with arithmetic, or a call that adds to acc first."""
    c = r.randint(1, 3)
    return r.choice([("acc", ("read", 0, 0)), (f"acc * 2 + {c}", ("read2", c, 0)), (f"tick({c})", ("tick", c, 0))])


def default(r):
    c = r.randint(1, 3)
    return r.choice([(str(c + 6), ("const", c + 6, 0)), ("acc", ("read", 0, 0)), (f"tick({c})", ("tick", c, 0))])


def value(how, state):
    kind, c, _ = how
    if kind == "tick":
        state["acc"] += c
        return state["acc"]
    return {"read": state["acc"], "read2": state["acc"] * 2 + c, "const": c}[kind]


def program(seed):
    """(files, the expected final values)."""
    r = random.Random(f"order/{seed}")
    n = r.randint(3, 4)
    required = r.randint(1, 2)
    names = [f"p{i}" for i in range(n)]
    defaults = {p: default(r) for p in names[required:]}
    kind = r.choice(KINDS)
    params = ", ".join(f"{p}: Number" + (f" = {defaults[p][0]}" if p in defaults else "") for p in names)
    body = " ".join(f"s{i} = {p};" for i, p in enumerate(names)) + " return 0;"
    attr = "#[subroutine] " if "subroutine" in kind else ""
    fn = f"{attr}fn f({params}) -> Number {{ {body} }}"
    out = ["global acc: Number = 1;", "struct S { v: Number }",
           *(f"global s{i}: Number;" for i in range(n)),
           "fn tick(c: Number) -> Number { acc += c; return acc; }"]
    out += [f"impl S {{ {fn} }}"] if kind.startswith("assoc") else [fn]
    call_name = "S::f" if kind.startswith("assoc") else "f"
    state, want, lines = {"acc": 1}, {}, ['rule "r" {', "    wait(0.1);"]
    for k in range(r.randint(1, 3)):
        out.append(" ".join(f"global c{k}_{i}: Number;" for i in range(n)))
        chosen = names[:required] + [p for p in names[required:] if r.random() < 0.5]
        positional = r.randint(0, required)          # a prefix may be given by position
        named = chosen[positional:]
        r.shuffle(named)
        order = chosen[:positional] + named
        exprs = {p: given(r) for p in order}
        args = [exprs[p][0] for p in order[:positional]] + [f"{p}: {exprs[p][0]}" for p in order[positional:]]
        got = {p: value(exprs[p][1], state) for p in order}
        got.update({p: value(defaults[p][1], state) for p in names if p not in got})
        want.update({f"c{k}_{i}": got[p] for i, p in enumerate(names)})
        lines.append(f"    let _x{k} = {call_name}({', '.join(args)});")
        lines.append("    " + " ".join(f"c{k}_{i} = s{i};" for i in range(n)))
    want["acc"] = state["acc"]
    out += lines + ["}"]
    return {"main.ovr": "\n".join(out) + "\n"}, want


def run(ctx, seed):
    files, want = program(seed)
    flags = pick_flags(seed)
    with Work(files) as w:
        ow, refused = compile_files(ctx, w, flags)
        if refused:
            return [refused]
        values, r, _ = simulate(ctx.sim, w.path, ow, 2, None)
    if values is None:
        return [Finding("simulate", "the simulator gave no values", r.err[:300], files, command_of(r))]
    ctx.count("order programs run")
    wrong = {n: values.get(n) for n, v in want.items() if values.get(n) != v}
    if not wrong:
        return []
    return [Finding("order", "arguments and defaults are not evaluated in the agreed order",
                    f"{wrong}, not { {n: want[n] for n in wrong} }", files,
                    f"overrust compile main.ovr {' '.join(flags)} -o run.ow && overrust simulate run.ow --no-opt "
                    "--seconds 2", ow)]
