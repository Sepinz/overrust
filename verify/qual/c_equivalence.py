"""Check 3: a subroutine gives what an inlined function gives.

Both forms are compared with the evaluator in lang.py, not with each other. See gen.py for why each
mode has one right answer."""

import random

import gen
import owtext
from core import Case, Finding, command_of, compile_files, pick_flags, read
from shapes import shape
from tool import Work, simulate


def cases(ctx, seeds, start=0):
    for mode in gen.MODES:
        for seed in range(start, start + seeds):
            yield Case("equivalence", f"{mode}/{seed}", lambda c, m=mode, s=seed: run(c, m, s))
    for seed in range(start, start + seeds):
        yield Case("equivalence", f"shape/{seed}", lambda c, s=seed: bare(c, s))


def bare(ctx, seed):
    """Subroutines that read a bare player variable: compiled, and by no rule without a player, or refused."""
    s, flags = shape(seed), pick_flags(seed)
    with Work(s.files) as w:
        ow, refused = compile_files(ctx, w, flags)
    ctx.count("equivalence shapes " + ("refused" if refused else "compiled"))
    if refused:
        return [refused] if s.valid or refused.kind != "refused" else []
    return still(ctx, s.declared, s.files, ow, flags)


def run(ctx, mode, seed, left=None):
    program = gen.generate(seed, mode, left)
    flags = pick_flags(seed)
    files = program.text()
    found = judge(ctx, program, files, flags, "subroutine")
    plain = gen.inline(files)
    if plain != files:
        found += judge(ctx, program, plain, flags, "inlined")
    return found


NAMED = ("left", "pinit", "global", "init", "solo", "acc", "run")


def judge(ctx, program, files, flags, form):
    """Compile one form, look at its text, run it and read its counters."""
    with Work(files) as w:
        ow, refused = compile_files(ctx, w, flags)
        if refused:
            refused.signature += f" ({form})"
            return [refused]
        found = still(ctx, program.declared, files, ow, flags)
        values, r, clipped = simulate(ctx.sim, w.path, ow, gen.SECONDS)
    if values is None:
        return [*found, Finding("simulate", "the simulator gave no values", r.err[:300] or r.out[:300], files,
                                command_of(r))]
    ctx.count(f"equivalence {form} programs run")
    wrong = wrongs(program, values, clipped)
    for number, kind in program.callers:
        if f"ok_{number}" in values and not values[f"ok_{number}"] and not values[f"bad_{number}"]:
            ctx.count(f"never ran: {kind}")
            # The bots and the clock make these run in every correct build.
            if kind in ("left", "each_player", "global", "joined", "pinit") and not wrong:
                wrong.append((kind, "never finished"))
    if wrong:
        kinds = sorted({k if k in NAMED else "player rule" for k, _ in wrong})
        found.append(Finding(
            "wrong result", f"wrong result ({form}): {program.mode}, {'+'.join(kinds)}",
            "; ".join(f"{k}: {v}" for k, v in wrong), files,
            f"overrust compile main.ovr {' '.join(flags)} -o run.ow && overrust simulate run.ow --no-opt "
            f"--seconds {gen.SECONDS} --scenario bots", f"the final globals: {values}",
            stays_wrong(ctx, flags) if form == "subroutine" else None))
    return found


def wrongs(program, values, clipped):
    out = []
    for number, kind in program.callers:
        if values.get(f"bad_{number}"):
            out.append((kind, f"{values[f'bad_{number}']} of {values[f'bad_{number}'] + values[f'ok_{number}']} "
                              f"wrong, the last got {values[f'got_{number}']}"))
    for name, want in program.finals.items():
        if values.get(name) != want:
            out.append((name.split("_")[0], f"{name} is {values.get(name)}, not {want}"))
    if clipped:
        out.append(("run", "ran past the simulator's caps, where the evaluator needs under 1,500 steps"))
    return out


def stays_wrong(ctx, flags):
    """For the reducer: this form is wrong and the inlined form is right by the same numbers."""
    def bad(files):
        with Work(files) as w:
            ow, refused = compile_files(ctx, w, flags)
            if refused:
                return None
            values, _, clipped = simulate(ctx.sim, w.path, ow, gen.SECONDS)
        if values is None:
            return None
        return clipped or any(v for k, v in values.items() if k.startswith("bad_")), \
            any(v for k, v in values.items() if k.startswith("ok_"))

    def shows(files):
        here = bad(files)
        if not here or not here[0]:
            return False
        other = gen.inline(files)
        there = bad(other) if other != files else None
        return bool(there) and not there[0] and there[1]
    return shows


STATIC = [("leaver storage", owtext.leaver_storage,
           "kept on the player who left, who has no variables (language: W0112 in docs/diagnostics.md)"),
          ("live argument shared", owtext.live_shared,
           "a compiler-made global read by a live argument of a player rule"),
          ("no player to hold it", owtext.global_on_player, "a compiler-made player variable in a global rule"),
          ("Event Player where there is none", owtext.nobody_there,
           "run by a global rule or a global's initial value, where the game gives 0, and nothing said so")]


def still(ctx, declared, files, ow, flags):
    """What the text alone shows."""
    text = read(ow)
    found = []
    command = f"overrust compile main.ovr {' '.join(flags)}"
    for kind, look, why in STATIC:
        if hits := look(text, declared):
            found.append(Finding(kind, kind, ", ".join(f"`{n}` in rule \"{r}\"" for r, n in hits[:6]) + ": " + why,
                                 files, command, ow, stays_in_text(ctx, look, flags)))
    if names := owtext.undeclared(text):
        found.append(Finding("text", "a name the text does not declare", str(names), files, command, ow))
    if over := owtext.over_limits(text):
        found.append(Finding("limit", "over a limit", ", ".join(over), files, command, ow))
    return found


def stays_in_text(ctx, look, flags):
    def shows(files):
        with Work(files) as w:
            ow, refused = compile_files(ctx, w, flags)
        lines = [x for t in files.values() for x in t.splitlines()]
        return not refused and bool(look(read(ow), gen.declared(lines)))
    return shows


def shuffled(seed, items):
    items = list(items)
    random.Random(seed).shuffle(items)
    return items
