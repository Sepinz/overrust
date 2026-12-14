"""Check 2: every command ends, in time and without a crash, on every generated program.

A program may be refused here; `equivalence` and `isolation` judge that. A command that runs out of time
is run once more with three times the limit before it counts."""

import gen
import lsp
from core import Case, Finding, broken, command_of, pick_flags
from shapes import shape
from tool import Work, first_error

COMMANDS = [("check", "main.ovr"), ("compile", "main.ovr"), ("test", "main.ovr"),
            ("simulate", "main.ovr", "--seconds", "2"), ("cost", "main.ovr", "--seconds", "2"),
            ("stats", "main.ovr"), ("analyze", "main.ovr"), ("explain", "main.ovr")]


def cases(ctx, seeds, start=0):
    for seed in range(start, start + seeds):
        yield Case("termination", f"shape/{seed}", lambda c, s=seed: commands(c, *shape_files(s), s))
        if seed % 2 == 0:
            yield Case("termination", f"lsp/{seed}", lambda c, s=seed: editor(c, s))
        if seed % 4 == 0:
            mode = gen.MODES[seed // 4 % len(gen.MODES)]
            yield Case("termination", f"{mode}/{seed}",
                       lambda c, m=mode, s=seed: commands(c, gen.generate(s + 900_000, m).text(GENERIC_TEST), s))


GENERIC_TEST = ["#[test]", "fn generic() {", "    wait(0.1);", "    assert(cfg == 3);", "}"]


def shape_files(seed):
    s = shape(seed)
    return ({"main.ovr": s.files["main.ovr"] + "\n".join(x for t in s.tests for x in t) + "\n"},)


def commands(ctx, files, seed=0):
    found = []
    flags = pick_flags(seed)
    with Work(files) as w:
        for args in [(*c, *flags) for c in COMMANDS]:
            r = ctx.patient(args[0], lambda limit, a=args: ctx.exe(*a, cwd=w.path, limit=limit))
            ctx.count("termination: commands run")
            how = broken(r)
            if how is None:
                ctx.count(f"termination: {args[0]} " + ("ended well" if r.code == 0 else "refused"))
                continue
            found.append(Finding(how, f"{how}: {args[0]}", f"`{command_of(r)}` " + (
                f"was still running after {r.seconds:.0f} s" if how == "hang" else f"ended with {r.code}: "
                + r.err.strip()[:300]), files, command_of(r), r.err[-2000:], stays(ctx, args, how)))
            if how == "hang":           # the others go the same way, at the limit each
                break
    return found


def stays(ctx, args, how):
    def shows(files):
        with Work(files) as w:
            r = ctx.exe(*args, cwd=w.path, limit=2)
            if broken(r) != how:
                return False
            # A cut program is only of use if it is one the language takes.
            return not ctx.baseline or first_error(ctx.baseline("check", "main.ovr", "-q", cwd=w.path)) is None
    return shows


def editor(ctx, seed):
    """The language server on the mode alone, then with its tests typed in, as an author does."""
    s = shape(seed)
    (files,) = shape_files(seed)
    for limit in (ctx.exe.limit, ctx.exe.limit * 3)[:1 if "lsp" in ctx.confirmed else 2]:
        with Work(s.files) as w:
            try:
                before, after, symbols = lsp.session([ctx.exe.exe, "lsp"], w.path, s.files["main.ovr"], files["main.ovr"], limit)
                break
            except lsp.Silent as e:
                silent = str(e)
    else:
        ctx.confirmed.add("lsp")
        return [Finding("hang", "hang: lsp", silent, files, "overrust lsp")]
    ctx.count("termination: lsp sessions")
    found = []
    if not symbols:
        found.append(Finding("lsp", "lsp: no symbols", "documentSymbol is empty for a document with rules", files,
                             "overrust lsp"))
    return found
