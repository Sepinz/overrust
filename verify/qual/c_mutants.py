"""Mutation of the mode: a test that asserts what the mode computes must fail on any mode that computes
otherwise. A test that passes there tests something other than what ships (the class of R5-1, falsepass).

Each feature program gets a probe test that waits and asserts every output the source computes. Mutants
change the mode only (main.ovr outside tests and the helper): a number in a function, a trait or an
initial value, an operator, or a dropped statement of the rule "main". A mutant whose shipped mode,
simulated alone, gives the same outputs is equivalent and skipped; one that does not compile is skipped.
The rest must make the probe fail. The counts (killed, survived, equivalent, stillborn) are in the summary.
Cannot see: mutants in packages, in player rules or in what is not an output."""

import random
import re

import forgework as fw
from core import Finding

MUTANTS = (3, 8)            # mutants per program, fast and deep
NUMBER = re.compile(r"(?<![\w.])(\d+)(?![\w.])")


def cases(ctx, seeds, start=0):
    return fw.cases("mutants", ctx, seeds, start, run)


def probe(p):
    w = p.want
    return ["#[test(seconds: 10)]", "fn right_probe() {", "    wait(2);",
            *(f"    assert_eq({k}, {v});" for k, v in sorted(w.items())), "}"]


def sites(p):
    """(line index, new line, what) of every mutation of the mode."""
    out = []
    inside_main = False
    for i, line in enumerate(p.mode):
        if line.startswith('rule "main"'):
            inside_main = True
        elif inside_main and line == "}":
            inside_main = False
        if line.startswith(("struct ", "player ", "global out_", "global n_el", "global ready", "global hcfg")) \
                or "wait(" in line or line.startswith("#["):
            continue
        for m in NUMBER.finditer(line):
            n = int(m.group(1))
            out.append((i, line[:m.start()] + str(n + 1) + line[m.end():], f"{n} -> {n + 1}"))
        for a, b in (("+ ", "- "), ("* ", "+ ")):
            k = line.find(a, line.find("return") if "return" in line else line.find("=") + 1)
            if k > 0 and ("return" in line or (inside_main and "=" in line)):
                out.append((i, line[:k] + b + line[k + len(a):], f"`{a.strip()}` -> `{b.strip()}`"))
        if inside_main and line.strip().startswith("out_"):
            out.append((i, None, f"drop `{line.strip()}`"))
    return out


def mutant(p, site):
    i, new, _ = site
    q = fw.forge.Program(**{**vars(p)})
    q.mode = p.mode[:i] + ([new] if new is not None else []) + p.mode[i + 1:]
    q.tests = p.tests + probe(p)
    return q


def run(ctx, p):
    if not fw.fit(ctx, p):
        return []
    base = mutant(p, (len(p.mode), None, "none"))         # the program as it is, with the probe
    base.mode = p.mode
    r, verdict = fw.tests(ctx, base)
    if verdict.get("right_probe", ("", ""))[0] != "passed":
        ctx.count("mutants: the probe does not pass on the program itself (see verdicts)")
        return []
    r = fw.compile_mode(ctx, base)
    if r.code:
        return []
    shipped, _ = fw.finals(ctx, r.out)
    if shipped is None:
        return []
    found = []
    rnd = random.Random(f"mutants/{p.seed}")
    chosen = sites(p)
    rnd.shuffle(chosen)
    for site in chosen[:MUTANTS[ctx.deep]]:
        q = mutant(p, site)
        c = fw.compile_mode(ctx, q)
        if c.code:
            ctx.count("mutants: stillborn (does not compile)")
            continue
        values, _ = fw.finals(ctx, c.out)
        if values is None or all(values.get(k) == shipped.get(k) for k in p.want):
            ctx.count("mutants: equivalent (same outputs)")
            continue
        _, v = fw.tests(ctx, q)
        result, message = v.get("right_probe", ("missing", ""))
        if result == "failed" and not message.startswith("not run") and "does not compile" not in message:
            ctx.count("mutants: killed")
            continue
        if result == "passed":
            ctx.count("mutants: survived")
            found.append(Finding("mutants", "a test passes on a mode other than the one that ships",
                                 f"mutant {site[2]} at main.ovr line {site[0] + 1}: the shipped mode gives "
                                 f"{ {k: values.get(k) for k in p.want} }, and the probe still passes (row {p.row})",
                                 q.files(), f"overrust test main.ovr {' '.join(p.flags)}", "", None, False, None))
        else:
            ctx.count("mutants: not judged (the probe is not run or does not compile)")
    return found
