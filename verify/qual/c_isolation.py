"""Check 1: tests are not part of the mode.

docs/testing.md: "Tests are left out of every other build: `compile`, `stats` and the rest never emit
them, and they cost the mode no elements." So every output that describes the mode must be the same
bytes whatever the tests are, and a test may add messages about itself only. The same page: a test that
calls the mode's subroutines must be right too, where nothing can run beside it.

The docs say nothing of a `#[subroutine]` or a global that only tests use. What a build does with them is
recorded (see `helpers`) and not judged. A plain function is inlined, so one no rule calls has no output
(docs/language.md, "Functions"), and that is judged."""

import json
import random
import re
from dataclasses import dataclass

import c_live
import gen
import lang
from core import Case, Finding, command_of, pick_flags, verdict
from shapes import shape
from tool import Work, messages_of

OWN_FILE = "tests9.ovr"
# Subroutines of the mode that no rule runs: the build emits them, and a test must not change how.
IDLE = ["global seen9: Number;", "#[subroutine]", "fn idle9(n: Number) -> Number {", "    let a = n * 2;", "    wait(0.1);",
        "    seen9 += a;", "    return a + n;", "}", "#[subroutine]", "fn idle9_outer() {", "    let b = idle9(3);",
        "    seen9 = b * b;", "}"]
IDLE_TEST = ["#[test(seconds: 20)]", "fn idles9() {", "    wait(3);", "    assert_eq(idle9(5), 15);", "    idle9_outer();",
             "    assert_eq(seen9, 81);", "}"]
REPORTS = [("stats",), ("stats", "--by-function", "--variables"), ("explain",), ("cost", "--seconds", "3", "--json"),
           ("cost", "--seconds", "3")]


def cases(ctx, seeds, start=0):
    for seed in range(start, start + seeds):
        for mode in ("shape", "live", "nowait", "player"):
            yield Case("isolation", f"{mode}/{seed}", lambda c, m=mode, s=seed: run(c, m, s))
    yield Case("isolation", "helpers", helpers)


TRIES = 50                  # calls drawn for one test, at most


def source(mode, seed):
    """(files of the mode alone, its tests, whether the tests must pass, whether the mode is right)"""
    r = random.Random(f"isolation/{mode}/{seed}")
    if mode == "shape":
        s = shape(seed)
        return s.files, s.tests, False, s.valid
    if mode == "live":
        files, _ = c_live.program(seed)
        if "// inlined" in files["main.ovr"]:
            # An inlined function that names the event player is an error in a test, and rightly: the test is
            # a rule without one. Only tests that do not call it are tried.
            return files, [["#[test]", "fn looks() {", "    assert(total == 0);", "}"]], False, True
        calls = re.findall(r"^    ((?:via|show|S::show|\(S \{).*\));$", files["main.ovr"], re.M)
        call = next(c for c in calls if "event_player()" in c)
        call = call.replace(gen.ME + " + 1", "3")
        return files, [["#[test]", "fn shows() {", f"    {call};", "    assert(total == 0);", "}"],
                       ["#[test(players: 2)]", "fn shows_later() {", "    wait(0.2);", f"    {call};", "}"]], False, True
    p = gen.generate(seed + 700_000, mode)
    w, g = lang.Writer(p.fns), gen.Gen(r, mode)
    g.fns = p.fns
    tests = []
    for i in range(3):
        for _ in range(TRIES):              # a program whose every call is too big gets fewer tests
            e = g.call([], len(p.fns), lit=r.choice([None, 5]), f=r.choice([f for f in p.fns if f.sub]))
            try:
                want = g.expect(e, {})
                break
            except lang.TooBig:
                continue
        else:
            continue
        tests.append(["#[test(seconds: 20)]", f"fn gives_{i}() {{",
                      "    wait(3);",       # the initialisers, which share a test's storage, are done by then
                      f"    let got = {w.expr(e)};",
                      f"    assert_eq(got, {want});", "}"])
    tests.append(["#[test]", "fn writes() {", "    cfg = 5;", "    zero = 1;", "    tab = [1];", "    ready = 7;",
                  "    for i in 0..3 {", "        acc += i;", "        wait(0.1);", "    }", "    assert(cfg == 5);", "}"])
    return p.text(), tests, True, True


# Tests that use what the mode does not: a function per type, a constant, a closure, a subroutine of their
# own that calls the mode's, a trait, texts and arrays, and the mode's variables written as other types.
# Only plain functions, constants and types are declared beside them, which have no output of their own.
RICH = {
    "a test with generics": ["fn twice_of<Q9>(_x: Q9, n: Number) -> Number {", "    let mut own9 = n;",
                             "    own9 += n;", "    return own9;", "}", "#[test]", "fn generics() {",
                             "    assert_eq(twice_of(true, 2) + twice_of(vector(1, 2, 3), 3), 10);", "}"],
    "a test with a constant and closures": [
        "const LIMIT9: Number = 2;", "fn count9(xs: [Number], keep: fn(Number) -> Bool) -> Number {",
        "    return xs.filter(keep).len();", "}", "#[test]", "fn closures() {", "    let xs = [1, 2, 3, 4];",
        "    wait(0.1);", "    assert_eq(count9(xs, |x| x > LIMIT9), 2);", "    assert_eq(xs.sum(), 10);",
        "    assert_eq(xs.map(|x| x * 2).last(), 8);", "}"],
    "a test with types of its own": [
        "struct Box9 { v: Number, at: Vector }", "enum Mood9 { Calm, Angry(Number) }", "trait Size9 {",
        "    fn size(self) -> Number;", "}", "impl Size9 for Box9 {", "    fn size(self) -> Number {",
        "        return self.v;", "    }", "}", "#[test]", "fn types() {",
        "    let mut b = Box9 { v: 3, at: vector(0, 1, 0) };", "    b.v += 1;", "    let mut m = Mood9::Angry(b.v);",
        "    wait(0.1);", "    if let Mood9::Angry(n) = m {", "        assert_eq(n, b.size());", "    }",
        "    m = Mood9::Calm;", "    assert(m == Mood9::Calm);", "}"],
    "a test with texts, effects and loops": [
        "#[test(players: 6, seed: 4, seconds: 20, events: 5)]", "fn shows_much() {", "    let n = random_integer(1, 5);",
        "    create_hud_text(visible_to: all_players(), header: n, location: HudLocation::Top, "
        "reevaluation: HudReevaluation::VisibleToAndString);", "    for p in all_players() {",
        "        small_message(p, \"hello\");", "        wait(0.1);", "    }", "    assert(text_count() > 0);", "}"]}


def variants(tests, seed):
    """(name, the lines of the tests) of every way the tests may change."""
    r = random.Random(seed)
    flat = lambda ts: [x for t in ts for x in t]
    yield "one test", tests[0]
    yield "every test", flat(tests)
    yield "other order", flat(reversed(tests))
    yield "another body", [tests[0][0], tests[0][1], "    assert(true);", "}"]
    yield "other arguments", [re.sub(r"\b[1-9]\b", "4", x) if "(" in x and not x.startswith(("fn", "#")) else x
                               for t in tests for x in t]
    yield "an ignored test", [tests[-1][0], "#[ignore]", *tests[-1][1:]]
    helped = [x for t in tests for x in t[2:-1] if "assert" not in x and "let " not in x]
    yield "a helper function", [*flat(tests), "fn only_tests() {", "    let mut r = 2;", "    r += 1;",
                                *helped, "}", "#[test]", "fn helped() {", "    only_tests();", "}"]
    for name, lines in RICH.items():
        yield name, [*lines, *(flat(tests) if seed % 2 else [])]
    if len(tests) > 1:
        yield "one test twice", [*tests[-1], *[re.sub(r"^fn (\w+)", r"fn \1_again", x) for x in tests[-1]]]
        yield "other tests", flat(r.sample(tests, len(tests) - 1))


def beside_tests(lines):
    """The lines of a variant without its tests: the functions and types they use."""
    out, test = [], False
    for x in lines:
        test = test or x.startswith("#[test")
        if not test:
            out.append(x)
        elif x == "}":
            test = False
    return out


def with_tests(files, lines):
    """The tests go to the end of main.ovr, or to the file of their own where the program has one."""
    if OWN_FILE in files:
        return {**files, OWN_FILE: "\n".join(lines) + "\n"}
    return {**files, "main.ovr": files["main.ovr"] + "\n".join(lines) + "\n"}


def run(ctx, mode, seed):
    files, tests, pass_, valid = source(mode, seed)
    if seed % 3 == 1:
        files = {**files, "main.ovr": f"mod {OWN_FILE[:-4]};\n" + files["main.ovr"], OWN_FILE: ""}
    if seed % 4 == 2:
        files = {**files, "main.ovr": files["main.ovr"] + "\n".join(IDLE) + "\n"}
        tests = [IDLE_TEST, *tests]
    flags = pick_flags(seed)
    first = {"main.ovr": files["main.ovr"].count("\n") + 1, OWN_FILE: 1}
    with Work(files) as w:
        r = patient(ctx, w, flags)
        if r.code != 0:
            return [verdict(ctx, r, files, flags)[1]] if valid or r.timed_out else []
        mode_ = Mode(r.out, messages(ctx, w, flags, first), outputs(ctx, w, flags, seed), files, first, flags)
        found = []
        for name, lines in picked(ctx, tests, seed):
            found += against(ctx, w, mode_, name, lines)
            if any(f.kind == "hang" for f in found):
                return found
        if pass_ and not found:
            w.files = with_tests(files, [x for t in tests for x in t])
            w.put(w.files)
            found += tests_pass(ctx, w, flags)
    return once(found)


@dataclass
class Mode:
    """What the mode gives without a test."""
    text: str
    told: list
    seen: dict
    files: dict
    first: dict                 # the line where the tests of each file start
    flags: list


def once(found):
    """One finding of a kind for a program: its other variants say the same."""
    out = {}
    for f in found:
        out.setdefault(f.signature, f)
    return list(out.values())


def picked(ctx, tests, seed):
    sets = list(variants(tests, seed))
    if ctx.deep:
        return sets
    rest = sets[2:]
    return sets[:2] + [rest[(seed + k) % len(rest)] for k in (0, 4)]


# Variants whose changes are accepted for now and recorded as notes. Only a helper that names a package may
# bring that package's rules in (coordinator, 16 Dec); no variant here names one, so none is accepted: a plain
# function that only tests call changing the mode is N3.
ACCEPTED = set()


def against(ctx, w, mode, name, lines):
    """One set of tests against the mode without them: text, messages and reports."""
    found = compared(ctx, w, mode, name, lines)
    if name in ACCEPTED:
        for f in found:
            f.signature, f.note = f"{f.signature} (by a plain function, accepted)", True
    return found


def compared(ctx, w, mode, name, lines):
    w.files = with_tests(mode.files, lines)
    w.put(w.files)
    r = patient(ctx, w, mode.flags)
    ctx.count("isolation: compiles compared")
    if r.timed_out:
        return [verdict(ctx, r, w.files, mode.flags)[1]]
    if r.code != 0:
        return [refused(ctx, r, name, w.files, mode.first, mode.flags)]
    if r.out != mode.text:
        return [changed(ctx, w, mode, name, lines, r)]
    return beside(ctx, w, mode, name)


def beside(ctx, w, mode, name, files=None):
    """The text is the same: are the messages about the mode, and the reports?"""
    files, found = files or w.files, []
    now = messages(ctx, w, mode.flags, mode.first)
    if now is not None and mode.told is not None and now != mode.told:
        extra = [f"{'added' if m in now else 'removed'}: {m[:200]}" for m in sorted(set(now) ^ set(mode.told))]
        # Warnings a test only adds, about code no rule but a test reaches (a generic instantiated by a test,
        # a function only a test calls): the docs say nothing of them. Recorded; anything else fails.
        reached = set(now) >= set(mode.told) and all('"code": "W' in m for m in set(now) - set(mode.told))
        found.append(Finding("isolation", "a test adds warnings about code only tests reach" if reached else
                             "a test changes the messages about the mode",
                             f"{name}: " + "; ".join(extra[:3] or ["the same message, another count"]), files,
                             "overrust check main.ovr --message-format json", note=reached))
    seen = outputs(ctx, w, mode.flags, None, list(mode.seen))
    for what, a in mode.seen.items():
        b = seen.get(what, "(refused)")
        if a != b:
            found.append(Finding("isolation", f"a test changes {what}", f"{name}: {difference(a, b)}", files,
                                 f"overrust {what} main.ovr", f"with tests:\n{b}\n\nwithout:\n{a}"))
    return found


def changed(ctx, w, mode, name, lines, r):
    """The text differs: by a test, or by a plain function beside the tests that no rule calls."""
    files = w.files
    w.put(with_tests(mode.files, beside_tests(lines)))
    alone = patient(ctx, w, mode.flags)
    w.put(files)
    who = "a function only tests use" if alone.out == r.out else "a test"
    return Finding("isolation", f"{who} changes the compiled mode", f"{name}: {difference(mode.text, r.out)}", files,
                   command_of(r), f"with tests:\n{r.out}\n\nwithout:\n{mode.text}", stays(ctx, mode.flags))


def patient(ctx, work, flags):
    return ctx.patient("compile", lambda limit: ctx.exe.compile(work.path, *flags, "-q", "--no-analysis", limit=limit))


def refused(ctx, r, name, files, first, flags):
    code, text = re.findall(r"error\[(E\d+)\]: ([^\n]*)", r.err)[:1][0] if "error[" in r.err else ("?", r.err[:200])
    where = re.search(r"--> main\.ovr:(\d+)", r.err)
    inside = f"--> {OWN_FILE}" in r.err or where and int(where.group(1)) >= first["main.ovr"]
    what = "a test is refused" if inside else "a test makes the mode refused"
    return Finding("isolation", f"{what}: {code}", f"{name}: {code}: {text}", files, command_of(r), r.err[:3000],
                   stays(ctx, flags))


def stays(ctx, flags):
    """For the reducer: the program without its tests compiles, and with them it does not, or otherwise."""
    def shows(files):
        if OWN_FILE in files:
            return False            # kept whole: the reducer works on tests at the end of main.ovr
        lines, mode, depth = files["main.ovr"].splitlines(), [], False
        for x in lines:
            depth = depth or x.startswith(("#[test", "fn twice_of", "const LIMIT9", "struct Box9", "fn only_tests"))
            if not depth:
                mode.append(x)
            elif x == "}":
                depth = False
        if len(mode) == len(lines) or not any(x.startswith("rule ") for x in mode):
            return False
        with Work({**files, "main.ovr": "\n".join(mode) + "\n"}) as w:
            a = ctx.exe.compile(w.path, *flags, "-q", "--no-analysis", limit=3)
            w.put(files)
            b = ctx.exe.compile(w.path, *flags, "-q", "--no-analysis", limit=3)
            if ctx.baseline and ctx.baseline("check", "main.ovr", "-q", cwd=w.path).code != 0:
                return False
        return a.code == 0 and (b.timed_out or b.code != 0 or a.out != b.out)
    return shows


def difference(a, b):
    """The first line that differs."""
    x, y = a.splitlines(), b.splitlines()
    for i, (p, q) in enumerate(zip(x, y)):
        if p != q:
            return f"line {i + 1}: `{p.strip()[:120]}` without, `{q.strip()[:120]}` with"
    return f"{len(x)} lines without, {len(y)} with"


def in_tests(message, first):
    """Whether a message, or a place it points to, is in the tests. Paths are told by their end: a
    dependency's is written from another folder."""
    name = str(message.get("file") or "main.ovr").replace("\\", "/")
    return any((name == f or name.endswith("/" + f)) and (message.get("line") or 0) >= n for f, n in first.items())


def messages(ctx, work, flags, first):
    """Every message about the mode: those that neither start in the tests nor point there."""
    r, said = messages_of(ctx.exe, work.path, *flags)
    if r.timed_out:
        return None
    out = []
    for m in said:
        ctx.count("isolation: messages read")
        about = [m, *(x for x in m.get("related") or [] if isinstance(x, dict))]
        if any(in_tests(x, first) for x in about):
            continue
        out.append(nowhere(json.dumps(m, sort_keys=True), work))
    return sorted(out)


def nowhere(text, work):
    """The same text wherever the program's folder is: a dependency is named by its whole path."""
    return text.replace(json.dumps(work.root)[1:-1], "ROOT").replace(work.root, "ROOT")


def outputs(ctx, work, flags, seed, names=()):
    """What else claims to describe the mode, by name: the reports and the source map. `names` asks for the
    same ones again; one that is refused is left out."""
    reports = [x for x in REPORTS if " ".join(x) in names] if names else \
        REPORTS if ctx.deep else [REPORTS[seed % len(REPORTS)]]
    out = {}
    for args in reports:
        r = ctx.exe(args[0], "main.ovr", *args[1:], *flags, "-q", "--no-analysis", cwd=work.path)
        if r.code == 0:
            out[" ".join(args)] = nowhere("\n".join(x for x in r.out.splitlines() if not x.startswith("time ")), work)
            ctx.count(f"isolation: {args[0]} compared")
    r = ctx.exe.compile(work.path, *flags, "-q", "--no-analysis", "-o", "out.ow", "--source-map", "out.map")
    if r.code == 0:
        with open(f"{work.path}/out.map", encoding="utf-8") as f:
            out["the source map"] = nowhere(f.read(), work)
    return out


def tests_pass(ctx, work, flags):
    """Each test has one right answer. In the modes used only player rules run the subroutines, so with or
    without waits nothing else shares the storage of a test's calls."""
    r = ctx.exe("test", "main.ovr", *flags, "-q", "--message-format", "json", cwd=work.path)
    results = [json.loads(x) for x in r.out.splitlines() if x.startswith("{")]
    tests = [x for x in results if x.get("type") == "test"]
    ctx.count("isolation: tests run", len(tests))
    bad = [x for x in tests if x["result"] != "passed"]
    if not tests or bad:
        return [Finding("isolation", "a right test fails", f"{bad[0]['name']}: {bad[0].get('message')}" if bad else
                        f"no test ran: {r.err[:300]}", work.files, command_of(r), r.out[:3000])]
    return []


HELPERS = {"a #[subroutine] only a test calls": (["#[subroutine]", "fn only() {", "    total += 1;", "}"], "only();"),
           "a global only a test uses": (["global only_g: Number;"], "only_g = 1;"),
           "a player variable only a test uses": (["player only_p: Number;"], "host_player().only_p = 1;")}


def helpers(ctx):
    """What the docs leave open, written down for the reader."""
    mode = ["global total: Number;", 'rule "r" on died(team: All, player: All) {', "    total += 1;", "}"]
    for name, (lines, use) in HELPERS.items():
        text = [*mode, *lines, "#[test]", "fn t() {", f"    {use}", "}"]
        with Work({"main.ovr": "\n".join(text) + "\n"}) as w:
            r = ctx.exe.compile(w.path, "-q")
        ctx.notes[name] = ("is in the compiled mode" if "only" in r.out else "is not in the compiled mode") \
            if r.code == 0 else f"is refused: {r.err[:200]}"
    return []

