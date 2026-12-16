"""Check 8: the released version against the build under test, on every public program.

Every tracked .ovr of the repository and every code block of the docs, as it stands and, for a block that
neither version takes, as the body of a rule. A program newly refused needs a reason from REFUSED; a
changed text needs one from `why_changed`. What has none is a finding."""

import os
import re
import subprocess

import owtext
from core import Case, Finding, broken, command_of
from tool import Work, first_error, simulate

KEEP = (".ovr", ".toml", ".lock", ".ow", ".png", ".json")
BLOCK = re.compile(r"^```(?:rust|ovr|overrust)?[^\S\n]*\n(.*?)^```", re.M | re.S)
# (code, what the message or the program must have, the reason), from CHANGELOG.md after 1.0.0-rc.4.
REFUSED = [
    ("E0313", r"\b(add|subtract)\(", "`add` and `subtract` of a vector and a number are a number"),
    ("E0451", r"\b(add|subtract)\(|Any", "`add` of a vector and a number, or an option of the wrong type through `Any`"),
    ("E0420", r"\b(add|subtract)\(", "`add` and `subtract` of a vector and a number are a number"),
    ("E0418", r"\b(add|subtract)\(", "`add` and `subtract` of a vector and a number are a number"),
    ("E0549", r"index_of", "`index_of` of an array in an array of arrays never finds it"),
    ("E0500", r"on left\b", "the copy of a subroutine for `left` rules does not fit"),
    ("E0309", r"on left\b", "the copy of a subroutine for `left` rules does not fit"),
    ("E0455", r"on left\b", "a local of the copy for `left` rules is a global variable")]
MADE = re.compile(r"_")                     # compiler-made names that are nobody's result
SIZE = re.compile(r"predicts \d+ elements")
ROWS = "Index Of Array Value(Mapped Array("
DESTROY = re.compile(r"^\s*Destroy [\w ]+\(Null\);\n", re.M)


def cases(ctx, _seeds, _start=0):
    files = tracked(ctx.repo)
    for path in files:
        if path.endswith(".ovr"):
            yield Case("sweep", path, lambda c, p=path: compare(c, *package(c.repo, p, files), p))
    for path in files:
        if path.endswith(".md") and path.startswith(("docs/", "README", "CHANGELOG")):
            with open(os.path.join(ctx.repo, path), encoding="utf-8") as f:
                for i, code in enumerate(BLOCK.findall(f.read())):
                    yield Case("sweep", f"{path}#{i}", lambda c, t=code, n=f"{path}#{i}": block(c, t, n))


def tracked(repo):
    r = subprocess.run(["git", "ls-files", "-z"], cwd=repo, capture_output=True, text=True, encoding="utf-8",
                       check=True, timeout=60)
    return [x for x in r.stdout.split("\0") if x and not x.startswith("verify/qual/")]


def package(repo, path, files):
    """The files beside a program, two levels up for the packages it names, and its path among them."""
    with open(os.path.join(repo, path), encoding="utf-8") as f:
        text = f.read()
    if not re.search(r"^\s*(pub )?(mod|use|import)\b|include|image", text, re.M) and "/" not in path.removeprefix("verify/") \
            or path.startswith("crates/overrust-compiler/tests/"):
        return {path: text}, path
    top = os.path.dirname(os.path.dirname(path)) if path.startswith(("docs/rfcs", "examples/")) else os.path.dirname(path)
    out = {}
    for name in files:
        if name.endswith(KEEP[:3]) and (os.path.dirname(name) == top or name.startswith(top + "/")):
            with open(os.path.join(repo, name), encoding="utf-8") as f:
                out[name] = f.read()
    return out, path


def block(ctx, code, name):
    if not re.search(r"^\s*(rule|fn|global|player|let|struct|impl|for|if|#\[|const|enum|\w+\()", code, re.M):
        return []
    whole = compare(ctx, {"main.ovr": code}, "main.ovr", name, last=False)
    if whole is None:
        body = 'rule "block" on each_player(team: All, player: All) {\n' + code + "}\n"
        whole = compare(ctx, {"main.ovr": body}, "main.ovr", name)
    return whole


def compare(ctx, files, path, name, last=True):
    """Findings of one program; None when both versions refuse it and another form of it is still to come."""
    with Work(files) as w:
        old = ctx.baseline.compile(w.path, "-q", "--no-analysis", "--offline", file=path)
        new = ctx.patient("compile", lambda limit: ctx.exe.compile(w.path, "-q", "--no-analysis", "--offline", file=path,
                                                                   limit=limit))
    if not last and old.code and new.code and not new.timed_out:
        return None
    if broken(new):
        return [Finding(broken(new), f"{broken(new)}: compile", name, files, command_of(new), new.err[-2000:])]
    if old.code and new.code:
        ctx.count("sweep: refused by both")
        return []
    if old.code:
        ctx.count("sweep: newly accepted")
        listed(ctx, "newly accepted", f"rc.4 said {first_error(old)}", name)
        return []
    if new.code:
        return refused(ctx, files, path, name, new)
    if old.out == new.out:
        ctx.count("sweep: same text")
        return []
    why = why_changed(old.out, new.out) or optimiser(ctx, files, path, old.out, new.out) or forms(ctx, old.out, new.out)
    ctx.count("sweep: changed text")
    listed(ctx, "changed text", why or "no reason known", name)
    return [] if why else [Finding("sweep", "changed text without a known reason", name, files, command_of(new),
                                   f"rc.4:\n{old.out}\n\nbuild:\n{new.out}")]


def forms(ctx, old, new):
    """Under `--flags` with experimental passes, `const-forms` writes the numbers 1 and 0 as True and False (the
    game takes either); rc.4 had no such pass. Only that, and only then: otherwise None."""
    extra = getattr(ctx.exe, "extra", ())
    if "--experimental" not in extra:
        return None
    plain = [re.sub(r"\bTrue\b", "1", re.sub(r"\bFalse\b", "0", x)) for x in (old, new)]
    if plain[0] != plain[1] and shape(plain[0]) != shape(plain[1]):
        return None
    return "an experimental pass writes 1 and 0 as True and False (const-forms; checked in game, not here)"


def optimiser(ctx, files, path, old, new):
    """The optimiser's choice only: without it the texts agree, and with it they end with the same values."""
    with Work(files) as w:
        a, b = (x.compile(w.path, "--no-opt", "-q", "--no-analysis", "--offline", file=path) for x in (ctx.baseline, ctx.exe))
        if a.code or b.code:
            return None
        lowered = not (a.out == b.out or why_changed(a.out, b.out))
        ends = [simulate(ctx.sim, w.path, ow, 20, None)[0] for ow in (old, new)]
    if None in ends:
        return None
    both = {n for n in ends[0] if n in ends[1] and not MADE.match(n)}
    # verify/verify.ovr shows its own number of elements, which is what the optimiser changes.
    if not both or any(SIZE.sub("", str(ends[0][n])) != SIZE.sub("", str(ends[1][n])) for n in both):
        return None
    if lowered:     # 27445ad3 folds locals before the optimiser (its fix of N3): listed, so a reader sees which
        return "lowered otherwise, before the optimiser; the final values are the same"
    return "the optimiser chooses otherwise; the text without it, and the final values with it, are the same"


def refused(ctx, files, path, name, r):
    code, text = first_error(r) or ("?", r.err[:200])
    ctx.count("sweep: newly refused")
    why = next((reason for c, has, reason in REFUSED if c == code and re.search(has, files[path] + text)), None)
    listed(ctx, "newly refused", f"{code}: {why or 'no reason known'}", name)
    return [] if why else [Finding("sweep", f"newly refused {code}", f"{name}: {code}: {text}", files, command_of(r),
                                   r.err[:3000])]


def listed(ctx, kind, why, name):
    ctx.notes.setdefault(f"sweep, {kind}", {}).setdefault(why, []).append(name)


def why_changed(old, new):
    """The first documented reason that accounts for the whole difference, or None."""
    if shape(old) == shape(new):
        return "other names or slots for compiler-made variables only"
    dropped = DESTROY.sub("", old)
    if dropped != old and shape(dropped) == shape(new):
        return "destroys of a null text are dropped"
    if ROWS in new and ROWS not in old:
        return "`index_of` on an array of arrays finds the row (rc.4 gave the game's flattened index)"
    a, b = owtext.parse(dropped), owtext.parse(new)
    left = {r.title for t in (a, b) for r in t.rules if "Player Left Match;" in "".join(r.event)}
    if left:
        same = [r.title for r in b.rules if r.title not in left and r.title not in subs_of(b, left)]
        mine = {r.title: owtext.anonymous(r, set(), a) for r in a.rules}
        if all(mine.get(t) == owtext.anonymous(r, set(), b) for r in b.rules for t in [r.title] if t in same):
            return "a `left` rule and what it calls keep their locals in globals"
    return None


def subs_of(text, titles):
    """The subroutines the rules of these titles run, themselves or through others."""
    return {r.title for r in owtext.reach(text, [r for r in text.rules if r.title in titles])} - set(titles)


def shape(ow):
    text = owtext.parse(ow)
    return [(r.title, owtext.anonymous(r, set(), text)) for r in text.rules]
