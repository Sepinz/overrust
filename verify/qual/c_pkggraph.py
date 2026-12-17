"""I1 over generated package graphs: `compile` gives the same bytes whether the packages the mode does not use
are declared or not (taken out of overrust.toml and their folders deleted). An error on one side only is a
finding. Round 10's escape: an unused `tk` whose `impl KT for KitS` names a struct of its own dependency `kit`
makes `compile` fail with E0330 on a0489e1d and 0508e56b, where rc.4 and dec9ee20 compile it.

Each difference is tried on the baseline (the released build, rc.5 by default; rc.4 before 17 December) too:
one the baseline has as well is known (N8b for a text difference:
a dependency's method of a shared name, N8's class; N10 for E0303: two unused packages that give a built-in type
methods of one name through different traits; `rc.4 too` for the rest, a label kept from rc.4), one it lacks is new.
Pairwise rows of `pkggraph.DIMS` in fast runs, 3-wise in deep, after the seeded cases (three of round 10,
`visible-costly` for mutant M17, `calls-unused` for M16 and M18).

A second oracle, for rows with `calls` = yes and the seeded `calls-unused`: the mode also calls, by method syntax,
a method an unused dependency's impl gives Number. I1 cannot judge that (without the package the mode does not
compile), so the declared project is judged alone: it must compile, and simulated it must give the value worked
out in Python. A refusal the baseline (the released build) has too is known (`<baseline> too`); one it lacks, or a
wrong value, is new.
Cannot see: Git dependencies, more than four packages, packages that use each other's globals or rules (the
language does not let them), and the order of dependencies in overrust.toml (always alphabetical here)."""

import os
import threading

import pkggraph
from core import Case, Finding, broken, command_of
from tool import Work, first_error, simulate

ROWS = {}
LOCK = threading.Lock()

KIT = {"kit/lib.ovr": "pub struct KitS { n: Number }\npub fn kmk() -> Number { return 1; }\n",
       "kit/overrust.toml": '[package]\nname = "kit"\n'}
TK_DEPS = '[package]\nname = "tk"\n\n[dependencies]\nkit = { path = "../kit" }\n'
MODE = ('global o: Number; struct S { n: Number } impl S { fn get(self) -> Number { return self.n * 2; } } '
        'rule "r" { let a = S { n: 3 }; o = a.get() + a.n; }\n')
MODE_Q = ('global o: Number; global q: Number; struct S { n: Number } impl S { fn get(self) -> Number { return '
          'self.n * 2; } } rule "r" { let a = S { n: 3 }; o = a.get() + a.n; q = kit::kmk(); }\n')
FIXED = {
    # rc5-round10/foreign-impl/fails and fails-solo
    "fails": ({"main.ovr": MODE, "overrust.toml": '[package]\nname = "app"\n\n[dependencies]\ntk = { path = "tk" }\n',
               "tk/overrust.toml": TK_DEPS, **KIT,
               "tk/lib.ovr": "use kit::KitS;\npub trait KT { fn zz(self) -> Number; }\n"
                             "impl KT for KitS { fn zz(self) -> Number { return 1; } }\n"},
              {"main.ovr": MODE}),
    # rc5-round10/foreign-impl/std-type and std-type-solo
    "std-type": ({"main.ovr": 'global o: Number; rule "r" { o = 9; }\n',
                  "overrust.toml": '[package]\nname = "app"\n\n[dependencies]\ntk = { path = "tk" }\n',
                  "tk/overrust.toml": '[package]\nname = "tk"\n',
                  "tk/lib.ovr": "use std::round::Round;\npub trait KT { fn zz(self) -> Number; }\n"
                                "impl KT for Round { fn zz(self) -> Number { return 1; } }\n"},
                 {"main.ovr": 'global o: Number; rule "r" { o = 9; }\n'}),
    # rc5-round10/foreign-impl/differs and differs-solo
    "differs": ({"main.ovr": MODE_Q, "overrust.toml": '[package]\nname = "app"\n\n[dependencies]\n'
                                                      'kit = { path = "kit" }\ntk = { path = "tk" }\n',
                 "tk/overrust.toml": TK_DEPS, **KIT,
                 "tk/lib.ovr": "use kit::KitS;\npub trait KT { fn get(&mut self) -> Number; }\n"
                               "impl KT for KitS { fn get(&mut self) -> Number { self.n += 1; return self.n; } }\n"
                               "pub fn mk() -> Number { return kit::kmk(); }\n"},
                {"main.ovr": MODE_Q, "overrust.toml": '[package]\nname = "app"\n\n[dependencies]\nkit = { path = "kit" }\n',
                 **KIT}),
    # rc5-final/mutants (M17 of mutate_src.py): a visible impl names its package's global and subroutine,
    # which must stay out of the mode
    "visible-costly": ({"main.ovr": 'global o: Number; rule "r" { o = 3; }\n',
                        "overrust.toml": '[package]\nname = "app"\n\n[dependencies]\ntk = { path = "tk" }\n',
                        "tk/overrust.toml": '[package]\nname = "tk"\n',
                        "tk/lib.ovr": "global base: Number = 5;\n#[subroutine]\nfn bump() { base += 2; }\n"
                                      "pub trait KT { fn zz(self) -> Number; }\n"
                                      "impl KT for Number { fn zz(self) -> Number { bump(); return self + base; } }\n"},
                       {"main.ovr": 'global o: Number; rule "r" { o = 3; }\n'}),
}
# rc5-final/mutants (M16 and M18 of mutate_src.py): the mode calls an unused package's impl for Number by method
# syntax; the I1 pair is the package declared or not, the mode not calling it
_TK_NUMBER = {"overrust.toml": '[package]\nname = "app"\n\n[dependencies]\ntk = { path = "tk" }\n',
              "tk/overrust.toml": '[package]\nname = "tk"\n',
              "tk/lib.ovr": "pub trait KT { fn zz(self) -> Number; }\n"
                            "impl KT for Number { fn zz(self) -> Number { return self + 1; } }\n"}
CALLED = {"calls-unused": ({"main.ovr": 'global o: Number; rule "r" { o = 9; }\n', **_TK_NUMBER},
                           {"main.ovr": 'global o: Number; rule "r" { o = 9; }\n'},
                           ({"main.ovr": 'global o: Number; rule "r" { o = 3.zz(); }\n', **_TK_NUMBER}, "o", 4))}


def cases(ctx, seeds, start=0):
    if start == 0:
        for name, (tree, alone) in FIXED.items():
            yield Case("pkggraph", f"fixed/{name}", lambda c, t=tree, a=alone: run(c, pkggraph.from_tree(t, a)))
        for name, (tree, alone, called) in CALLED.items():
            yield Case("pkggraph", f"fixed/{name}",
                       lambda c, t=tree, a=alone, k=called: run(c, pkggraph.from_tree(t, a, k)))
    key = (3 if ctx.deep else 2, start)
    if key not in ROWS:
        ROWS[key] = pkggraph.rows(*key)
    for i, row in enumerate(ROWS[key][:seeds]):
        yield Case("pkggraph", f"{start}/{i}", lambda c, row=row, i=i: run(c, pkggraph.graph(row, start * 100000 + i)))


def both(build, g, files_with=None, files_without=None):
    out = []
    for files in (files_with or g.files(True), files_without or g.files(False)):
        with Work(files) as w:
            out.append(build.compile(w.path, "-q", "--no-analysis"))
    return out


def differs(a, b):
    """None when the two sides agree, else what differs: ("text", line) or ("error", which side, code)."""
    if a.code == 0 and b.code == 0:
        if a.out == b.out:
            return None
        x, y = a.out.splitlines(), b.out.splitlines()
        k = next((i for i, (p, q) in enumerate(zip(x, y)) if p != q), min(len(x), len(y)))
        return ("text", f"line {k + 1}: `{(x[k] if k < len(x) else '').strip()[:100]}` declared, "
                        f"`{(y[k] if k < len(y) else '').strip()[:100]}` not")
    if (a.code == 0) != (b.code == 0):
        r = a if a.code else b
        code, text = first_error(r) or ("?", (r.err or r.out).strip()[:160])
        return ("error", f"{'declared' if a.code else 'not declared'}: {code}: {text}", code)
    return None                         # both refuse: the program is not this check's business


def refused(ctx, g, r):
    """Count a program both sides refuse by the code of the side without the unused packages, and keep the first
    program of each code under out/pkggraph/refused/CODE/ (files only, no finding): a generator mistake shows
    there as lost coverage."""
    code = (first_error(r) or ("?",))[0]
    ctx.count(f"pkggraph: both refuse {code}")
    out = getattr(ctx, "out", None)
    if not out:
        return
    folder = os.path.join(out, "pkggraph", "refused", code)
    with LOCK:
        if os.path.exists(folder):
            return
        os.makedirs(folder)
    for name, text in g.files(True).items():
        path = os.path.join(folder, "program", name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
    with open(os.path.join(folder, "refusal.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write(f"row {g.row}\n\nnot declared:\n{r.err[:4000]}\n")


def run(ctx, g):
    found, declared = compare(ctx, g)
    return found + calls(ctx, g, declared)


def calls(ctx, g, declared):
    """The second oracle: the mode that calls an unused package's impl compiles and gives its value. Not judged
    when the declared project without the call is refused already (I1 has that)."""
    if g.called is None:
        return []
    if declared is None or declared.code != 0:
        ctx.count("pkggraph: calls not judged, the declared project is refused without the call")
        return []
    files, name, want = g.called
    with Work(files) as w:
        r = ctx.exe.compile(w.path, "-q", "--no-analysis")
        how = broken(r)
        if how:
            return [Finding(how, f"{how}: compile", f"`{command_of(r)}`", files, command_of(r), r.err[-2000:])]
        if r.code != 0:
            code, text = first_error(r) or ("?", (r.err or r.out).strip()[:160])
            known = None
            if ctx.baseline is not None:
                with Work(files) as v:
                    if ctx.baseline.compile(v.path, "-q", "--no-analysis").code != 0:
                        known = f"{ctx.baseline.name} too"
            return [Finding("pkggraph", "a method of an unused package's impl is not found",
                            f"{code}: {text} (row {g.row})", files, "overrust compile main.ovr", r.err[:4000],
                            None, False, known)]
        values, s, clipped = simulate(ctx.sim, w.path, r.out, 1, None)
    ctx.count("pkggraph: calls of an unused impl judged")
    if values is None or clipped:
        return [Finding("pkggraph", "a method of an unused package's impl: no simulated result",
                        f"{s.err[:200]} (row {g.row})", files, "overrust compile main.ovr; overrust simulate",
                        s.out[-2000:])]
    if values.get(name) != want:
        return [Finding("pkggraph", "a method of an unused package's impl gives a wrong value",
                        f"{name} = {values.get(name)}, not {want} (row {g.row})", files,
                        "overrust compile main.ovr; overrust simulate", r.out[:4000])]
    return []


def compare(ctx, g):
    """I1: (findings, the declared side's compile, or None when a side broke)."""
    a, b = both(ctx.exe, g)
    for r in (a, b):
        how = broken(r)
        if how:
            return [Finding(how, f"{how}: compile", f"`{command_of(r)}`", g.files(True), command_of(r),
                            r.err[-2000:])], None
    if a.code and b.code:
        refused(ctx, g, b)
        return [], a
    d = differs(a, b)
    ctx.count("pkggraph: graphs compared")
    if d is None:
        return [], a
    known = None
    if ctx.baseline is not None:
        old = differs(*both(ctx.baseline, g))
        if old is not None and old[0] == d[0] and old[2:] == d[2:]:    # an error: the same code
            known = "N8b" if d[0] == "text" else "N10" if d[2] == "E0303" else "rc.4 too"
    kind = "the unused packages change the compiled mode" if d[0] == "text" else \
        "the unused packages decide whether the mode compiles"

    def shows(files):
        return False                    # the two sides are one program: reduced by hand

    return [Finding("pkggraph", kind, f"{d[1]} (row {g.row})", g.files(True),
                    "overrust compile main.ovr, with and without the unused dependencies in overrust.toml",
                    f"declared:\n{(a.out or a.err)[:6000]}\n\nnot declared:\n{(b.out or b.err)[:6000]}",
                    None, False, known)], a
