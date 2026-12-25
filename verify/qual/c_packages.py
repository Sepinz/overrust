"""Check 1, in packages: a test anywhere in the tree leaves the app as it is.

docs/packages.md: dependencies "cost the mode only what it uses", and docs/testing.md leaves tests out of
every other build. So the app's output is the same whatever tests the app has, its library has, the
library's library has, and whatever those tests use: parts of a library the mode does not, or a package of
test helpers that no mode uses at all. Every library keeps globals, player variables, a subroutine and a
rule that never ends, so anything that comes along shows."""

import os
import random

from c_isolation import Mode, beside, difference, messages, outputs, patient
from core import Case, Finding, command_of, pick_flags, verdict
from tool import Work

def cases(ctx, seeds, start=0):
    for seed in range(start, start + seeds):
        yield Case("packages", f"tree/{seed}", lambda c, s=seed: run(c, s))


def library(r, name, deps):
    """A package's items. `pub` functions: `plain` uses nothing, `kept` a global, `sub` is a subroutine, and
    `lower` calls the library below."""
    below = deps[0] if deps else None
    parts = [[f"global {name}_seen: Number = {r.randint(2, 9)};", f"global {name}_ticks: Number;",
              f"player {name}_mark: Number = {r.randint(2, 9)};"],
             ["pub fn plain(x: Number) -> Number {", f"    return x * {r.randint(2, 9)} + 1;", "}"],
             ["pub fn kept(x: Number) -> Number {", f"    return x * 2 + {name}_seen;", "}"],
             ["#[subroutine]", "pub fn sub(x: Number) -> Number {", f"    let a = x * {name}_seen;", "    wait(0.1);",
              "    return a + x * x;", "}"],
             ["pub fn marked(p: Player) -> Number {", f"    return p.{name}_mark;", "}"],
             ["pub fn lower(x: Number) -> Number {", f"    return {below}::{r.choice(['plain', 'kept'])}(x) + 1;" if below
              else "    return x + 3;", "}"],
             [f'rule "{name} clock" {{', "    loop {", "        wait(1);", f"        {name}_ticks += 1;", "    }", "}"]]
    if r.random() < 0.5:
        parts.append([f'rule "{name} death" on died(team: All, player: All) {{', f"    {name}_mark += 1;", "}"])
    return [x for p in parts for x in p]


CALLS = ["assert({p}plain(2) > 0);", "assert({p}kept(2) > 0);", "let a = {p}sub(2);\n    assert(a > 0);",
         "assert({p}marked(host_player()) == 0 || true);", "assert({p}lower(1) > 0);"]


def tests(r, name, deps):
    """Tests of one package: of its own functions, of its library and of the helpers."""
    out = []
    for i in range(r.randint(1, 2)):
        out += ["#[test]", f"fn {name}_checks_{i}() {{"]
        places = [f"{d}::" for d in deps] + ["tk::"] * (name != "tk") + ([""] if name != "app" else [])
        out += ["    " + r.choice(CALLS).replace("{p}", r.choice(places)) for _ in range(r.randint(1, 3))]
        out += ["}"]
    return out


def tree(seed):
    """({path: lines of the mode}, {package: lines of its tests})"""
    r = random.Random(f"packages/{seed}")
    deps = {"app": ["kit"] + ["base"] * (r.random() < 0.4), "kit": ["base"] * (r.random() < 0.7), "base": [], "tk": []}
    mode = {}
    for name, below in deps.items():
        listed = [*below, *(["tk"] if name != "tk" else [])]
        entry = "main.ovr" if name == "app" else "lib.ovr"
        mode[f"{name}/overrust.toml"] = [
            "[package]", f'name = "{name}"', 'version = "0.1.0"', 'overrust = "1.0"', f'entry = "{entry}"', "",
            "[dependencies]", *(f'{d} = {{ path = "../{d}" }}' for d in listed)]
        if name != "app":
            mode[f"{name}/{entry}"] = library(r, name, below)
    uses = r.sample(["kit::plain(2)", "kit::kept(3)", "kit::sub(4)", "kit::lower(5)"], r.randint(0, 2))
    if "base" in deps["app"] and r.random() < 0.5:
        uses.append("base::kept(6)")
    mode["app/main.ovr"] = ["global total: Number;", "player kills: Number;",
                            'rule "counts" on died(team: All, player: All) {', "    kills += 1;", "    total += kills;", "}",
                            'rule "uses" {', "    wait(1);", *(f"    total += {u};" for u in uses), "}"]
    return mode, {name: tests(r, name, deps[name]) for name in ("app", "kit", "base", "tk")}


def entry(name):
    return f"{name}/main.ovr" if name == "app" else f"{name}/lib.ovr"


def joined(mode, tested, who):
    return {path: "\n".join(lines + (tested[path.split("/")[0]] if path.split("/")[0] in who and path.endswith(".ovr")
                                     else [])) + "\n" for path, lines in mode.items()}


class App:
    """The app's folder of a tree, as the other checks know a folder."""

    def __init__(self, work):
        self.path, self.root, self.files = os.path.join(work.path, "app"), work.path, work.files


def run(ctx, seed):
    mode, tested = tree(seed)
    first = {entry(n): len(mode[entry(n)]) + 1 for n in tested}
    first["main.ovr"] = first["app/main.ovr"]
    flags, found = pick_flags(seed), []
    with Work(joined(mode, tested, ())) as work:
        app = App(work)
        r = patient(ctx, app, flags)
        if r.code != 0:
            return [verdict(ctx, r, work.files, flags)[1]]
        plain = Mode(r.out, messages(ctx, app, flags, first), outputs(ctx, app, flags, seed), work.files, first, flags)
    for who in (("app",), ("kit",), ("base",), ("tk",), tuple(tested)):
        files = joined(mode, tested, who)
        with Work(files) as work:
            found += against(ctx, App(work), plain, files, who)
    seen = {}
    for f in found:
        seen.setdefault(f.signature, f)
    return list(seen.values())


def against(ctx, app, plain, files, who):
    where = "the app's own tests" if who == ("app",) else "a dependency's tests" if len(who) == 1 else "tests everywhere"
    s = patient(ctx, app, plain.flags)
    ctx.count("packages: trees compared")
    if s.code != 0:
        f = verdict(ctx, s, files, plain.flags)[1]
        f.signature = f"{where}: {f.signature}"
        return [f]
    if s.out != plain.text:
        return [Finding("packages", f"{where} change the app's text", f"tests in {', '.join(who)}: "
                        f"{difference(plain.text, s.out)}", files, command_of(s),
                        f"with tests:\n{s.out}\n\nwithout:\n{plain.text}", stays(ctx, plain.flags))]
    return beside(ctx, app, plain, f"tests in {', '.join(who)}", files)


def stays(ctx, flags):
    """For the reducer: the tree without its tests compiles, to another text."""
    def shows(files):
        bare, any_test = {}, False
        for path, text in files.items():
            lines = text.splitlines()
            cut = next((i for i, x in enumerate(lines) if x.startswith("#[test")), len(lines))
            any_test |= cut < len(lines)
            bare[path] = "\n".join(lines[:cut]) + "\n"
        if not any_test:
            return False
        out = []
        for tree_ in (bare, files):
            with Work(tree_) as w:
                r = ctx.exe.compile(App(w).path, *flags, "-q", "--no-analysis", limit=3)
            if r.code != 0:
                return False
            out.append(r.out)
        return out[0] != out[1]
    return shows
