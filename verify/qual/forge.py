"""Feature programs: one program per row of a covering array over the features that test builds, packages
and limits interact through, with the values its source computes known in Python.

Dimensions (DIMS): packages (none, used by tests only, by the mode only, by both, nested), what a package
holds besides its function (an initialised global, a rule, a subroutine, an initialised player variable,
a trait with a provided method), the mode's initial values (global, player, a global only tests read, both),
traits (provided and required methods, a generic impl, an impl on Number), subroutines (plain, player, run
by a `left` or a `died` rule too), resource pressure (globals, player variables, subroutines, elements)
with a margin of 0 to 3 below the limit, the shape of the test, a method name the mode shares with code only
tests reach (std::timer's `stop(&mut self)` named by a test, or a `&mut self` method of the test-only package:
the scan of what may write a struct local must not see either), and the flags.

A package with a rule also has `{name}seen()`, what the rule did, and a right test reads it (`right_tk_rule`,
`right_kit_rule`): a rule of a package only tests use runs in the test's build. A test-only package with an
initialised player variable has `tkmarks()`, the sum over all players, and `right_tk_player` (2 players) reads it.

A program (`Program`) has the mode (main.ovr) with packages beside it, right tests named `right_*`,
wrong tests named `wrong_*` (the same assertion off by one, or `assert(false)`), a helper only tests call,
and the values (`want`) the mode's globals settle at, computed from the source here and not by any
compiler: `out_f`, `out_s`, `out_t`, `out_k` once the rule "main" has run (by 1 s)."""

import random
import re
from dataclasses import dataclass, field

import cover

PKG = ["none", "test_only", "mode_only", "shared", "nested"]
PKGFEAT = ["init", "rule", "sub", "player", "trait"]
INIT = ["none", "global", "player", "helper", "both"]
TRAIT = ["none", "provided", "required", "generic", "number"]
SUB = ["none", "plain", "player", "left", "died"]
PRESSURE = ["none", "globals", "players", "subs", "elements"]
MARGIN = [0, 1, 2, 3]
TEST = ["plain", "waits", "writes", "reads", "calls_fn", "calls_sub", "element_count", "failing"]
NAMES = ["none", "std_method", "pkg_method"]   # a method name the mode shares with code only tests reach
FLAGS = {"default": (), "size": ("--goal", "size"), "noopt": ("--no-opt",), "expall": ("--experimental", "all")}


def dims(experimental=()):
    """The dimensions; `experimental` adds each experimental pass alone as a level of `flags`."""
    flags = list(FLAGS) + [f"exp:{x}" for x in experimental]
    return [("pkg", PKG), ("pkgfeat", PKGFEAT), ("init", INIT), ("trait", TRAIT), ("sub", SUB),
            ("pressure", PRESSURE), ("margin", MARGIN), ("test", TEST), ("names", NAMES), ("flags", flags)]


def flags_of(level):
    return ("--experimental", level[4:]) if level.startswith("exp:") else FLAGS[level]


def rows(strength, seed, experimental=()):
    return cover.build(dims(experimental), strength, seed)


def toml(name, entry, **deps):
    return "\n".join(["[package]", f'name = "{name}"', 'version = "0.1.0"', 'overrust = "1.0"', f'entry = "{entry}"',
                      "", "[dependencies]", *(f'{n} = {{ path = "{p}" }}' for n, p in deps.items())]) + "\n"


@dataclass
class Program:
    row: dict
    seed: int
    mode: list = field(default_factory=list)            # main.ovr lines of the mode
    tests: list = field(default_factory=list)           # main.ovr lines only tests need: tests and the helper
    packages: dict = field(default_factory=dict)        # name: (lib lines, {dep: path})
    app_deps: dict = field(default_factory=dict)        # the app's dependencies: name: path
    test_only: set = field(default_factory=set)         # packages only tests use
    want: dict = field(default_factory=dict)            # the mode's settled globals
    right: list = field(default_factory=list)           # names of the tests that must pass
    wrong: list = field(default_factory=list)           # names of the tests that must fail
    filler: int = 0                                      # resource pressure: how many fillers
    flags: tuple = ()

    def files(self, tests=True, fill=None):
        """The project; without tests: no test, no helper, no package only tests use."""
        n = self.filler if fill is None else fill
        main = self.mode + fillers(self.row["pressure"], n) + (self.tests if tests else [])
        out = {"main.ovr": "\n".join(main) + "\n"}
        deps = {k: v for k, v in self.app_deps.items() if tests or k not in self.test_only}
        out["overrust.toml"] = toml("app", "main.ovr", **deps)
        for name, (lines, below) in self.packages.items():
            if tests or name not in self.test_only:
                out[f"{name}/lib.ovr"] = "\n".join(lines) + "\n"
                out[f"{name}/overrust.toml"] = toml(name, "lib.ovr", **below)
        return out


def fillers(kind, n):
    """Declarations that bring a mode close to a limit."""
    if kind == "globals":
        return [f"global fill{i}: Number;" for i in range(n)]
    if kind == "players":
        return [f"player pfill{i}: Number;" for i in range(n)]
    if kind == "subs":
        return ["global fills: Number;"] + [f"#[subroutine] fn sfill{i}() {{ fills += {i % 7 + 1}; }}" for i in range(n)] \
            + ['rule "fills" {', "    wait(3);", *(f"    sfill{i}();" for i in range(n)), "}"]
    if kind == "elements":            # in rules of at most 400 actions, under the game's size of a rule
        out = ["global bulk: [Number];"]     # each action differs, so that no pass can share or fold them
        for k in range(0, n, 400):
            out += [f'rule "bulk {k // 400}" {{', "    wait(3);",
                    *(f"    bulk[{i % 50}] = {i};" for i in range(k, min(n, k + 400))), "}"]
        return out
    return []


def package(r, name, feat, below=None):
    """(lib lines, the value of `{name}f(n)` as a function of n)."""
    a, b = r.randint(2, 5), r.randint(1, 9)
    lines, extra = [], (lambda n: 0)
    cfg = ""
    if feat == "init":
        c = r.randint(2, 9)
        lines.append(f"global {name}cfg: Number = {c};")
        cfg, extra = f" + {name}cfg", (lambda n, c=c: c)
    elif feat == "rule":
        lines += [f"global {name}ticks: Number;", f'rule "{name} rule" {{', "    wait(0.3);", f"    {name}ticks += 1;", "}",
                  f"pub fn {name}seen() -> Number {{", f"    return {name}ticks;", "}"]     # what the rule did
    elif feat == "player":
        lines += [f"player {name}mark: Number = {r.randint(2, 9)};",
                  f'rule "{name} each" on each_player(team: All, player: All) {{', f"    {name}mark += 1;", "}",
                  f"pub fn {name}marks() -> Number {{", "    let mut s = 0;", "    for p in all_players() {",
                  f"        s += p.{name}mark;", "    }", "    return s;", "}"]    # every player's, summed
    call = ""
    if feat == "sub":
        d = r.randint(1, 5)
        lines += ["#[subroutine]", f"pub fn {name}s(n: Number) -> Number {{", "    wait(0.1);", f"    return n + {d};", "}"]
        call, prev = f" + {name}s(n)", extra
        extra = lambda n, d=d, prev=prev: prev(n) + n + d
    if feat == "trait":
        lines += [f"trait {name.capitalize()}T {{", "    fn tv(self) -> Number;",
                  "    fn tw(self) -> Number {", "        return self.tv() * 2;", "    }", "}",
                  f"struct {name.capitalize()}S {{ v: Number }}",
                  f"impl {name.capitalize()}T for {name.capitalize()}S {{ fn tv(self) -> Number {{ self.v + 1 }} }}"]
        call, prev = call + f" + ({name.capitalize()}S {{ v: n }}).tw()", extra
        extra = lambda n, prev=prev: prev(n) + 2 * (n + 1)
    low = ""
    if below:
        low, prev = f" + {below[0]}::{below[0]}f(n)", extra
        extra = lambda n, prev=prev, f=below[1]: prev(n) + f(n)
    lines += [f"pub fn {name}f(n: Number) -> Number {{", f"    return n * {a} + {b}{cfg}{call}{low};", "}"]
    return lines, (lambda n: n * a + b + extra(n))


def program(row, seed):
    r = random.Random(f"forge/{seed}/{sorted(row.items())}")
    p = Program(row, seed, flags=flags_of(row["flags"]))
    kind = row["pkg"]
    feat = row["pkgfeat"]
    # packages: `kit` for the mode, `tk` for tests, `base` below `kit`
    kitf = tkf = None
    if kind in ("mode_only", "shared", "nested"):
        below = None
        if kind == "nested":
            lines, basef = package(r, "base", r.choice(PKGFEAT))
            p.packages["base"] = (lines, {})
            below = ("base", basef)
        lines, kitf = package(r, "kit", feat, below)
        p.packages["kit"] = (lines, {"base": "../base"} if below else {})
        p.app_deps["kit"] = "kit"
    tkfeat = None
    if kind in ("test_only", "nested"):
        tkfeat = feat if kind == "test_only" else r.choice(PKGFEAT)
        lines, tkf = package(r, "tk", tkfeat)
        p.packages["tk"] = (lines, {})
        p.app_deps["tk"] = "tk"
        p.test_only.add("tk")
    # the mode
    init = row["init"]
    k, a1, a2, h = r.randint(2, 9), r.randint(2, 6), r.randint(2, 6), r.randint(2, 9)
    cfg = k if init in ("global", "both") else 0
    m = p.mode
    m.append(f"global cfg: Number{f' = {k}' if cfg else ''};")
    m.append(f"global hcfg: Number = {h};")       # read only by tests and the helper
    m += ["global out_f: Number;", "global out_s: Number;", "global out_t: Number;", "global out_k: Number;",
          "global n_el: Number;", "global ready: Number;"]
    if init in ("player", "both"):
        m += [f"player pv: Number = {r.randint(2, 9)};"]
    else:
        m += ["player pv: Number;"]
    m += ["fn f(n: Number) -> Number {", f"    return n * {a1} + cfg;", "}"]
    p.want["out_f"] = 3 * a1 + cfg
    sub = row["sub"]
    if sub == "none":
        m += ["fn s(n: Number) -> Number {", f"    let x = n * {a2};", "    return x + cfg;", "}"]
    else:
        m += ["#[subroutine]", "fn s(n: Number) -> Number {", f"    let x = n * {a2};", "    wait(0.1);", "    return x + cfg;", "}"]
    p.want["out_s"] = 4 * a2 + cfg
    if sub == "player":
        m += ["#[subroutine(player)]", "fn ps(n: Number) {", "    wait(0.1);", "    pv += n;", "}",
              'rule "each" on each_player(team: All, player: All) {', "    ps(1);", "}"]
    elif sub == "left":
        m += ['rule "gone" on left(team: All, player: All) {', "    let a = s(1);", "}"]
    elif sub == "died":
        m += ['rule "dead" on died(team: All, player: All) {', "    let a = s(2);", "}"]
    trait = row["trait"]
    t_expr, t_val = "0", 0
    if trait in ("provided", "required"):
        m += ["trait T {", "    fn tv(self) -> Number;"]
        if trait == "provided":
            m += ["    fn tw(self) -> Number {", "        return self.tv() * 2 + cfg;", "    }"]
        m += ["}", "struct S { v: Number }", "impl T for S { fn tv(self) -> Number { self.v + 1 } }"]
        t_expr, t_val = ("(S { v: 5 }).tw()", 12 + cfg) if trait == "provided" else ("(S { v: 5 }).tv()", 6)
    elif trait == "generic":
        m += ["struct W<Q> { v: Q }", "impl<Q> W<Q> {", "    fn of(v: Q) -> Self { W { v } }", "}",
              "fn g<Q>(_t: Q, n: Number) -> Number {", "    return n + 1;", "}"]
        t_expr, t_val = "g(7, 5) + W::of(3).v", 9
    elif trait == "number":
        m += ["trait T {", "    fn tv(self) -> Number;", "}", "impl T for Number { fn tv(self) -> Number { self * 3 } }"]
        t_expr, t_val = "(4).tv()", 12
    p.want["out_t"] = t_val
    k_expr, k_val = ("kit::kitf(2)", kitf(2)) if kitf else ("0", 0)
    p.want["out_k"] = k_val
    names = row.get("names", "none")
    m_lines = []
    if names != "none":
        m += ["global out_m: Number;", "struct Sm { n: Number }", "impl Sm { fn stop(self) -> Number { return self.n * 2; } }"]
        m_lines = ["    let sm = Sm { n: 3 };", "    out_m = sm.stop() + sm.n;"]
        p.want["out_m"] = 9
    m += ['rule "main" {', "    wait(0.2);", "    out_f = f(3);", f"    out_t = {t_expr};", f"    out_k = {k_expr};",
          "    out_s = s(4);", *m_lines, "    ready = 1;", "}"]
    if row["test"] == "element_count":
        m += ['rule "count" {', "    n_el = element_count!();", "}"]
    # tests: the helper, one right and one wrong test of the row's shape, and one that uses each package
    t = p.tests
    t += ["fn helper(n: Number) -> Number {", "    return n * 2 + hcfg;", "}"]
    body, value = shape(row["test"], p, a1, a2, h, tkf, kitf)
    add_test(p, "right_" + row["test"], body, value, True)
    add_test(p, "wrong_" + row["test"], body, None if row["test"] == "failing" else off_by_one(value), False)
    if tkf:
        add_test(p, "right_uses_tk", ["    let x = tk::tkf(2);"], ("x", tkf(2)), True)
    if kitf and kind != "mode_only":
        add_test(p, "right_uses_kit", ["    let x = kit::kitf(1);"], ("x", kitf(1)), True)
    # A package's rule the test relies on: it has run once by 1 s (0.3 s in). For the test-only package this is
    # a helper's rule, which only the test's build has (mutant M21 of mutate_src.py leaves it out).
    if tkfeat == "rule":
        add_test(p, "right_tk_rule", ["    wait(1);", "    let x = tk::tkseen();"], ("x", 1), True)
    # A player variable of the test-only package with an initial value, in a test with 2 players: its initial
    # value is moved into the test, then the package's `each_player` rule adds 1 (mutant M26 does not move it).
    if tkfeat == "player":
        mark = next(int(x.split("= ")[1].rstrip(";")) for x in p.packages["tk"][0] if x.startswith("player tkmark"))
        add_test(p, "right_tk_player", ["    wait(1);", "    let x = tk::tkmarks();"], ("x", 2 * (mark + 1)), True,
                 players=2)
    if kitf and kind != "mode_only" and feat == "rule":
        add_test(p, "right_kit_rule", ["    wait(1);", "    let x = kit::kitseen();"], ("x", 1), True)
    if names == "std_method":
        add_test(p, "right_std_timer", ["    let c = std::timer::Countdown::of(3);"], ("min(c.remaining(), 2)", 2), True)
    elif names == "pkg_method":
        if "tk" not in p.packages:
            p.packages["tk"] = (["pub fn tkm(n: Number) -> Number {", "    return n + 1;", "}"], {})
            p.app_deps["tk"] = "tk"
            p.test_only.add("tk")
            add_test(p, "right_uses_tkm", ["    let x = tk::tkm(2);"], ("x", 3), True)
        lines, deps = p.packages["tk"]
        p.packages["tk"] = (lines + ["struct TkC { n: Number }",
                                     "impl TkC { fn stop(&mut self) -> Number { self.n += 1; return self.n; } }",
                                     "pub fn tkc() -> Number { let mut c = TkC { n: 1 }; return c.stop(); }"], deps)
    return p


def shape(test, p, a1, a2, h, tkf, kitf):
    """(lines before the assertion, (expression, value)) of a test of this shape."""
    w = p.want
    if test == "plain":
        return ["    let a = 2;"], ("a * 3", 6)
    if test == "waits":
        return ["    wait(0.5);", "    let a = helper(2);"], ("a", 4 + h)
    if test == "writes":
        return ["    cfg = 9;"], ("f(1)", a1 + 9)
    if test == "reads":
        return ["    wait(2);", f"    assert_eq(out_s, {w['out_s']});", f"    assert_eq(out_t, {w['out_t']});",
                f"    assert_eq(out_k, {w['out_k']});"], ("out_f", w["out_f"])
    if test == "calls_fn":
        pkg, v = ("tk::tkf(2)", tkf(2)) if tkf else ("kit::kitf(2)", kitf(2)) if kitf and p.row["pkg"] != "mode_only" \
            else ("0", 0)
        cfg = w["out_f"] - 3 * a1
        return [], (f"f(2) + {pkg}", 2 * a1 + cfg + v)
    if test == "calls_sub":
        cfg = w["out_s"] - 4 * a2
        return ["    let x = s(3);"], ("x", 3 * a2 + cfg)
    if test == "element_count":
        return ["    wait(1);"], ("n_el", "element_count!()")
    return ["    let a = 1;"], ("a", 1)          # failing: the wrong one is `assert(false)`


def add_test(p, name, body, value, right, players=None):
    lines = [f"#[test(seconds: 10{f', players: {players}' if players else ''})]", f"fn {name}() {{", *body]
    if value is None:
        lines.append('    assert(false, "fails on purpose");')
    else:
        expr, v = value
        if v == "element_count!()":
            lines.append(f"    assert_eq({expr}, element_count!(){'' if right else ' + 1'});")
        else:
            lines.append(f"    assert_eq({expr}, {v});")
    lines.append("}")
    p.tests += lines
    (p.right if right else p.wrong).append(name)


def off_by_one(value):
    expr, v = value
    return (expr, v if isinstance(v, str) else v + 1)
