"""A small part of the language, twice: written as source, and evaluated here.

The evaluator is the oracle. It follows docs/language.md ("Evaluation order", "Statements",
"Functions", "Subroutines"): every call has its own parameters, locals and result, whether or not it
is a subroutine; operands and arguments are evaluated left to right, each once; a `for` range reads
its bound again before each turn; `for x in array` runs over the array as it was. It knows nothing of
the compiler. Numbers stay whole, not negative and below LARGE, where the game's 32 bit numbers are
exact.

Expressions are tuples:
  ("n", 3) ("v", name) ("bin", op, a, b) ("if", (cmp, a, b), x, y) ("at", array name, index)
  ("call", f, args, form), an argument None for one left to its default, and
  ("clo", name, body) for a closure.
Statements are tuples too, see `Eval.stmt` and `Writer.stmt`.
"""

LARGE = 1_000_000


class TooBig(Exception):
    """The program does more than a check should run; the generator draws another."""


class Return(Exception):
    def __init__(self, value):
        super().__init__()
        self.value = value


class Break(Exception):
    pass


class Continue(Exception):
    pass


class Fn:
    """A function of the generated program.

    kind: free, assoc (S::f), method (on S), generic (a type parameter), trait (a provided method of a
    trait S and Number implement), genstruct (a method of W<T>) or hof (takes a closure)."""

    def __init__(self, index, kind, params, sub, file="main"):
        self.index, self.kind, self.params, self.sub, self.file = index, kind, params, sub, file
        self.name = f"f{index}"
        self.body = []
        self.keep_sub = False       # recursive: inlining it is an error (E0459)

    def inlined(self):
        return not self.sub


class Eval:
    """Runs expressions and statements. `steps` and `waited` bound what a program may cost."""

    OPS = {"+": lambda a, b: a + b, "*": lambda a, b: a * b, "%": lambda a, b: a % b,
           "max": max, "min": min, "gap": lambda a, b: abs(a - b)}
    TESTS = {"<": lambda a, b: a < b, ">": lambda a, b: a > b, "<=": lambda a, b: a <= b,
             ">=": lambda a, b: a >= b, "==": lambda a, b: a == b, "!=": lambda a, b: a != b}

    def __init__(self, fns, shared, step_limit=1500):
        self.fns, self.shared = fns, shared     # shared: the globals, read and written by name
        self.steps, self.waited, self.step_limit = 0, 0.0, step_limit

    def tick(self):
        self.steps += 1
        if self.steps > self.step_limit:
            raise TooBig

    def test(self, t, env):
        return self.TESTS[t[0]](self.expr(t[1], env), self.expr(t[2], env))

    def expr(self, e, env):
        self.tick()
        kind = e[0]
        if kind == "n":
            return e[1]
        if kind == "v":
            return env[e[1]] if e[1] in env else self.shared[e[1]]
        if kind == "bin":
            a = self.expr(e[2], env)
            v = self.OPS[e[1]](a, self.expr(e[3], env))
            if v > LARGE:
                raise TooBig
            return v
        if kind == "if":
            return self.expr(e[2] if self.test(e[1], env) else e[3], env)
        if kind == "at":
            a = env[e[1]] if e[1] in env else self.shared[e[1]]
            return a[self.expr(e[2], env)]
        if kind == "apply":                     # a closure parameter, called
            clo, outer = env[e[1]]
            return self.expr(clo[2], {**outer, clo[1]: self.expr(e[2], env)})
        return self.call(e, env)

    def call(self, e, env):
        f, args = self.fns[e[1]], e[2]
        values = []
        for a, (_, default) in zip(args, f.params):
            if a is None:
                values.append(self.expr(default, {}))
            elif a[0] == "clo":
                values.append((a, env))
            else:
                values.append(self.expr(a, env))
        inner = dict(zip((n for n, _ in f.params), values))
        try:
            self.block(f.body, inner)
        except Return as r:
            return r.value
        raise AssertionError(f"{f.name} ended without a value")

    def block(self, body, env):
        for s in body:
            self.stmt(s, env)

    def turn(self, body, env):
        try:
            self.block(body, env)
        except Continue:
            pass

    def stmt(self, s, env):
        self.tick()
        kind = s[0]
        if kind in ("let", "set"):
            env[s[1]] = self.expr(s[2], env)
        elif kind == "add":                     # name += e: the value first, then the place
            v = self.expr(s[2], env)
            env[s[1]] += v
            if env[s[1]] > LARGE:
                raise TooBig
        elif kind == "shared":                  # a global of the program
            self.shared[s[1]] = self.expr(s[2], env)
        elif kind == "arr":
            env[s[1]] = [self.expr(x, env) for x in s[2]]
        elif kind == "struct":
            env[s[1] + ".a"], env[s[1] + ".b"] = self.expr(s[2], env), self.expr(s[3], env)
        elif kind == "if":
            self.block(s[2] if self.test(s[1], env) else s[3], env)
        elif kind == "match":
            v = self.expr(s[1], env)
            self.block(s[2][min(v, len(s[2]) - 1)], env)
        elif kind == "wait":
            self.waited += s[1]
        elif kind == "ret":
            raise Return(self.expr(s[1], env))
        elif kind == "break":
            raise Break
        elif kind == "continue":
            raise Continue
        elif kind == "do":
            self.expr(s[1], env)
        else:
            self.loop(s, env)

    def loop(self, s, env):
        kind, name, bound, body = s
        try:
            if kind == "for":
                i = 0
                while i < self.expr(bound, env):
                    env[name] = i
                    self.turn(body, env)
                    i += 1
            elif kind == "each":
                for x in list(env[bound[1]]):
                    env[name] = x
                    self.turn(body, env)
            elif kind == "while":               # `name` counts down from `bound`
                env[name] = self.expr(bound, env)
                while env[name] > 0:
                    self.tick()
                    env[name] -= 1
                    self.turn(body, env)
            elif kind == "loop":                # `name` counts up, and the loop leaves at `bound`
                env[name] = 0
                while True:
                    self.tick()
                    env[name] += 1
                    if env[name] > self.expr(bound, env):
                        break
                    self.turn(body, env)
            else:
                raise AssertionError(kind)
        except Break:
            pass


class Writer:
    """Source text, one statement a line, so that a reducer can drop lines."""

    TYPES = {"hof": "fn(Number) -> Number"}

    def __init__(self, fns):
        self.fns = fns

    def expr(self, e):
        kind = e[0]
        if kind == "n":
            return str(e[1])
        if kind == "v":
            return e[1]
        if kind == "bin":
            a, b = self.expr(e[2]), self.expr(e[3])
            if e[1] in ("max", "min"):
                return f"{e[1]}({a}, {b})"
            if e[1] == "gap":
                return f"abs({a} - {b})"
            return f"({a} {e[1]} {b})"
        if kind == "if":
            return f"(if {self.test(e[1])} {{ {self.expr(e[2])} }} else {{ {self.expr(e[3])} }})"
        if kind == "at":
            return f"{e[1]}[{self.expr(e[2])}]"
        if kind == "apply":
            return f"{e[1]}({self.expr(e[2])})"
        if kind == "clo":
            return f"|{e[1]}| {self.expr(e[2])}"
        return self.call(e)

    def test(self, t):
        return f"{self.expr(t[1])} {t[0]} {self.expr(t[2])}"

    def call(self, e):
        f, form = self.fns[e[1]], e[3]
        given = [(n, self.expr(a)) for (n, _), a in zip(f.params, e[2]) if a is not None]
        if f.kind in ("free", "hof"):
            return f"{f.name}({', '.join(f'{n}: {a}' if form == 'named' else a for n, a in given)})"
        if f.kind == "assoc":
            return f"{'Self' if form == 'Self' else 'S'}::{f.name}({', '.join(a for _, a in given)})"
        if f.kind == "generic":
            return f"{f.name}({', '.join(['7', *(a for _, a in given)])})"
        first, rest = given[0][1], [a for _, a in given[1:]]
        if f.kind == "method" and form == "path":
            return f"S::{f.name}({', '.join([f'S {{ v: {first} }}', *rest])})"
        if f.kind == "trait" and form == "number":
            return f"({first} + 0).{f.name}({', '.join(rest)})"
        holder = f"W::<Number>::of({first})" if f.kind == "genstruct" else f"(S {{ v: {first} }})"
        return f"{holder}.{f.name}({', '.join(rest)})"

    def block(self, body, pad):
        return [line for s in body for line in self.stmt(s, pad)]

    def stmt(self, s, pad):
        kind, inner = s[0], pad + "    "
        x = self.expr
        if kind == "let":
            return [f"{pad}let mut {s[1]} = {x(s[2])};"]
        if kind in ("set", "shared"):
            return [f"{pad}{s[1]} = {x(s[2])};"]
        if kind == "add":
            return [f"{pad}{s[1]} += {x(s[2])};"]
        if kind == "arr":
            return [f"{pad}let mut {s[1]} = [{', '.join(x(e) for e in s[2])}];"]
        if kind == "struct":
            return [f"{pad}let mut {s[1]} = P2 {{ a: {x(s[2])}, b: {x(s[3])} }};"]
        if kind == "wait":
            return [f"{pad}wait({s[1]});"]
        if kind == "ret":
            return [f"{pad}return {x(s[1])};"]
        if kind in ("break", "continue"):
            return [f"{pad}{kind};"]
        if kind == "do":
            return [f"{pad}{x(s[1])};"]
        if kind == "if":
            out = [f"{pad}if {self.test(s[1])} {{", *self.block(s[2], inner)]
            if s[3]:
                out += [f"{pad}}} else {{", *self.block(s[3], inner)]
            return [*out, f"{pad}}}"]
        if kind == "match":
            out = [f"{pad}match {x(s[1])} {{"]
            for i, arm in enumerate(s[2]):
                label = i if i < len(s[2]) - 1 else "_"
                out += [f"{inner}{label} => {{", *self.block(arm, inner + "    "), f"{inner}}}"]
            return [*out, f"{pad}}}"]
        _, name, bound, body = s
        rows = self.block(body, inner)
        if kind == "for":
            return [f"{pad}for {name} in 0..{x(bound)} {{", *rows, f"{pad}}}"]
        if kind == "each":
            return [f"{pad}for {name} in {bound[1]} {{", *rows, f"{pad}}}"]
        if kind == "while":
            return [f"{pad}let mut {name} = {x(bound)};", f"{pad}while {name} > 0 {{",
                    f"{inner}{name} -= 1;", *rows, f"{pad}}}"]
        return [f"{pad}let mut {name} = 0;", f"{pad}loop {{", f"{inner}{name} += 1;",
                f"{inner}if {name} > {x(bound)} {{", f"{inner}    break;", f"{inner}}}", *rows, f"{pad}}}"]

    def fn(self, f, pad=""):
        """The declaration of a function, its `#[subroutine]` on a line of its own."""
        params = f.params
        if f.kind in ("method", "trait", "genstruct"):
            head, params = ["self"], params[1:]
        elif f.kind == "generic":
            head = ["_t: Q"]
        else:
            head = []
        for n, default in params:
            kind = self.TYPES["hof"] if n == "p" and f.kind == "hof" else "Number"
            head.append(f"{n}: {kind}" + (f" = {self.expr(default)}" if default else ""))
        generic = "<Q>" if f.kind == "generic" else ""
        out = [f"{pad}#[subroutine]"] if f.sub else []
        return [*out, f"{pad}fn {f.name}{generic}({', '.join(head)}) -> Number {{",
                *self.block(f.body, pad + "    "), f"{pad}}}"]

    def functions(self, fns, pad=""):
        return [line for f in fns for line in self.fn(f, pad)]
