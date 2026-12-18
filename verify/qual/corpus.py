"""Every finding of the three review rounds, and of this harness, as a program with one right answer.

The programs are those of the rounds' reports, completed where a report shows a fragment. `judge(p)`
raises `Wrong` when the build under test still has the finding. A probe whose severity is `note` is
recorded and does not fail a build: wrong warnings, and refusals the release notes accept."""

import re
from dataclasses import dataclass
from typing import Callable


class Wrong(Exception):
    """The build gets this one wrong; the message says how."""


@dataclass
class Known:
    id: str
    title: str
    files: dict
    judge: Callable
    note: bool = False


ALL = []


def known(id_, title, source, judge, note=False, tree=None, **files):
    """`files` are modules beside main.ovr by name; `tree` is anything else by path, such as a package."""
    main = source.strip("\n") + "\n"
    ALL.append(Known(id_, title, {"main.ovr": main, **{f"{n}.ovr": t for n, t in files.items()}, **(tree or {})},
                     judge, note))


# --- What a probe can ask. `p` is c_known.Probe. ---

def compiles(p):
    p.text()


def gives(seconds, scenario=None, **want):
    def judge(p):
        got = p.finals(seconds, scenario)
        wrong = {n: got.get(n) for n, v in want.items() if got.get(n) != v}
        if wrong:
            raise Wrong(f"{wrong}, not { {n: want[n] for n in wrong} }")
    return judge


def has(wanted=None, without=None):
    def judge(p):
        text = p.text()
        if wanted and not re.search(wanted, text):
            raise Wrong(f"the text lacks `{wanted}`")
        if without and (m := re.search(without, text)):
            raise Wrong(f"the text has `{' '.join(m.group().split())[-80:]}`")
    return judge


def warns(code, says=None):
    def judge(p):
        if not any(m["code"] == code and (not says or says in str(m)) for m in p.messages()):
            raise Wrong(f"no {code}" + (f" that says `{says}`" if says else ""))
    return judge


def quiet(code):
    def judge(p):
        said = [m["message"] for m in p.messages() if m["code"] == code]
        if said:
            raise Wrong(f"{code}: {said[0]}")
    return judge


def refuses(code):
    def judge(p):
        got = p.refusal()
        if got != code:
            raise Wrong(f"{'compiles' if got is None else 'refused ' + got}, not refused with {code}")
    return judge


def passes(p):
    p.text()
    p.tests()


def unchanged(tests):
    """The mode's text is the same with `tests` added."""
    def judge(p):
        before = p.text()
        after = p.text(extra=tests)
        if before != after:
            raise Wrong("a test changes the compiled text")
    return judge


def every(*judges):
    def judge(p):
        for j in judges:
            j(p)
    return judge


ME = "let me = event_player().slot_of() + 1;"
COUNT = ("global ok: Number; global wrong: Number; global total: Number;\n"
         "#[subroutine] fn score(n: Number) -> Number { let k = n * 2; wait(1); return k + n; }\n"
         'rule "d" on each_player(team: All, player: All) { wait(2); ' + ME +
         " let g = score(me); if g == me * 3 { ok += 1; } else { wrong += 1; } }\n")
ALL4 = gives(6, ok=4, wrong=0)
LEFT = 'rule "l" on left(team: All, player: All)'
DIED = 'rule "d" on died(team: All, player: All)'

# --- The two bugs of the released version ---

known("REL-a", "a left rule keeps its loop counter and temporaries on the leaver",
      f"global total: Number;\n{LEFT} {{ for i in 0..3 {{ total += i; wait(0.1); }} }}",
      has(without=r"For Player Variable|Event Player\.\w+"))
known("REL-b", "a noticed call's number replaces an unnoticed call's argument", """
global total: Number;
#[subroutine] fn z(n: Number) -> Number { let a = n * 2; total += a; return a + n; }
global gi: Number = z(7);
rule "g" { wait(1); total = z(2); }""", gives(3, gi=21))

# --- Round 1 ---

SHOW = """
global total: Number;
#[subroutine] fn show(n: Number) {
  create_hud_text(visible_to: event_player(), header: n, location: HudLocation::Left,
                  reevaluation: HudReevaluation::VisibleToAndString);
}
rule "j" on joined(team: All, player: All) { show(event_player().slot_of() * 2); }
"""
OWN = has(r"Create HUD Text\(Event Player, Event Player\.")
known("R1-1", "a live HUD argument becomes one global for all players", SHOW + f"{LEFT} {{ show(99); }}", OWN)
known("R1-2a", "a left rule's local named like a subroutine moves it to globals",
      COUNT + f"{LEFT} {{ let score = random_integer(1, 9); ok += score * score; }}", ALL4)
known("R1-2b", "a left rule's method named like a subroutine moves it to globals", COUNT +
      f"struct A {{ v: Number }} impl A {{ fn score(self) -> Number {{ return self.v; }} }}\n"
      f"{LEFT} {{ ok += A {{ v: 0 }}.score(); }}", ALL4)
known("R1-2c", "an unrelated type's method of the same name moves it to globals", COUNT +
      "struct A { v: Number } impl A { fn get(self) -> Number { return self.v; } }\n"
      "struct B { v: Number } impl B { fn get(self) -> Number { return score(self.v); } }\n"
      f"{LEFT} {{ ok += A {{ v: 0 }}.get(); }}", ALL4)
WORK = "global total: Number;\n#[subroutine] fn work() -> Number { let a = total + 1; total = a * a; return a; }\n"
KEPT = has(without=r'rule\("l"\)[^}]*\{[^}]*\{[^}]*\}[^}]*Event Player\.\w+')
known("R1-3", "a subroutine a left rule reaches through a default keeps its result on the leaver", WORK +
      f"fn f(x: Number = work()) -> Number {{ return x; }}\n{LEFT} {{ total = f(); }}\n{DIED} {{ total = work(); }}", KEPT)
for i, (what, body) in enumerate({
        "an alias": "let p = event_player(); total = p.k;", "a helper": "total = helper(event_player());",
        "a loop over it": "for event_player().k in 0..5 { total += 1; }", "set_player_var":
        "set_player_var(event_player(), k, 3);", "a chase": "chase_player_var_over_time(event_player(), k, 5, 1);",
        "a subroutine": "reads();"}.items()):
    known(f"R1-4{'abcdef'[i]}", f"no W0113 for the leaver's variable through {what}",
          "global total: Number; player k: Number;\nfn helper(p: Player) -> Number { return p.k; }\n"
          "#[subroutine] fn reads() { total = event_player().k; }\n" + f"{LEFT} {{ {body} }}", warns("W0113"))
known("R1-5", "a subroutine a global and a left rule share loses E0407", """
global total: Number; player k: Number; struct S { v: Number }
impl S { #[subroutine] fn m(self) -> Number { let a = self.v * total; wait(1); return a * a + k; } }
rule "g" { total = S { v: 2 }.m(); }
rule "l" on left(team: All, player: All) { total = S { v: 3 }.m(); }""", refuses("E0407"))
FULL = "".join(f"global g{i}: Number;\n" for i in range(118))
LOCALS = " ".join(f"let a{i} = total + {i};" for i in range(12))
known("R1-6a", "118 globals and a shared subroutine with 12 locals no longer fit", "global total: Number;\n" + FULL +
      f"#[subroutine] fn s() {{ {LOCALS} wait(1); total = {' + '.join(f'a{i} * a{i}' for i in range(12))}; }}\n"
      f"{DIED} {{ s(); }}\n{LEFT} {{ s(); }}", compiles, note=True)
known("R1-6b", "a local chased as a player variable in a shared subroutine is refused", "global total: Number;\n"
      "#[subroutine] fn s() { let mut x = total; chase_player_var_at_rate(event_player(), x, 10, 1); wait(1); "
      f"total = x; }}\n{DIED} {{ s(); }}\n{LEFT} {{ s(); }}", compiles, note=True)
known("R1-7a", "W0112 for a parameter not read after the wait", "global total: Number;\n"
      f"#[subroutine] fn s(n: Number) {{ total += n * n; wait(1); total += 1; }}\n{LEFT} {{ s(total); }}",
      quiet("W0112"), note=True)
known("R1-7b", "W0112 for a parameter only the wait reads", "global total: Number;\n"
      f"#[subroutine] fn r(n: Number) -> Number {{ wait(n); return total; }}\n{LEFT} {{ total = r(total); }}",
      quiet("W0112"), note=True)
known("R1-8", "W0112 for a local of the other branch", "global total: Number;\n"
      f"{LEFT} {{ let b = total * 2; if total > 3 {{ wait(1); }} else {{ total = b * b; }} }}", quiet("W0112"), note=True)
known("R1-9", "W0112 does not say which rule makes the subroutine a left one", "global total: Number;\n"
      "#[subroutine] fn s(n: Number) { let b = n * 2; wait(1); total = b * b; }\n"
      'rule "the culprit" on left(team: All, player: All) { s(total); }', warns("W0112", "the culprit"), note=True)
known("R1-10", "a null destroy leaves an empty `If`", "global total: Number;\n"
      'rule "g" { wait(1); if total == 5 { destroy_hud_text(null); } total = 2; }', has(without=r"If\(.*\);\s*End;"),
      note=True)
known("R1-11", "a subroutine method only player rules run keeps its locals in globals", """
global ok: Number; global wrong: Number; struct Track { id: Number }
impl Track { #[subroutine] fn calc(self) -> Number { let k = self.id * 2; wait(1); return k + self.id; } }
rule "d" on each_player(team: All, player: All) { wait(2); let me = event_player().slot_of() + 1;
  let got = Track { id: me }.calc(); if got == me * 3 { ok += 1; } else { wrong += 1; } }""", ALL4)
known("R1-12", "a left rule that shares a waiting subroutine breaks its other callers",
      COUNT + f"{LEFT} {{ total += score(0); }}", gives(6, None, ok=4, wrong=0))
known("R1-13", "W0112 for a counter after a wait that always leaves the loop", "global total: Number;\n"
      f"{LEFT} {{ for i in 0..3 {{ total += i; if total > 3 {{ wait(1); break; }} }} }}", quiet("W0112"), note=True)

# --- Round 2 ---

S = "global total: Number; struct S { v: Number }\n"
known("R2-1a", "a subroutine method a test also calls does not compile", """
struct Clock { t: Number } global total: Number; global g: Number;
impl Clock { #[subroutine] fn bump(self) -> Number { let a = self.t * 2; total += a; return a * a; } }
rule "p" on each_player(team: All, player: All) { g = Clock { t: 1 }.bump() + g; }
#[test] fn t1() { assert_eq(Clock { t: 3 }.bump(), 36); }""", passes)
known("R2-1b", "a subroutine method a global rule runs through a method does not compile", S + """
impl S { #[subroutine] fn sq(n: Number) -> Number { let a = n * 2; total += a; return a * a; }
         fn go(self) -> Number { return S::sq(self.v); } }
rule "g" { wait(1); total = S { v: 2 }.go(); }
rule "d" on died(team: All, player: All) { total = S::sq(3); }""", compiles)
known("R2-1c", "a subroutine method a global initialiser runs does not compile", S + """
impl S { #[subroutine] fn sq(self) -> Number { let a = self.v * 2; total += a; return a * a; } }
global first: Number = S { v: 2 }.sq();
rule "d" on died(team: All, player: All) { total = S { v: 3 }.sq(); }""", gives(1, first=16))
known("R2-2", "a player initialiser is not counted as a caller", """
global total: Number; global ok: Number; global wrong: Number;
#[subroutine] fn z(n: Number) -> Number { let a = n * 2; wait(1); return a + n; }
player pi: Number = z(event_player().slot_of() + 1);
rule "c" on each_player(team: All, player: All) { wait(4);
  if event_player().pi == (event_player().slot_of() + 1) * 3 { ok += 1; } else { wrong += 1; } }
rule "l" on left(team: All, player: All) { total = z(total); }""", ALL4)
MANY = "".join(f"#[subroutine] fn s{i}() {{ total += {i}; }}\n" for i in range(128))
known("R2-3", "a copy of a subroutine that keeps nothing: E0309 at 128", "global total: Number;\n" + MANY + DIED + " { " +
      " ".join(f"s{i}();" for i in range(128)) + f" }}\n{LEFT} {{ s5(); }}", compiles)
known("R2-5", "no W0113 for an alias of the leaver that is kept", "global total: Number; player k: Number;\n"
      f"{LEFT} {{ let p = event_player(); if total > 2 {{ total = p.k; }} wait(1); total += p.k; }}", warns("W0113"))
known("R2-6", "a false W0106 from a method of the same name", """
global total: Number; struct S { v: Number } struct B { v: Number }
impl S { #[subroutine] fn m(self) -> Number { let a = self.v * 2; wait(1); return a * a; } }
impl B { fn m(self) -> Number { return self.v; } }
rule "d" on died(team: All, player: All) { total = S { v: 3 }.m(); }
rule "g" { wait(1); total = B { v: 2 }.m(); }""", quiet("W0106"))
known("R2-7", "W0112 for a radius the effect does not read again", "global total: Number;\n"
      f"{LEFT} {{ let n = total * 2; create_effect(visible_to: all_players(), type: Effect::Sphere, "
      "color: Color::White, position: vector(0, 0, 0), radius: n, reevaluation: EffectReevaluation::VisibleTo); }",
      quiet("W0112"), note=True)
G4 = "global total: Number;\n#[subroutine] fn g4(n: Number) { let a = n * total; total += a; total += n; }\n" \
     'rule "g" { wait(1); g4(2); }\n'
known("R2-8", "another argument of the left rule's changes the other rules' text", G4 + f"{LEFT} {{ g4(total); }}",
      has(without=r"Global\.g4_n\b(?!\w)[^;]*= 2;"), note=True)
known("R2-9", "an initialiser's argument is lost, with a left rule calling with a number", """
global total: Number; global ok: Number; global wrong: Number;
#[subroutine] fn z(n: Number) -> Number { let a = n * 2; return a + n; }
player pi: Number = z(event_player().slot_of() + 1);
rule "c" on each_player(team: All, player: All) { wait(4);
  if event_player().pi == (event_player().slot_of() + 1) * 3 { ok += 1; } else { wrong += 1; } }
rule "l" on left(team: All, player: All) { total = z(2); }""", ALL4)

# --- Round 3 ---

TALLY = """
global total: Number; player scores: [Number];
#[subroutine] fn tally() { let n = scores.len(); wait(1); total = n * n; }
rule "d" on died(team: All, player: All) { tally(); }
"""
known("R3-1a", "endless: a test runs a subroutine that reads a bare player variable",
      TALLY + "#[test] fn tallies() { tally(); assert_eq(total, 0); }", compiles)
known("R3-1b", "endless: an initialiser reaches it through a function", TALLY +
      "fn f() -> Number { tally(); return 1; }\nglobal first: Number = f();", lambda p: p.ends())
known("R3-2a", "a test changes the shipped HUD", SHOW, every(OWN, unchanged("#[test] fn t1() { show(3); assert_eq(total, 0); }")))
known("R3-2b", "a test makes a waiting subroutine miscount", COUNT, unchanged("#[test] fn t1() { assert_eq(score(3), 9); }"))
known("R3-3", "a tested subroutine that reads a bare player variable is refused", """
global total: Number; player kills: Number;
#[subroutine] fn score() { let a = kills + total; wait(1); total = a * a; }
rule "d" on died(team: All, player: All) { score(); }
#[test] fn t1() { score(); assert_eq(total, 0); }""", passes)
known("R3-5", "`add(v, 1)` of a vector is refused", "global v: Vector;\n"
      'rule "g" { wait(1); v = add(v, 1); }', compiles, note=True)
known("R3-6", "W0112 for a counter before a wait that breaks", "global total: Number;\n"
      f"{LEFT} {{ let b = total * 2; total = b * b; while total > 3 {{ total -= b; wait(1); break; }} }}",
      quiet("W0112"), note=True)

# --- Found by this harness ---

known("N1", "a provided trait method cannot assign its own local", """
trait V { fn f0(self) -> Number { let mut t = 0; t += 1; return t; } }
impl V for Number { }
global r: Number;
rule "g" { r = r.f0(); }""", gives(1, r=1))
known("N2", "a struct named like a type parameter hides it", """
struct S { v: Number } struct T { v: Number }
trait Sc { fn mk(n: Number) -> Number { n + 1 } }
impl Sc for S { }
fn gen<T: Sc>(_x: T, n: Number) -> Number { T::mk(n) }
global t: Number;
rule "g" { t = gen(S { v: 2 }, 3); }""", gives(1, t=4))
known("N3", "a function nobody calls changes the mode: its local's name is enough", """
global t: Number;
fn f(n: Number) -> Number { let mut r = n * 2; wait(1); return r + t * r; }
rule "g" { t = f(2); }""", lambda p: _same(p, "fn only(n: Number) -> Number { let mut r = n; r += n; return r; }"))
known("N4", "`stats --by-function` lists tests and counts their calls", """
global t: Number;
#[subroutine] fn f(n: Number) -> Number { let r = n * t; wait(1); return r + r * r; }
rule "g" { t = f(t); }""", lambda p: p.same_report("#[test] fn x() { assert_eq(f(3), 0); }", "stats", "--by-function"))

known("N5", "a global initialiser reaches a bare player variable through a subroutine, and nothing is said", """
global total: Number; player kills: Number = 2;
#[subroutine] fn score() { let a = kills + 1; wait(1); total = a * a; }
fn f() -> Number { score(); return 1; }
global first: Number = f();
rule "d" on died(team: All, player: All) { score(); }""", refuses("E0407"))

known("N6", "a subroutine's default argument runs before the arguments given before it are read", """
global acc: Number = 1; global out: Number;
fn bump() -> Number { acc = acc + 10; return 0; }
#[subroutine] fn f2(n: Number, m: Number = bump()) -> Number { return n + m; }
rule "r" { out = f2(n: acc); }""", gives(2, out=1))

known("N6b", "a given argument is read after a missing default that comes before it in the parameters", """
global acc: Number = 1;
global by_sub: Number;
global by_fn: Number;
fn bump() -> Number { acc += 10; return 0; }
#[subroutine] fn s(n: Number, m: Number = bump(), z: Number = 5) -> Number { return z; }
fn f(n: Number, m: Number = bump(), z: Number = 5) -> Number { return z; }
rule "r" { wait(0.1); by_sub = s(n: acc, z: acc); acc = 1; by_fn = f(n: acc, z: acc); }""",
      gives(2, by_sub=1, by_fn=1, acc=11))

def _same(p, extra):
    if p.text() != p.text(extra=extra):
        raise Wrong("the compiled text differs with the unused function")


# --- Round 4: what a test leaves behind in the mode ---

def same_with(tests, *flags, file="main.ovr"):
    """The compiled text is the same when `file` has these tests too."""
    def judge(p):
        a, b = p.text(flags=flags), p.text(tests, flags, file)
        if a != b:
            new = [x.strip() for x in b.splitlines() if x not in a.splitlines()]
            raise Wrong(f"the compiled text differs with the test: {'; '.join(new[:3])[:200] or 'lines are gone'}")
    return judge


known("R4-1a", "what a test proves of an expression is taken as proven in the mode", """
global slots: [Any]; global shown: Any; global runs: Number;
fn flags() -> [Bool] { return slots; }
rule "fill" { slots = [0, 5, [0]]; wait(1); shown = !!slots[1]; }
rule "when empty" when !slots[2] { runs += 1; }""",
      same_with("#[test] fn t() { assert(!flags()[1]); assert(!flags()[2]); }"))
# The choice between equal savings falls with how many expressions came before: tests of several sizes.
SHIFTS = ["#[test] fn t() { " + f"let mut x = {n}; " + "".join(f"x += {n + i}; " for i in range(n)) + "}"
          for n in range(1, 13)]
known("R4-1b", "a small test changes which pieces `--goal size` shares first, and so their names", "\n".join(
    ["global a: Number; global b: Number; global c: Number; global d: Number;"] +
    [f'rule "{rule} {g}" on died(team: All, player: All) {{ {m} {x} += {y} * {n}; {m} {x} += {y} * {n}; {m} }}'
     for rule in "pq" for g, n, x, y in ((0, 2, "a", "b"), (1, 3, "c", "d"))
     for m in [f'small_message(all_players(), "g{g}");']]),
      lambda p: [same_with(t, "--goal", "size")(p) for t in SHIFTS])


def package(name, **needs):
    return "\n".join(["[package]", f'name = "{name}"', 'version = "0.1.0"', 'overrust = "1.0"', "", "[dependencies]",
                      *(f'{n} = {{ path = "{p}" }}' for n, p in needs.items())]) + "\n"


KIT = """global hidden: Number = 4; global ticks: Number;
pub fn twice(x: Number) -> Number { return x * 2 + hidden; }
rule "kit clock" { loop { wait(1); ticks += 1; } }
"""
USES_KIT = {"overrust.toml": package("app", kit="kit"), "kit/overrust.toml": package("kit", tk="../tk"), "kit/lib.ovr": KIT,
            "tk/overrust.toml": package("tk"),
            "tk/lib.ovr": 'global probes: Number; pub fn probe() -> Number { probes += 1; return probes; }\n'
                          'rule "test clock" { loop { wait(1); probes += 1; } }\n'}
known("R4-2a", "a library only a test uses puts its rules and variables in the mode", """
global o: Number;
rule "r" { o = 1; }""", same_with("#[test] fn t() { assert(kit::twice(2) == 8); }"), tree=USES_KIT)
known("R4-2b", "a library's own test puts the test helpers in every mode that uses the library", """
global o: Number;
rule "r" { o = kit::twice(2); }""", same_with("#[test] fn kt() { assert(tk::probe() == 1); }", file="kit/lib.ovr"),
      tree=USES_KIT)


def right_or_warned(p):
    said = p.messages()
    try:
        p.tests()
    except Wrong as e:
        if not any(m["code"] in ("W0106", "W0109", "W0112") for m in said):
            raise Wrong(f"{e}, and no warning says the calls overlap") from None


known("R4-3", "a test and an initialiser overlap in one shared copy, and nothing warns", """
global o: Number; global gi: Number = w(3);
#[subroutine] fn w(n: Number) -> Number { let a = n * 2; wait(5); o += 1; return a * a + n; }
rule "d" on died(team: All, player: All) { o = w(2); }
#[test(seconds: 30)] fn t() { let x = w(4); assert_eq(x, 68); wait(6); assert_eq(gi, 39); }""", right_or_warned)


# --- Round 5: a test that passes on another mode, and what a declared type proves ---

def test_agrees(name, seconds, **shipped):
    """`overrust test` passes exactly when the shipped mode, simulated, has these values."""
    def judge(p):
        got = p.finals(seconds, None)
        ships = all(got.get(n) == v for n, v in shipped.items())
        r = p.command("test", "main.ovr", "-q")
        if (r.code == 0) != ships:
            raise Wrong(f"`overrust test` {'passes' if r.code == 0 else 'fails'}, but the mode that ships has "
                        f"{ {n: got.get(n) for n in shipped} }")
    return judge


SLOTS = """global slots: [Any]; global shown: Any; global hid: Any; global runs: Number;
fn flags() -> [Bool] { return slots; }
"""
known("R5-1", "falsepass: a test passes on a mode other than the one that ships", SLOTS + """
rule "fill" { slots = [0, 5, [0]]; wait(1); shown = !!slots[1]; }
rule "when empty" when !slots[2] { runs += 1; }
#[test(seconds: 5)] fn t() { let _q = !flags()[2]; wait(3); assert_eq(runs, 1); }""", test_agrees("t", 4, runs=1))
known("R5-2", "a function declared `-> [Bool]` makes `!!x` into `x` for a value that is no Bool", SLOTS + """
rule "fill" { slots = [0, 5, [0]]; wait(1); shown = !!flags()[1]; hid = !flags()[2]; }""",
      gives(3, shown="True", hid="False"))
VECTOR = """global o: Number;
rule "r" on each_player(team: All, slot: All) { let v = vector(1, 2, 3) + up(); teleport(event_player(), v * -1); }"""
known("R5-3", "leak-b: a test that uses `std::vec` changes how the mode's vectors are folded", VECTOR,
      same_with("#[test] fn t() { assert(std::vec::flat(vector(1, 2, 3)) == vector(1, 0, 3)); }"))
known("R5-4", "leak-c: a function nobody calls changes how the mode's vectors are folded", VECTOR,
      lambda p: _same(p, "fn unused(v: Vector) -> Vector { vector(v.x, 0, v.z) }"))


def test_runs(*flags):
    def judge(p):
        r = p.command("test", "main.ovr", "-q", *flags)
        if r.code != 0:
            raise Wrong("the test does not pass: " + " ".join((r.out + r.err).split())[-160:])
    return judge


known("R6-1", "under `--experimental inspector-off` every test is refused as not testing what ships", """
global o: Number;
rule "d" { o = 1; }
#[test] fn t() { }""", test_runs("--experimental", "inspector-off"))
known("N5b", "N5 with a `left` rule: the initialiser reads a bare player variable through the shared copy, unsaid", """
global total: Number; player kills: Number = 3;
#[subroutine] fn s2() { let a = kills * 2; wait(0.1); total += a; }
fn helper() -> Number { s2(); return 1; }
global cold: Number = helper();
rule "l" on left(team: All, player: All) { s2(); }""", refuses("E0407"))
known("R6-2", "a test that calls a subroutine with dead recursive calls after a `return` is \"does not compile\", "
      "with no message", """
struct S { v: Number }
global cfg: Number = 3;
impl S {
    #[subroutine]
    fn f1(n: Number, m: Number) -> Number {
        let mut r = 2;
        let mut w = Self::f1(abs(n - 1), m);
        return (((n % 47) + (r + w)) % 47);
    }
    #[subroutine]
    fn f2(n: Number, m: Number) -> Number {
        return (3 % 47);
        return (((m + Self::f1(4, (min(n, cfg) % 6))) + 3) % 47);
        let mut w = ((4 % 8) % 47);
        let mut n1 = max(m, (if (cfg * 0) > w { 3 } else { cfg }));
        let mut a = Self::f2(abs(n - 1), m);
        return (((((n + f0(f0(3, |x| (x + cfg)), |x| (x + m))) + m) % 47) + (n1 + a)) % 47);
    }
}
fn f0(n: Number, p: fn(Number) -> Number) -> Number {
    let mut q = p(n);
    let mut r = p((q % 5));
    return ((q + (r * 2)) % 47);
}
#[test(seconds: 20)]
fn gives_2() {
    let got = S::f2(5, 5);
}""", test_runs())


N3B_MODE = """
struct S { v: Number }
struct W<Q> { v: Q }
struct P2 { a: Number, b: Number }
global ready: Number;
global cfg: Number = 3;
global zero: Number;
global tab: [Number] = [2, 7, 1, 8];
global acc: Number = 1;
trait Val {
    fn val(self) -> Number;
    fn f0(self, m: Number = 1) -> Number {
        return (m % 47);
    }
}
impl Val for S { fn val(self) -> Number { self.v } }
impl Val for Number { fn val(self) -> Number { self } }
impl S {
}
impl<Q> W<Q> {
    fn of(v: Q) -> Self { W { v } }
}
fn f1<Q>(_t: Q, n: Number) -> Number {
    let mut r = P2 { a: (4 % 47), b: (((n + (S { v: ((n % 9) % 6) }).f0()) + 1) % 47) };
    return (((if (0 + 2) <= 2 { 1 } else { r.b }) + (S { v: 2 }).f0()) % 47);
}
global ok_0: Number;
global bad_0: Number;
global got_0: Number;
rule "r0" on received_healing(team: All, player: All) when ready == 1 {
    let me = (event_player().slot_of() * 2 + (if team_of(event_player()) == Team::Team2 { 1 } else { 0 }));
    let got = f1(7, (abs(2 - me) % 6));
    if got == [2, 2, 2, 2, 2, 2, 2, 2, 2, 2][me] {
        ok_0 += 1;
    } else {
        bad_0 += 1;
        got_0 = got;
    }
}
fn job_1() {
    let me = (event_player().slot_of() * 2 + (if team_of(event_player()) == Team::Team2 { 1 } else { 0 }));
    if got == [2, 3, 4, 5, 6, 7, 2, 3, 4, 5][me] {
        ok_1 += 1;
    } else {
        bad_1 += 1;
        got_1 = got;
    }
}
rule "r1" on joined(team: All, player: All) {
}
global ok_2: Number;
global bad_2: Number;
global got_2: Number;
rule "r2" {
    wait(5.0);
    let me = 4;
    let got = (f1(7, 2) + f1(7, 2));
    if got == [4, 4, 4, 4, 4, 4, 4, 4, 4, 4][me] {
        ok_2 += 1;
    } else {
        bad_2 += 1;
        got_2 = got;
    }
}
fn job_4() {
    let me = seen_4;
    seen_4 += 1;
    if got == [2, 2, 2, 2, 2, 2, 2, 2, 2, 2][me] {
        ok_4 += 1;
    } else {
        bad_4 += 1;
        got_4 = got;
    }
}
rule "r4" on left(team: All, player: All) {
}
rule "driver" {
    wait(2);
    create_dummy_bot(Hero::Ana, Team::Team1, 4, vector(0, 0, 0), vector(0, 0, 1));
    create_dummy_bot(Hero::Ana, Team::Team2, 4, vector(0, 0, 0), vector(0, 0, 1));
    wait(2);
    ready = 1;
    wait(2);
    destroy_dummy_bot(Team::Team1, 4);
    wait(4);
    destroy_dummy_bot(Team::Team2, 4);
}
"""

known("N3b", "a plain function only a test would call changes the mode's slots (27445ad3, --experimental all)", N3B_MODE,
      lambda p: _differs_not(p, "fn only_tests() { let mut r = 0; r += 1; }", "--experimental", "all"))


def _differs_not(p, extra, *flags):
    if p.text(flags=flags) != p.text(extra=extra, flags=flags):
        raise Wrong("the compiled text differs with a function nobody calls")


known("R7-1", "under `--experimental const-tables` a test is refused as not testing what ships", """
fn f(n: Number) -> Number { let w = [2]; for x in w { wait(0.1); } return n; }
player p: Number = f(5);
rule "r" on left(team: All, player: All) { let got = f(2); }
#[test] fn t() { let got = f(5); }""", test_runs("--experimental", "const-tables"))
known("R7-2", "under `--goal size` an empty test is refused as not testing what ships", """
struct S { v: Number }
global cfg: Number = 3;
global tab: [Number] = [2, 7, 1, 8];
trait Val {
    fn val(self) -> Number;
    fn f1(self, m: Number) -> Number {
        match ((((tab[((self.val() + 4) % 4)] + S::f0(((m * cfg) % 6), 1)) + self.val()) % 47) % 3) {
            1 => {
                let mut acc2 = ((((m + 2) + tab[(m % 4)]) + S::f0(2, ((cfg * m) % 6))) % 47);
            }
        }
        let mut q = (((self.val() + S::f0(((4 % 3) % 6), S::f0(1, ((4 + cfg) % 6)))) + self.val()) % 47);
        return (abs((m + m) - max(self.val(), 0)) % 47);
    }
}
impl Val for S { fn val(self) -> Number { self.v } }
impl Val for Number { fn val(self) -> Number { self } }
impl S {
    #[subroutine]
    fn f0(n: Number, m: Number = 2) -> Number {
        let mut a = (tab[(min(2, n) % 4)] % 47);
        return ((if 1 >= a { m } else { n }) % 47);
    }
}
#[subroutine]
fn job_0() {
    let me = (event_player().slot_of() * 2 + (if team_of(event_player()) == Team::Team2 { 1 } else { 0 }));
    let got = (((me * me) % 6) + 0).f1(S::f0(2));
}
player pinit_3: Number = ((S { v: (2 % 6) }).f1((max(0, (event_player().slot_of() * 2 + (if team_of(event_player()) == Team::Team2 { 1 } else { 0 }))) % 6)) + (S { v: S::f0((((event_player().slot_of() * 2 + (if team_of(event_player()) == Team::Team2 { 1 } else { 0 })) * 4) % 6), 2) }).f1(4));
#[test]
fn writes() {
}""", test_runs("--goal", "size"))
known("R7-3", "with default flags, a test that writes a global the mode reads is refused as not testing what ships", """
struct S { v: Number }
global ready: Number;
global cfg: Number = 3;
global tab: [Number] = [2, 7, 1, 8];
trait Val {
    fn val(self) -> Number;
    fn f1(self) -> Number {
        return (max((0 * cfg), tab[(self.val() % 4)]) % 47);
    }
}
impl Val for S { fn val(self) -> Number { self.v } }
impl S {
    fn f0(self) -> Number {
        let mut b = [((self.v + tab[(self.v % 4)]) % 47)];
        return (1 % 47);
    }
    fn f2(self) -> Number {
        if 4 < cfg {
            return (((abs(self.v - self.v) % 7) + (S { v: ((self.v + self.v) % 6) }).f0()) % 47);
        }
        let mut w = (5 % 47);
        let mut r = ((abs((if (w + self.v) >= self.v { self.v } else { w }) - (3 + 5)) + S::f0(S { v: ((self.v % 6) % 6) })) % 47);
        return (((5 + r) + 4) % 47);
    }
}
rule "r0" on received_knockback(team: All, player: All) when ready == 1 {
    let got = ((S { v: (S { v: 0 }).f1() }).f2() + (S { v: (0 % 6) }).f1());
}
rule "driver" {
    ready = 1;
}
#[test(seconds: 20)]
fn writes() {
    cfg = 5;
}""", test_runs())
known("N3c", "with default flags, a function nobody calls changes how the mode's loop is compiled", """
struct S { v: Number }
struct W<Q> { v: Q }
struct P2 { a: Number, b: Number }
global ready: Number;
global cfg: Number = 3;
global zero: Number;
global tab: [Number] = [2, 7, 1, 8];
global acc: Number = 1;
trait Val {
    fn val(self) -> Number;
    fn f0(self, m: Number) -> Number {
        let mut r = (abs(min(2, m) - (self.val() % 5)) % 47);
        let mut a = [(m % 47), ((if (m + r) < 4 { 4 } else { 3 }) % 47)];
        for acc2 in a {
        }
        return (((m + self.val()) % 2) % 47);
    }
    fn f3(self, m: Number) -> Number {
        let mut g3 = (((tab[(1 % 4)] * (m % 2)) + (S { v: 2 }).f0((self.val() % 6))) % 47);
        return (((5 + f2(n: (abs(1 - self.val()) % 6))) + 2) % 47);
    }
}
impl Val for S { fn val(self) -> Number { self.v } }
impl Val for Number { fn val(self) -> Number { self } }
impl S {
}
impl<Q> W<Q> {
    fn of(v: Q) -> Self { W { v } }
}
fn f2(n: Number) -> Number {
    return (tab[((1 + cfg) % 4)] % 47);
}
global ok_0: Number;
global bad_0: Number;
global got_0: Number;
rule "r0" on dealt_damage(team: All, player: All) when ready == 1 {
    let me = (event_player().slot_of() * 2 + (if team_of(event_player()) == Team::Team2 { 1 } else { 0 }));
    let got = (f2(0) + ((3 % 6) + 0).f3(5));
    if got == [11, 11, 11, 11, 11, 11, 11, 11, 11, 11][me] {
        ok_0 += 1;
    } else {
        bad_0 += 1;
        got_0 = got;
    }
}
fn job_1() {
    let me = (event_player().slot_of() * 2 + (if team_of(event_player()) == Team::Team2 { 1 } else { 0 }));
    if got == [11, 11, 11, 11, 11, 11, 11, 11, 11, 11][me] {
        ok_1 += 1;
    } else {
        bad_1 += 1;
        got_1 = got;
    }
}
rule "r1" on received_knockback(team: All, player: All) when ready == 1 {
}
fn job_2() {
    let me = seen_2;
    seen_2 += 1;
    if got == [2, 2, 2, 2, 2, 2, 2, 2, 2, 2][me] {
        ok_2 += 1;
    } else {
        bad_2 += 1;
        got_2 = got;
    }
}
rule "r2" on left(team: All, player: All) {
}
rule "driver" {
    wait(2);
    create_dummy_bot(Hero::Ana, Team::Team1, 4, vector(0, 0, 0), vector(0, 0, 1));
    create_dummy_bot(Hero::Ana, Team::Team2, 4, vector(0, 0, 0), vector(0, 0, 1));
    wait(2);
    ready = 1;
    wait(2);
    destroy_dummy_bot(Team::Team1, 4);
    wait(4);
    destroy_dummy_bot(Team::Team2, 4);
}""", lambda p: _differs_not(p, "fn only_tests() { let mut r = 0; r += 1; }"))


# --- Rounds 6 to 8, and what the feature generators found ---

def not_refused(*flags):
    """No test is \"not run\" (a test may fail on its own merits)."""
    def judge(p):
        r = p.command("test", "main.ovr", "-q", *flags)
        if "not run" in r.out + r.err:
            raise Wrong("a test is \"not run\": " + " ".join((r.out + r.err).split())[-160:])
    return judge


def refuses_one(*codes):
    def judge(p):
        code = p.refusal()
        if code not in codes:
            raise Wrong(f"{code or 'accepted'}, not {' or '.join(codes)}")
    return judge


known("N5c", "n5-left: a `left` rule hides N5's E0407 for an initialiser that calls the subroutine", """
player kills: Number = 0;
global g: Number = score();
global o: Number;
#[subroutine] fn score() -> Number { return kills * 2; }
rule "l" on left(team: All, player: All) { o = score(); }
rule "p" on each_player(team: All, slot: All) { kills = score(); }""", refuses_one("E0407", "E0504"))
known("R6-3", "notrun3: a test that names `std::vec` makes another right test \"not run\"", """
global hits: Number;
struct Pair { lo: Number, hi: Number }
fn record(ok: Bool) { if ok { hits += 1; } }
rule "setup" { let a = Pair { lo: 1, hi: 4 }; record(a.hi > a.lo); }
#[test] fn setup_records() { wait(1); assert(hits == 1); }
#[test] fn midpoint_halves() { assert(std::vec::midpoint(vector(0, 0, 0), vector(2, 2, 2)) == vector(1, 1, 1)); }""",
      test_runs())
known("N3d", "unused-body: two functions nobody calls change how a struct mode is compiled", """
global checks: Number = 0;
struct P { x: Number, y: Number }
struct Q { p: P, n: Number }
global g: Q = Q { p: P { x: 1, y: 2 }, n: 3 };
fn check(ok: Bool) { if !ok { checks += 1; } }
rule "Fields" { let mut a = Q { p: g.p, n: 2 }; check(a.n == 2); }""",
      lambda p: _same(p, "fn fl(v: Vector) -> Vector { v } fn other(a: Vector) -> Vector { fl(a) }"))
known("R7-4", "under `--experimental const-tables` a test's own constant array makes it \"not run\" (std array.ovr)", """
use std::array::*;
global limit: Number = 4;
#[test]
fn counts_elements_that_pass() {
    let xs = [1, 5, 9, 3];
    assert_eq(count_where(xs, |x| x > 4), 2);
    assert_eq(count_where(xs, |x| x > limit), 2);
    assert_eq(count_where(xs, |x| x > 100), 0);
}""", not_refused("--experimental", "const-tables"))

PKG_TK = {"overrust.toml": package("m", tk="tk"), "tk/overrust.toml": package("tk")}
known("R8-1", "pkg-init: a test that uses a package with an initialised global is \"not run\" (HIGH)", """
global o: Number;
rule "r" { wait(0.5); o = 3; }
#[test] fn t() { assert_eq(tk::tkf(2), 3); }""", test_runs(),
      tree={**PKG_TK, "tk/lib.ovr": "global tcfg: Number = 1;\npub fn tkf(n: Number) -> Number { return n + tcfg; }\n"})
known("R8-2", "pkg-rule: a test that uses a package with a rule is \"not run\" when the mode has a subroutine (HIGH)", """
global o: Number;
#[subroutine] fn s() { wait(0.1); o += 1; }
rule "r" { wait(0.5); s(); }
#[test] fn t() { assert_eq(tk::tkf(2), 3); }""", test_runs(),
      tree={**PKG_TK, "tk/lib.ovr": "global tcfg: Number;\npub fn tkf(n: Number) -> Number { return n + 1; }\n"
                                    "rule \"tk rule\" { wait(0.3); tcfg = tcfg + 1; }\n"})


def near_limit(lines, *flags):
    def judge(p):
        r = p.command("test", "main.ovr", "-q", *flags)
        said = r.out + r.err
        if r.code != 0 and "not run" in said:
            raise Wrong("a right test is \"not run\": " + " ".join(said.split())[-160:])
        if r.code != 0 and not re.search(r"too many |out of (global|player) variables|Workshop allows", said):
            raise Wrong("the test does not pass: " + " ".join(said.split())[-160:])
    return judge


SORTS = ("global arr: [Number] = [3, 1, 4, 1, 5, 9, 2, 6];\nglobal out: Number;\n"
         "rule \"r\" { wait(0.1); let mut s = 0; for i in 0..8 { s += arr.sorted()[i] * (arr.len() + 1) + "
         "arr.sorted()[7 - i]; } out = s; g0 = arr.sorted()[0] + arr.len(); }\n")
known("R8-3a", "notrun-plain122: with 122 globals a plain right test is \"not run\"",
      "".join(f"global g{i}: Number;\n" for i in range(122)) + SORTS +
      "#[test(seconds: 3)] fn t() { wait(1); let a = out; let b = a + 1; assert_eq(b, 311); }", near_limit(()))
known("R8-3b", "notrun-globals118: with 118 globals a test calling a subroutine is \"not run\"",
      "".join(f"global g{i}: Number;\n" for i in range(118)) + SORTS +
      "#[subroutine] fn w(k: Number) -> Number { let a = k * 2; wait(0.1); let b = a + k; wait(0.1); return a + b; }\n"
      "rule \"p\" on each_player(team: All, slot: All) { g1 = w(2); }\n"
      "#[test(seconds: 3)] fn t() { let x = w(3); assert_eq(x, 15); wait(1); assert_eq(out, 310); }", near_limit(()))
_SAY = 'small_message(all_players(), format!("{} {} {}", o, arr[0], arr[1])); o += arr[2] * 2; o -= arr[0]; ' \
       'small_message(all_players(), format!("{} {}", o, arr.len()));'
known("R8-3c", "notrun-subs126: with 126 subroutines and `--goal size` a right test is \"not run\"",
      "global o: Number;\nglobal arr: [Number] = [1, 2, 3];\n"
      f'rule "a" {{ {_SAY} ' + " ".join(f"s{i}({i});" for i in range(126)) + " }\n"
      f'rule "b" {{ wait(1); {_SAY} }}\nrule "c" {{ wait(2); {_SAY} }}\n'
      "#[test(seconds: 5)] fn t() { s0(5); s1(6); wait(3); assert(o > 0); }\n" +
      "".join(f"#[subroutine] fn s{i}(k: Number) {{ wait(0.05); o += k; }}\n" for i in range(126)),
      near_limit((), "--goal", "size"))
known("N7", "a package only tests use counts against the mode's global limit in `compile`",
      "".join(f"global g{i}: Number;\n" for i in range(128)) +
      'rule "r" { wait(1); ' + " ".join(f"g{i} = {i};" for i in range(128)) + " }\n"
      "#[test] fn t() { assert_eq(tk::tkf(2), 3); }", compiles,
      tree={**PKG_TK, "tk/lib.ovr": "global tkticks: Number;\n"
                                    "pub fn tkf(n: Number) -> Number { tkticks += 1; return n + 1; }\n"})


# A guard probe, no fault so far: the body of a function in a package only tests use must not shape the mode
# in a test's build (`compile` has no such package). The leak-c body changes vector folding where it counts,
# so a build that lets it count fails the test as "not run" (kills mutant M4 of mutate_src.py).
known("P1", "a test-only package's uncalled vector function shapes the mode in the test's build", VECTOR + """
#[test] fn t() { assert_eq(tk::tkf(2), 3); }""", test_runs(),
      tree={**PKG_TK, "tk/lib.ovr": "pub fn tkf(n: Number) -> Number { return n + 1; }\n"
                                    "pub fn unused(v: Vector) -> Vector { vector(v.x, 0, v.z) }\n"})

def _same_tree(p):
    """The compiled text is the same without the dependency `tk` (its line taken out of overrust.toml)."""
    with_tk = p.text()
    toml = p.work.files["overrust.toml"]
    p.work.put({"overrust.toml": "".join(x for x in toml.splitlines(True) if not x.startswith("tk = "))})
    try:
        alone = p.text()
    finally:
        p.work.put({"overrust.toml": toml})
    if with_tk != alone:
        raise Wrong("the compiled text differs with the unused dependency")


known("N8", "a dependency's `&mut self` method named like the mode's stops a struct local being folded", """
global o: Number;
struct S { n: Number }
impl S { fn get(self) -> Number { return self.n * 2; } }
rule "r" { let a = S { n: 3 }; o = a.get() + a.n; }""",
      lambda p: _same_tree(p),
      tree={**PKG_TK, "tk/lib.ovr": "pub fn tkf(n: Number) -> Number { return n + 1; }\n"
                                    "struct TkC { n: Number }\n"
                                    "impl TkC { fn get(&mut self) -> Number { self.n += 1; return self.n; } }\n"
                                    "pub fn tkc() -> Number { let mut c = TkC { n: 1 }; return c.get(); }\n"})
# The shape that kills mutant M4 of mutate_src.py: a std module only a test names has a `&mut self` method
# named like the mode's; the mode's test build must not see it (27445ad3 fails this as "not run").
known("P2", "a std method only a test reaches must not shape the test's build (std::timer `stop`)", """
global o: Number;
struct S { n: Number }
impl S { fn stop(self) -> Number { return self.n * 2; } }
rule "r" { let a = S { n: 3 }; o = a.stop() + a.n; }
#[test] fn t() { wait(1); assert_eq(o, 9); }
#[test] fn timer_counts() { let c = std::timer::Countdown::of(3); assert(c.remaining() > 2); }""", test_runs())

# Round 10 (rc5-round10/foreign-impl): the shapes of `pkggraph`'s seeded cases, as regression entries.
_KIT10 = {"kit/lib.ovr": "pub struct KitS { n: Number }\npub fn kmk() -> Number { return 1; }\n",
          "kit/overrust.toml": package("kit"), "tk/overrust.toml": package("tk", kit="../kit")}
known("N8b", "differs: an unused dependency's `&mut self` trait method on its dependency's struct, named like the "
      "mode's method, changes the compiled mode", """
global o: Number; global q: Number; struct S { n: Number } impl S { fn get(self) -> Number { return self.n * 2; } }
rule "r" { let a = S { n: 3 }; o = a.get() + a.n; q = kit::kmk(); }""", lambda p: _same_tree(p),
      tree={**_KIT10, "overrust.toml": package("app", kit="kit", tk="tk"),
            "tk/lib.ovr": "use kit::KitS;\npub trait KT { fn get(&mut self) -> Number; }\n"
                          "impl KT for KitS { fn get(&mut self) -> Number { self.n += 1; return self.n; } }\n"
                          "pub fn mk() -> Number { return kit::kmk(); }\n"})
known("R10-1", "fails: an unused dependency that impls a trait for its dependency's struct makes `compile` fail "
      "(E0330)", """
global o: Number; struct S { n: Number } impl S { fn get(self) -> Number { return self.n * 2; } }
rule "r" { let a = S { n: 3 }; o = a.get() + a.n; }""", lambda p: _same_tree(p),
      tree={**_KIT10, "overrust.toml": package("app", tk="tk"),
            "tk/lib.ovr": "use kit::KitS;\npub trait KT { fn zz(self) -> Number; }\n"
                          "impl KT for KitS { fn zz(self) -> Number { return 1; } }\n"})
known("R10-2", "std-type: an unused dependency that impls a trait for `std::round::Round` makes `compile` fail "
      "(E0330)", 'global o: Number; rule "r" { o = 9; }', lambda p: _same_tree(p),
      tree={"overrust.toml": package("app", tk="tk"), "tk/overrust.toml": package("tk"),
            "tk/lib.ovr": "use std::round::Round;\npub trait KT { fn zz(self) -> Number; }\n"
                          "impl KT for Round { fn zz(self) -> Number { return 1; } }\n"})

# Guard probes of rc5-final/mutants, no fault so far: the gaps of mutate_src.py's M16, M18 and M21, closed.
# P3: a method an unused dependency's impl gives Number, called by method syntax in the mode, is found (the build
# gives `Global.o = 4;`; M16 and M18 refuse it with E0444). `pkggraph` has it too, generated (`calls`).
known("P3", "a method of an unused dependency's impl for Number, called in the mode, is found", """
global o: Number;
rule "r" { o = 3.zz(); }""", every(compiles, gives(1, o=4)),
      tree={"overrust.toml": package("app", tk="tk"), "tk/overrust.toml": package("tk"),
            "tk/lib.ovr": "pub trait KT { fn zz(self) -> Number; }\n"
                          "impl KT for Number { fn zz(self) -> Number { return self + 1; } }\n"})
# P4: a rule of a package only tests use runs in the test's build, and the test sees what it did (M21 leaves the
# helper's rules out: `th::get() == 7 (0 != 7)`). `verdicts` has it too, generated (`right_tk_rule`).
known("P4", "a rule of a package only tests use runs in the test's build", """
global o: Number;
rule "r" { o = 3; }
#[test] fn helper_rule_ran() { wait(0.5); assert_eq(th::get(), 7); }""", test_runs(),
      tree={"overrust.toml": package("app", th="th"), "th/overrust.toml": package("th"),
            "th/lib.ovr": "global seen: Number;\nrule \"th set\" { seen = 7; }\n"
                          "pub fn get() -> Number { return seen; }\n"})
# P5: a player variable of a package only tests use keeps its initial value in the test's build (mutant M26 of
# mutate_src.py does not move it: `th::marks() == 10 (0 != 10)`). `verdicts` has it too, generated (`right_tk_player`).
known("P5", "a player variable of a package only tests use has its initial value in the test", """
global o: Number;
rule "r" { o = 3; }
#[test(players: 2)] fn helper_player_init() { wait(0.5); assert_eq(th::marks(), 10); }""", test_runs(),
      tree={"overrust.toml": package("app", th="th"), "th/overrust.toml": package("th"),
            "th/lib.ovr": "player mark: Number = 5;\npub fn marks() -> Number { let mut s = 0; "
                          "for p in all_players() { s += p.mark; } return s; }\n"})
