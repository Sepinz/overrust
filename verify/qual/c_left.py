"""Check 4: a `left` rule keeps nothing on the player who left, gives right results when bots leave, and
leaves every other rule's text as it is without the `left` rule.

The other rules are compared with the names of compiler-made variables blanked: which slot a local gets
is free, whether it is the player's or global is not. One documented reason for another text is kept out
by construction: "a parameter every call passes the same number is that constant inside"
(docs/language.md, "Subroutines"), so no argument here is a number. Nor does a result that only the
left rule reads count, so a rule that never runs reads every result. `--goal size` and `--experimental
outline` move repeated actions of all rules into shared subroutines, so the comparison leaves them out.
The third: `hoist` stores a repeated value once "when the goal says it pays", and a caller more can make
it pay. A pair that differs is compiled again without that pass, and counted when that settles it."""

import difflib
import re

import c_equivalence
import gen
import owtext
from core import Case, Finding, compile_files, pick_flags, read
from tool import Work

LEFT_SEEDS = 500_000        # so that this check does not draw the programs of `equivalence` again
NO_HOIST = "--no-opt=hoist"
PLAIN = [(), ("--no-opt",), ("--goal", "speed"), ("--portable",), ("--experimental", "condition-order,operand-order")]


def cases(ctx, seeds, start=0):
    for seed in range(start, start + seeds):
        for mode in ("nowait", "player"):
            yield Case("left", f"run/{mode}/{seed}",
                       lambda c, m=mode, s=seed: c_equivalence.run(c, m, s + LEFT_SEEDS, True))
            yield Case("left", f"others/{mode}/{seed}", lambda c, m=mode, s=seed: others(c, m, s))


def outlines(extra):
    """Whether `--flags` turn on outlining, which this comparison has to leave out."""
    pairs = list(zip(extra, extra[1:]))
    return ("--goal", "size") in pairs or any(a == "--experimental" and ({"all", "outline"} & set(b.split(",")))
                                              for a, b in pairs)


def others(ctx, mode, seed):
    if outlines(getattr(ctx.exe, "extra", ())):
        ctx.count("left: not compared, as --flags outline repeated actions across rules")
        return []
    program = gen.generate(seed, mode, True, vary=True)
    flags = PLAIN[seed % len(PLAIN)]
    files = program.text()
    main = files["main.ovr"].splitlines()
    start = next(i for i in range(len(main)) if main[i:i + len(program.left_lines)] == program.left_lines)
    without = {**files, "main.ovr": "\n".join(main[:start] + main[start + len(program.left_lines):]) + "\n"}
    with_left, refused = text_of(ctx, files, flags)
    if refused:
        return [refused]
    alone, refused = text_of(ctx, without, flags)
    if refused:
        return [refused]
    ctx.count("left: programs compared with and without the left rule")
    found = changed_rules(program.declared, with_left, alone)
    if found and "--no-opt" not in flags:
        a, _ = text_of(ctx, files, (*flags, NO_HOIST))
        b, _ = text_of(ctx, without, (*flags, NO_HOIST))
        if a and b and not changed_rules(program.declared, a, b):
            ctx.count("left: another rule differs only in what is hoisted")
            return []
        if a and b and all(only_stores(x, y) for _, x, y in changed_rules(program.declared, a, b)):
            title, x, y = changed_rules(program.declared, a, b)[0]
            return [Finding("other rule changed", "a left rule leaves a dead store in another rule, or takes one away",
                            f"rule \"{title}\"", files, f"overrust compile main.ovr {' '.join(flags)} {NO_HOIST}, with "
                            "and without the left rule", f"with:\n{x}\n\nwithout:\n{y}", None, True)]
    return [Finding("other rule changed", "a left rule changes another rule's text",
                    f"rule \"{title}\"", files, f"overrust compile main.ovr {' '.join(flags)}, with and without the "
                    "left rule", f"with:\n{a}\n\nwithout:\n{b}", stays(ctx, flags))
            for title, a, b in found[:1]]


def only_stores(a, b):
    """The texts differ by whole stores to compiler-made variables that one has and the other lacks. A store
    whose value is read again would change a later line too, or the result, which the `run` cases judge."""
    diff = [x for x in difflib.ndiff(b.splitlines(), a.splitlines()) if x[0] in "+-"]
    return len({x[0] for x in diff}) == 1 and all(re.match(r"[+-]\s+(Global|Event Player)\.\? = ", x) for x in diff)


def text_of(ctx, files, flags):
    """(the parsed text or None, the Finding when it was refused)"""
    with Work(files) as w:
        ow, refused = compile_files(ctx, w, flags)
    return (None, refused) if refused else (read(ow), None)


def changed_rules(declared, with_left, without):
    """Rules of the text without the left rule that the other text lacks or has otherwise. A subroutine
    only one of the texts has is a copy the compiler named for itself: its name is blanked, and it is
    looked for by its text."""
    old, new = set(without.subs) - set(with_left.subs), set(with_left.subs) - set(without.subs)
    mine = {(owtext.event(r), r.title): owtext.anonymous(r, declared, with_left, new) for r in with_left.rules}
    out = []
    for r in without.rules:
        b = owtext.anonymous(r, declared, without, old)
        key = (owtext.event(r), r.title)
        if key in mine:
            same = mine[key] == b
        else:
            same = b in mine.values()
        if not same:
            out.append((r.title, mine.get(key) or nearest(b, mine.values()), b))
    return out


def nearest(text, others):
    """A copy renamed and changed is shown with the most like it, so that `only_stores` can judge them."""
    copies = [x for x in others if "?sub;" in x] if "?sub;" in text else []
    best = max(copies, key=lambda x: difflib.SequenceMatcher(None, x, text).ratio(), default=None)
    return best or "(no rule of that name or text)"


def stays(ctx, flags):
    def shows(files):
        lines = files["main.ovr"].splitlines()
        try:
            i = next(k for k, x in enumerate(lines) if " on left(" in x)
            j = next(k for k in range(i, len(lines)) if lines[k].startswith("}"))
        except StopIteration:
            return False
        alone = {**files, "main.ovr": "\n".join(lines[:i] + lines[j + 1:]) + "\n"}
        if any("--no-opt" == x for x in flags):
            calm = flags
        else:
            calm = (*flags, NO_HOIST)
        (a, no), (b, nor) = text_of(ctx, files, calm), text_of(ctx, alone, calm)
        names = gen.declared([x for t in files.values() for x in t.splitlines()])
        return not no and not nor and bool(changed_rules(names, a, b))
    return shows
