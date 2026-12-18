"""Check 5: the neighbourhood of the two bugs that shipped.

(a) Loops and temporaries of a `left` rule kept on the player who left: every kind of loop and local,
    alone in a `left` rule (the functions inlined), in a subroutine only it runs, and in one it shares.
(b) A number that the noticed callers pass taking the place of what an unnoticed caller passes: one odd
    caller with another number, in every place a call can stand, once for each.
The first judges text and results; the second results only."""

import c_equivalence
import gen
from core import Case, Finding, command_of, compile_files, pick_flags
from tool import Work, simulate

SEEDS = 800_000
BODY = "{attr}fn z({self_}n: Number{default}) -> Number {{\n    let a = {n} * 2;\n    return a + {n};\n}}"
# Where the odd call stands: (declarations, an initialiser or a rule's lines that set `odd`).
PLACES = {
    "a rule": ([], "odd = z(7);"), "a global initialiser": (["global first: Number = z(7);"], "odd = first;"),
    "an initialiser through a function": (["fn f() -> Number {", "    return z(7);", "}",
                                           "global first: Number = f();"], "odd = first;"),
    "a default": (["fn f(x: Number = z(7)) -> Number {", "    return x;", "}"], "odd = f();"),
    "a default in a default": (["fn g(x: Number = z(7)) -> Number {", "    return x;", "}",
                                "fn f(x: Number = g()) -> Number {", "    return x;", "}"], "odd = f();"),
    "a subroutine's default": (["#[subroutine]", "fn f(x: Number = z(7)) -> Number {", "    return x;", "}"],
                               "odd = f();"),
    "a method": (["struct A { v: Number }", "impl A {", "    fn go(self) -> Number {", "        return z(self.v);",
                  "    }", "}"], "odd = (A { v: 7 }).go();"),
    "an associated function": (["struct A { v: Number }", "impl A {", "    fn go() -> Number {", "        return z(7);",
                                "    }", "    fn by() -> Number {", "        return Self::go();", "    }", "}"],
                               "odd = A::by();"),
    "a method's default": (["struct A { v: Number }", "impl A {", "    fn go(self, x: Number = z(7)) -> Number {",
                            "        return x;", "    }", "}"], "odd = (A { v: 1 }).go();"),
    "a trait": (["trait T9 {", "    fn go(self) -> Number;", "}", "impl T9 for Number {", "    fn go(self) -> Number {",
                 "        return z(7);", "    }", "}"], "odd = total.go();"),
    "a provided method": (["trait T9 {", "    fn go(self) -> Number {", "        return z(7);", "    }", "}",
                           "impl T9 for Number {", "}"], "odd = total.go();"),
    "a generic function": (["fn f<Q>(_x: Q) -> Number {", "    return z(7);", "}"], "odd = f(true);"),
    "a closure": (["fn f(g: fn(Number) -> Number) -> Number {", "    return g(7);", "}"], "odd = f(|x| z(x));"),
    "a generic struct": (["struct B<Q> { v: Q }", "impl<Q> B<Q> {", "    fn of(v: Q) -> Self {", "        B { v }",
                          "    }", "    fn go(self) -> Number {", "        return z(7);", "    }", "}"],
                         "odd = B::<Number>::of(1).go();"),
    "an argument of another call": ([], "odd = z(7) + abs(z(7) - 21);"),
    "a subroutine": (["#[subroutine]", "fn f() {", "    odd = z(7);", "}"], "f();"),
    "a started rule": (["#[subroutine]", "fn f() {", "    odd = z(7);", "}"],
                       "start_rule(f, StartRuleBehavior::RestartRule);"),
    "an array": ([], "odd = [z(7), 1][0];"), "a struct literal": (["struct P { a: Number }"],
                                                                  "let p = P { a: z(7) };\n    odd = p.a;"),
    "a condition": ([], "if z(7) == 21 {\n        odd = 21;\n    }"),
    "a loop's array": ([], "for x in [z(7)] {\n        odd = x;\n    }"),
    "a match": ([], "match z(7) {\n        21 => {\n            odd = 21;\n        }\n        _ => {\n"
                    "            odd = 1;\n        }\n    }"),
    "another file": (["mod far;"], "odd = far_z();"),
    "an expanded rule's function": (["#[each(q: 7 | 8)]", "fn each_{q}() -> Number {", "    return z(q);", "}"],
                                    "odd = each_7();")}
NOTICED = {"a rule": ['rule "n" {', "    wait(2);", "    total = z(2);", "}"],
           "a player rule": ['rule "n" on each_player(team: All, player: All) {', "    wait(2);", "    total = z(2);", "}"],
           "two rules": ['rule "n" on died(team: All, player: All) {', "    total = z(2);", "}", 'rule "m" {',
                         "    wait(2);", "    total = z(2);", "}"]}


def cases(ctx, seeds, start=0):
    for place in PLACES:
        for noticed in NOTICED:
            for form in ("free", "assoc"):
                yield Case("released", f"literal/{place}/{noticed}/{form}".replace(" ", "-"),
                           lambda c, p=place, n=noticed, f=form: literal(c, p, n, f))
    for seed in range(start, start + seeds):
        yield Case("released", f"lit/{seed}", lambda c, s=seed: c_equivalence.run(c, "lit", s + SEEDS))
        yield Case("released", f"left/{seed}", lambda c, s=seed: alone(c, s))


def literal(ctx, place, noticed, form):
    """`z(7)` is 21 wherever it stands, though every other call is `z(2)`."""
    decls, use = PLACES[place]
    fn = BODY.format(attr="#[subroutine]\n", self_="", default="", n="n").splitlines()
    lines = [*(x for x in decls if x.startswith("mod ")), "global total: Number;", "global odd: Number;",
             "struct Z { v: Number }", "impl Z {", *(fn if form == "assoc" else []), "}",
             *(fn if form == "free" else []), *(x for x in decls if not x.startswith("mod ")), *NOTICED[noticed],
             'rule "odd" {', "    wait(1);", f"    {use}", "}"]
    files = {"main.ovr": "\n".join(lines) + "\n"}
    if "mod far;" in decls:
        files["far.ovr"] = "fn far_z() -> Number {\n    return z(7);\n}\n"
    if form == "assoc":
        files = {n: t.replace("z(7)", "Z::z(7)").replace("z(2)", "Z::z(2)").replace("z(self.v)", "Z::z(self.v)")
                 .replace("z(x)", "Z::z(x)").replace("z(q)", "Z::z(q)") for n, t in files.items()}
    flags = pick_flags(len(place) + len(noticed), 1 + (form == "free"))
    with Work(files) as w:
        ow, refused = compile_files(ctx, w, flags)
        if refused:
            return [refused]
        values, r, _ = simulate(ctx.sim, w.path, ow, 4)
    ctx.count("released: places of an odd number tried")
    if values and values.get("odd") == 21:
        return []
    return [Finding("wrong result", f"a number is lost: the call in {place}", f"odd is {values and values.get('odd')}, "
                    f"not 21; every other call ({noticed}) passes 2", files, command_of(r), ow)]


def alone(ctx, seed):
    """A `left` rule with loops and locals of its own: the program with its functions inlined."""
    program = gen.generate(seed + SEEDS, "player" if seed % 2 else "nowait", True)
    files = program.text()
    form = "inlined" if seed % 3 else "subroutine"
    return c_equivalence.judge(ctx, program, gen.inline(files) if form == "inlined" else files, pick_flags(seed), form)
