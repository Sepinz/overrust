"""Random programs whose right answers are known.

Each caller computes a value and compares it, in the program itself, with the value the evaluator in
lang.py gave for that player: `ok_N` and `bad_N` count the comparisons. `bad_N` must be 0 and `ok_N`
at least 1. So events may come in any number and order.

Modes (who calls, and why there is one right answer):
  nowait  No wait and no live argument. Actions between waits run together (docs/language.md, "How
          rules run"), so any mix of callers is right, wherever the compiler keeps things.
  lit     nowait, and every caller but one passes the same number, which docs/language.md lets a
          subroutine take as a constant. The odd one hides in every place a call can be.
  solo    One global rule runs everything, and the functions read and write a global, so the order of
          evaluation shows.
  player  With waits. Every caller is a player rule, so "parameters, result and locals live in player
          variables". One event rule (a player runs one instance of it), the player initialiser
          (over before that rule may start) and a `left` rule (bots leave LEAVE_GAP apart).
  global  With waits. Global rules only, which take turns by the clock.
Overlaps the docs call wrong (W0106, W0109, W0110, W0112) are never generated with waits: two rules of
one player, a global rule beside player rules, two leavers at once.
"""

import random
from dataclasses import dataclass, field

from lang import Eval, Fn, TooBig, Writer

EVENTS = ["each_player", "died", "final_blow", "elimination", "dealt_damage", "took_damage",
          "dealt_healing", "received_healing", "dealt_knockback", "received_knockback", "joined"]
MODES = ["nowait", "lit", "solo", "player", "global"]
READY, FIRST_LEAVE, LEAVE_GAP, SECONDS = 4, 6, 4, 14
LONGEST = 1.5               # seconds of waits in one evaluation
SEATS = 10                  # slot * 2 + team, for four players and two bots in slot 4
NAMES = ["a", "b", "c", "k", "q", "r", "t", "w", "acc2", "n1", "left2", "ret"]
ME = ("(event_player().slot_of() * 2 + (if team_of(event_player()) == Team::Team2 "
      "{ 1 } else { 0 }))")


@dataclass
class Program:
    """A generated program: lines per file, what it declares, what to expect."""
    mode: str
    files: dict
    declared: set
    callers: list = field(default_factory=list)     # (number, what it is)
    finals: dict = field(default_factory=dict)      # globals with one known final value
    fns: list = field(default_factory=list)
    left_lines: list = field(default_factory=list)
    features: set = field(default_factory=set)

    def text(self, tests=()):
        """The files, the tests after everything else in main.ovr."""
        main = "\n".join([*self.files["main.ovr"], *tests]) + "\n"
        return {**{n: "\n".join(v) + "\n" for n, v in self.files.items()}, "main.ovr": main}


class Gen:
    def __init__(self, rng, mode, left=None, vary=False):
        self.r, self.mode, self.vary = rng, mode, vary
        self.left = left
        self.fns = []
        self.waits = mode in ("player", "global")
        self.lit = rng.randint(1, 4)

    # Expressions. `names` are the numbers in reach, `k` the functions that may be called (index < k).

    def atom(self, names):
        if names and self.r.random() < 0.6:
            return ("v", self.r.choice(names))
        if self.r.random() < 0.2:
            return ("v", "cfg")
        return ("n", self.r.randint(0, 5))

    def pure(self, names, depth=0):
        r = self.r.random()
        if depth > 1 or r < 0.3:
            return self.atom(names)
        if r < 0.36:
            return ("at", "tab", ("bin", "%", self.pure(names, depth + 1), ("n", 4)))
        if r < 0.42:
            return ("if", self.test(names), self.atom(names), self.atom(names))
        op = self.r.choice(["+", "+", "*", "max", "min", "gap", "%"])
        b = ("n", self.r.randint(2, 9)) if op == "%" else self.pure(names, depth + 1)
        return ("bin", op, self.pure(names, depth + 1), b)

    def test(self, names):
        return (self.r.choice(["<", ">", "<=", ">=", "==", "!="]), self.pure(names, 1), self.atom(names))

    def call(self, names, k, inside=None, depth=0, f=None, lit=None):
        """A call of a function below `k`, its arguments numbers or calls themselves."""
        f = f or self.fns[self.r.randrange(k)]
        args = []
        for i, (n, default) in enumerate(f.params):
            rest_default = all(d for _, d in f.params[i:])
            if f.kind == "hof" and n == "p":
                body = ("bin", "+", ("v", "x"), self.atom(names))
                if f.index and self.r.random() < 0.6:
                    body = self.call(["x", *names], f.index, inside, 2)
                args.append(("clo", "x", body))
            elif rest_default and self.r.random() < 0.4:
                args += [None] * (len(f.params) - i)
                break
            elif lit is not None:
                args.append(("n", lit))
            elif depth < 1 and k and self.r.random() < 0.15:
                args.append(self.call(names, k, inside, depth + 1))
            elif self.r.random() < 0.5 and not self.vary:
                args.append(("n", self.r.randint(0, 5)))
            else:
                a = ("bin", "%", self.pure(names, 1), ("n", 6))
                args.append(("bin", "+", a, ("v", "zero")) if self.vary else a)
        form = {"method": ["dot", "path"], "trait": ["struct", "number"], "free": ["pos", "named"],
                "assoc": ["S", "Self"] if inside == "S" else ["S"]}.get(f.kind, ["pos"])
        return ("call", f.index, args, self.r.choice(form))

    def value(self, names, k, inside=None):
        """An expression that may call, kept small."""
        e = self.pure(names)
        if k and self.r.random() < 0.6:
            e = ("bin", "+", e, self.call(names, k, inside))
            if self.r.random() < 0.3:
                e = ("bin", "+", e, self.atom(names))
        return ("bin", "%", e, ("n", 47))

    # Functions

    def block(self, names, k, inside, depth, n, loop=False, ret=False):
        """Statements; names declared here end with the block. `names` can be read, `self.mut` set."""
        names, out = list(names), []
        for _ in range(n):
            kinds = ["let", "let", "set", "add", "if", "for", "while", "loop", "each", "match", "struct",
                     "do", "shared"]
            if self.waits:
                kinds += ["wait"] * 4
            if loop:
                kinds += ["leave"]
            if ret and not loop:
                kinds += ["ret"]
            if self.fixed:      # known bug N1: a provided method of a trait cannot assign its local
                kinds = [x for x in kinds if x not in ("set", "add", "while", "loop")]
            kind = self.r.choice(kinds)
            deeper = depth < 2
            if kind == "let":
                out.append(("let", new := self.fresh(), self.value(names, k, inside)))
                self.mut.append(new)
                names.append(new)
            elif kind in ("set", "add") and (own := [x for x in self.mut if x in names]):
                name = self.r.choice(own)
                e = self.value(names, k, inside)
                out.append((kind, name, e))
                if kind == "add":
                    out.append(("set", name, ("bin", "%", ("v", name), ("n", 53))))
            elif kind == "wait" and self.waits:
                out.append(("wait", self.r.choice([0.1, 0.1, 0.2])))
            elif kind == "if" and deeper:
                t = self.test(names)
                if k and self.r.random() < 0.25:
                    t = (t[0], self.call(names, k, inside), t[2])
                out.append(("if", t, self.block(names, k, inside, depth + 1, self.r.randint(1, 2), loop, ret),
                            self.block(names, k, inside, depth + 1, self.r.randint(0, 2), loop, ret)))
            elif kind == "match" and deeper:
                out.append(("match", ("bin", "%", self.value(names, k, inside), ("n", 3)),
                            [self.block(names, k, inside, depth + 1, 1, loop, ret) for _ in range(3)]))
            elif kind in ("for", "while", "loop") and deeper:
                i = self.fresh()
                bound = self.r.choice([("n", self.r.randint(1, 4)),
                                       ("bin", "%", self.atom(names), ("n", 4))])
                out.append((kind, i, bound, self.block([*names, i], k, inside, depth + 1,
                                                       self.r.randint(1, 2), True, ret)))
            elif kind == "each" and deeper:
                arr, x = self.fresh(), self.fresh()
                out.append(("arr", arr, [self.value(names, k, inside) for _ in range(self.r.randint(1, 3))]))
                out.append(("each", x, ("v", arr), self.block([*names, x], k, inside, depth + 1,
                                                              self.r.randint(1, 2), True, ret)))
            elif kind == "struct":
                s = self.fresh()
                out.append(("struct", s, self.value(names, k, inside), self.value(names, k, inside)))
                names += [s + ".a", s + ".b"]
                self.mut += [s + ".a", s + ".b"]
            elif kind == "leave":
                out.append(("if", self.test(names), [(self.r.choice(["break", "continue"]),)], []))
            elif kind == "ret":
                out.append(("if", self.test(names), [("ret", self.value(names, k, inside))], []))
            elif kind == "do" and k:
                out.append(("do", self.call(names, k, inside)))
            elif kind == "shared" and self.mode == "solo":
                out.append(("shared", "acc", ("bin", "%", ("bin", "+", ("bin", "*", ("v", "acc"), ("n", 3)),
                                                           self.value(names, k, inside)), ("n", 97))))
                names.append("acc")
        self.scope = names
        return out

    def fresh(self):
        """A local's name: the same few in every function, and now and then a function's own name."""
        pool = [n for n in NAMES if n not in self.used]
        if self.fns and self.r.random() < 0.05:
            pool += [f"g{self.r.randint(0, 3)}"] * 4
        name = self.r.choice([n for n in pool if n not in self.used] or [f"v{len(self.used)}"])
        self.used.add(name)
        return name

    def function(self, i):
        kind = self.r.choice(["free", "free", "free", "assoc", "assoc", "method", "method", "generic",
                              "trait", "genstruct", "hof"])
        first = {"method": "self.v", "genstruct": "self.v", "trait": "self.val()"}.get(kind, "n")
        params = [(first, None)]
        if kind == "hof":
            params.append(("p", None))
        elif self.r.random() < 0.5:
            default = None
            if self.r.random() < 0.6:
                default = ("n", self.r.randint(1, 4))
                if self.vary:
                    default = ("bin", "+", default, ("v", "zero"))
                elif i and self.r.random() < 0.6:
                    default = self.call([], i, None, 1)
            params.append(("m", default))
        if kind in ("free", "assoc") and len(params) == 1 and self.r.random() < 0.25:
            default = ("n", self.r.randint(1, 4)) if not i else self.call([], i, None, 1)
            params = [("n", ("bin", "+", default, ("v", "zero")) if self.vary else default)]
        sub = kind in ("free", "assoc", "method") and self.r.random() < 0.85
        f = Fn(i, kind, params, sub, "util" if kind == "free" and self.r.random() < 0.15 else "main")
        self.used, self.mut, self.fixed = {"n", "m", "p", "x"}, [], kind == "trait"
        names = [n for n, _ in params if n != "p"]
        inside = "S" if kind in ("assoc", "method") else None
        if kind == "hof":
            f.body = [("let", "q", ("apply", "p", ("v", "n"))),
                      ("let", "r", ("apply", "p", ("bin", "%", ("v", "q"), ("n", 5)))),
                      ("ret", ("bin", "%", ("bin", "+", ("v", "q"), ("bin", "*", ("v", "r"), ("n", 2))),
                               ("n", 47)))]
            return f
        recursive = sub and self.r.random() < 0.2
        body = self.block(names, i, inside, 0, self.r.randint(1, 4), ret=True)
        end = self.value(self.scope, i, inside)
        if recursive:
            f.keep_sub = True
            again = ("call", i, [("bin", "gap", ("v", first), ("n", 1)), *[("v", n) for n, _ in params[1:]]],
                     {"method": "dot", "assoc": "Self"}.get(kind, "pos"))
            k = self.fresh()
            body = [("if", ("<", ("v", first), ("n", 1)), [("ret", self.value(names, i, inside))], []), *body,
                    ("let", k, self.pure(self.scope)), ("let", k2 := self.fresh(), again)]
            end = ("bin", "%", ("bin", "+", end, ("bin", "+", ("v", k), ("v", k2))), ("n", 47))
        f.body = [*body, ("ret", end)]
        return f

    # The program

    def draw(self):
        n = self.r.randint(2, 5)
        self.fns = []
        for i in range(n):
            self.fns.append(self.function(i))
        if not any(f.sub for f in self.fns):
            raise TooBig
        return self.program()

    def entry(self, names, odd=False):
        """What a caller computes: one or two calls of the later functions."""
        n = len(self.fns)
        lit = None
        if self.mode == "lit":
            lit = self.lit + 1 if odd else self.lit
        last = self.fns[self.r.randrange(max(0, n - 2), n)]
        e = self.call(names, n, f=last, lit=lit)
        if self.r.random() < 0.5:
            e = ("bin", "+", e, self.call(names, n, lit=lit))
        return e

    def expect(self, e, env, shared=None, waits=True):
        ev = Eval(self.fns, shared if shared is not None else self.globals())
        v = ev.expr(e, env)
        if ev.waited > LONGEST or (ev.waited and not waits):
            raise TooBig
        return v

    def globals(self):
        return {"cfg": 3, "zero": 0, "tab": [2, 7, 1, 8], "acc": 1}

    def caller(self, kind, number, odd):
        """Lines of one caller, and the globals with known final values."""
        w = Writer(self.fns)
        ok, bad, got = f"ok_{number}", f"bad_{number}", f"got_{number}"
        counts = [f"global {ok}: Number;", f"global {bad}: Number;", f"global {got}: Number;"]
        if kind == "ginit":
            e = self.entry([], odd)
            return [f"global init_{number}: Number = {w.expr(e)};"], {
                f"init_{number}": self.expect(e, {}, waits=False)}
        if kind == "solo":
            shared, lines = self.globals(), []
            finals = {}
            for i in range(self.r.randint(1, 3)):
                e = self.entry(["acc"], odd)
                finals[f"solo_{number}_{i}"] = self.expect(e, {}, shared)
                lines.append(f"    solo_{number}_{i} = {w.expr(e)};")
            finals["acc"] = shared["acc"]
            decl = [f"global {n}: Number;" for n in finals if n != "acc"]
            return [*decl, f'rule "solo {number}" {{', "    wait(1); //!", *lines, "}"], finals
        e = self.entry(["me"], odd)
        want = [self.expect(e, {"me": me}) for me in range(SEATS)]
        check = [f"    let got = {w.expr(e)};", f"    if got == {want}[me] {{ //!", f"        {ok} += 1; //!",
                 "    } else { //!", f"        {bad} += 1; //!", f"        {got} = got; //!", "    } //!"]
        me = [f"    let me = {ME}; //!"]
        if kind == "pinit":
            mine = w.expr(e).replace("me", "\0")
            mine = w.expr(self.rename(e, ME))
            return [*counts, f"player pinit_{number}: Number = {mine};",
                    f'rule "r{number}" on each_player(team: All, player: All) when ready == 1 {{ //!', *me,
                    f"    let got = pinit_{number}; //!", *check[1:], "} //!"], {}
        if kind == "global":
            at = 1 + number * (LONGEST + 0.5)
            head = [f'rule "r{number}" {{ //!', f"    wait({at}); //!", f"    let me = {self.r.randint(0, 5)}; //!"]
        elif kind == "left":
            counts.append(f"global seen_{number}: Number;")
            head = [f'rule "r{number}" on left(team: All, player: All) {{ //!',
                    f"    let me = seen_{number}; //!", f"    seen_{number} += 1; //!"]
        else:
            when = "" if kind == "joined" else " when ready == 1"
            head = [f'rule "r{number}" on {kind}(team: All, player: All){when} {{ //!', *me]
        how = self.r.choice(["direct", "direct", "job", "start"])
        if self.waits and kind not in ("each_player", "global", "joined", "left"):
            how = "direct" if how == "start" else how       # a started rule may overlap the next event's
        if how == "direct" or self.mode == "lit":
            return [*counts, *head, *check, "} //!"], {}
        run = f"    job_{number}();" if how == "job" else \
            f"    start_rule(job_{number}, StartRuleBehavior::RestartRule);"
        start = [x for x in head if "let me" not in x]
        pre = [x for x in head if "let me" in x]
        if kind in ("left", "global"):      # `me` is read where the job starts
            start, pre = head[:1] + [x for x in head[1:] if "wait" in x], \
                [x for x in head[1:] if "wait" not in x]
        return [*counts, "#[subroutine]", f"fn job_{number}() {{ //!", *pre, *check, "} //!",
                *start, run, "} //!"], {}

    def rename(self, e, text):
        """`me` replaced by the expression it stands for, where no local can hold it."""
        if isinstance(e, tuple):
            if e == ("v", "me"):
                return ("v", text)
            return tuple(self.rename(x, text) for x in e)
        return [self.rename(x, text) for x in e] if isinstance(e, list) else e

    def kinds(self):
        r = self.r
        if self.mode == "solo":
            return ["solo"]
        if self.mode == "global":
            return ["global"] * r.randint(1, 3)
        if self.mode == "player":
            event = r.choice(EVENTS)
            out = [event]
            if event != "joined" and r.random() < 0.4:
                out.append("pinit")
        else:
            out = r.sample(EVENTS, r.randint(1, 2)) + [k for k in ("global", "ginit", "pinit")
                                                       if r.random() < 0.5]
        if self.left or (self.left is None and r.random() < 0.5):
            out.append("left")
        return out

    def program(self):
        kinds = self.kinds()
        odd = self.r.randrange(len(kinds))
        files = {"main.ovr": []}
        out = files["main.ovr"]
        util = [f for f in self.fns if f.file == "util"]
        w = Writer(self.fns)
        if util:
            out.append("mod util;")
            files["util.ovr"] = w.functions(util)
        out += ["struct S { v: Number } //!", "struct W<Q> { v: Q } //!", "struct P2 { a: Number, b: Number } //!",
                "global ready: Number; //!", "global cfg: Number = 3; //!", "global zero: Number; //!",
                "global tab: [Number] = [2, 7, 1, 8]; //!", "global acc: Number = 1; //!",
                "trait Val { //!", "    fn val(self) -> Number; //!",
                *w.functions([f for f in self.fns if f.kind == "trait"], "    "), "} //!",
                "impl Val for S { fn val(self) -> Number { self.v } } //!",
                "impl Val for Number { fn val(self) -> Number { self } } //!",
                "impl S { //!", *w.functions([f for f in self.fns if f.kind in ("assoc", "method")], "    "), "} //!",
                "impl<Q> W<Q> { //!", "    fn of(v: Q) -> Self { W { v } } //!", *w.functions([f for f in self.fns if f.kind == "genstruct"], "    "), "} //!",
                *w.functions([f for f in self.fns if f.kind in ("free", "generic", "hof") and f.file == "main"])]
        p = Program(self.mode, files, set(), fns=self.fns)
        for number, kind in enumerate(kinds):
            lines, finals = self.caller(kind, number, number == odd)
            p.finals.update(finals)
            p.callers.append((number, kind))
            if kind == "left":
                p.left_lines = [x for x in lines if not x.startswith("global")]
            out += lines
        if self.vary:               # every result has a reader besides the left rule: an unread one is not stored
            out.append('rule "reader" on each_player(team: All, player: All) when ready == 9 { //!')
            for f in self.fns:
                if f.sub:
                    out.append(f"    acc = {w.expr(self.call(['zero'], len(self.fns), f=f))}; //!")
            out.append("} //!")
        out += ['rule "driver" { //!', "    wait(2); //!",
                "    create_dummy_bot(Hero::Ana, Team::Team1, 4, vector(0, 0, 0), vector(0, 0, 1)); //!",
                "    create_dummy_bot(Hero::Ana, Team::Team2, 4, vector(0, 0, 0), vector(0, 0, 1)); //!",
                f"    wait({READY - 2}); //!", "    ready = 1; //!", f"    wait({FIRST_LEAVE - READY}); //!",
                "    destroy_dummy_bot(Team::Team1, 4); //!", f"    wait({LEAVE_GAP}); //!",
                "    destroy_dummy_bot(Team::Team2, 4); //!", "} //!"]
        p.declared = declared([*out, *files.get("util.ovr", [])])
        p.features = {f.kind for f in self.fns} | {"recursive" for f in self.fns if f.keep_sub} | set(kinds)
        return p


def declared(lines):
    return {x.split()[1].rstrip(":") for x in lines if x.startswith(("global ", "player "))}


def generate(seed, mode, left=None, vary=False):
    """The program of a seed: the first draw that stays small enough to run."""
    for attempt in range(400):
        rng = random.Random(f"{mode}/{seed}/{attempt}")
        try:
            return Gen(rng, mode, left, vary).draw()
        except TooBig:
            continue
    raise RuntimeError(f"no program for {mode}/{seed}")


def inline(files):
    """The same program with every `#[subroutine]` removed that may be: a recursive function and a job
    (started by name) must stay one."""
    out = {}
    for name, text in files.items():
        lines, keep = text.split("\n"), []
        for i, line in enumerate(lines):
            if line.strip() == "#[subroutine]" and i + 1 < len(lines):
                head = lines[i + 1].split("fn ", 1)[-1].split("(")[0]
                body = text.split("fn " + head + "(", 1)[-1].split("\n" + line.split("#")[0] + "}", 1)[0]
                again = f"{head}(" in body.split("{", 1)[-1]
                if not again and not head.startswith("job_"):
                    continue
            keep.append(line)
        out[name] = "\n".join(keep)
    return out
