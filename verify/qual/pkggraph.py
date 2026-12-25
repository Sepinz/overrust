"""Generated package graphs for `pkggraph`: projects of 2 to 4 packages (a chain app -> tk -> kit, a diamond, one
package two others depend on, a single dependency, packages importing std), each package drawing from globals
with and without initial values, player variables, subroutines, rules, structs, traits, inherent impls and
`impl Trait for X` where X is Number, Vector, a std struct (std::round::Round), its own struct or another package's struct, with methods taking
`self` or `&mut self` whose names may be the mode's own (`get`). The mode calls a seeded subset of its direct
dependencies by name, from none to all; the rest are unused. With `calls` = yes an unused direct dependency also
gives Number a method of its own trait (`{name}u`, adding a seeded K), which a second form of the mode calls by method
syntax (`p = 3.tku();`): it must compile and give 3 + K (mutants M16 and M18 of mutate_src.py refuse it). Where the
mode uses every direct dependency, an extra one, `tu`, is declared for it.

`Graph.files(declared)` is the project with every dependency declared, or with the unused ones taken out of
overrust.toml and their folders deleted (a package an used one depends on stays)."""

import random
from dataclasses import dataclass, field

import cover

SHAPE = ["single", "chain", "diamond", "shared", "std"]
GLOBALS = ["none", "plain", "init", "player"]
CODE = ["none", "sub", "rule", "both"]
TRAIT_FOR = ["none", "number", "vector", "std", "own", "foreign"]
RECEIVER = ["self", "mut"]
NAMES = ["collide", "own"]
INHERENT = ["no", "yes"]
USE = ["none", "some", "all"]
CALLS = ["no", "yes"]       # a second form of the mode calls a method of an unused package's impl for Number

DIMS = [("shape", SHAPE), ("globals", GLOBALS), ("code", CODE), ("trait_for", TRAIT_FOR), ("receiver", RECEIVER),
        ("names", NAMES), ("inherent", INHERENT), ("use", USE),
        ("calls", CALLS)]

# (package, its dependencies); the app's direct dependencies are the packages no other package names first
GRAPHS = {
    "single": ([("tk", [])], ["tk"]),
    "chain": ([("kit", []), ("tk", ["kit"])], ["tk"]),
    "diamond": ([("kit", []), ("ka", ["kit"]), ("kb", ["kit"])], ["ka", "kb"]),
    "shared": ([("kit", []), ("tk", ["kit"])], ["tk", "kit"]),
    "std": ([("kit", []), ("tk", ["kit"])], ["tk", "kit"]),
}


def rows(strength, seed):
    return cover.build(DIMS, strength, seed)


def toml(name, entry, deps):
    return "\n".join(["[package]", f'name = "{name}"', 'version = "0.1.0"', 'overrust = "1.0"', f'entry = "{entry}"',
                      "", "[dependencies]", *(f'{d} = {{ path = "{p}" }}' for d, p in deps)]) + "\n"


def cap(name):
    return name[0].upper() + name[1:]


@dataclass
class Graph:
    row: dict
    packages: dict = field(default_factory=dict)    # name: (lib lines, [deps])
    direct: list = field(default_factory=list)      # the app's dependencies
    used: list = field(default_factory=list)        # those the mode names
    mode: list = field(default_factory=list)
    fixed: dict = None                              # a seeded case: {"with": files, "without": files}
    called: tuple = None                            # (files, global, value): the mode calls an unused impl

    def files(self, declared=True):
        if self.fixed:
            return dict(self.fixed["with" if declared else "without"])
        deps = self.direct if declared else self.used
        keep = set()
        stack = list(deps)
        while stack:
            p = stack.pop()
            if p not in keep:
                keep.add(p)
                stack += self.packages[p][1]
        out = {"main.ovr": "\n".join(self.mode) + "\n", "overrust.toml": toml("app", "main.ovr", [(d, d) for d in deps])}
        for name in sorted(keep):
            lines, below = self.packages[name]
            out[f"{name}/overrust.toml"] = toml(name, "lib.ovr", [(d, f"../{d}") for d in below])
            out[f"{name}/lib.ovr"] = "\n".join(lines) + "\n"
        return out


def package(r, row, name, below, own_name=False):
    """The lines of one package's lib.ovr."""
    P = cap(name)
    out = [f"use {below[0]}::{cap(below[0])}S;"] if row["trait_for"] == "foreign" and below else []
    if row["trait_for"] == "std":
        out.append("use std::round::Round;")       # a std struct the mode itself never names
    g = row["globals"]
    if g == "plain":
        out.append(f"global {name}g: Number;")
    elif g == "init":
        out.append(f"global {name}g: Number = {r.randint(2, 9)};")
    elif g == "player":
        out += [f"global {name}g: Number;", f"player {name}pv: Number = {r.randint(2, 9)};"]
    writes = f"{name}g += 1;" if g != "none" else "let z = 1;"
    if row["code"] in ("sub", "both"):
        out += ["#[subroutine]", f"fn {name}s() {{ wait(0.1); {writes} }}"]
    if row["code"] in ("rule", "both"):
        out += [f'rule "{name} rule" {{ wait(0.3); {writes} }}']
    out.append(f"pub struct {P}S {{ n: Number }}")
    m = "get" if row["names"] == "collide" else f"{name}m"
    mut = row["receiver"] == "mut"
    recv = "&mut self" if mut else "self"
    if row["inherent"] == "yes":
        body = "self.n += 1; return self.n;" if mut else "return self.n * 3;"
        out.append(f"impl {P}S {{ pub fn {m}({recv}) -> Number {{ {body} }} }}")
    t = row["trait_for"]
    if t == "foreign" and not below:
        t = "none"                                  # nothing below to name: only the packages above impl
    if t != "none":
        target = {"number": "Number", "vector": "Vector", "std": "Round", "own": f"{P}S"}.get(t)
        if target is None:
            target = f"{cap(below[0])}S" if below else f"{P}S"
        on_struct = target.endswith("S")
        if target in ("Number", "Vector"):
            recv = "self"                           # `&mut self` on a built-in value is refused (E0544), rightly
        body = ("self.n += 1; return self.n;" if mut else "return self.n + 1;") if on_struct else "return 1;"
        tm = f"{m}t" if row["inherent"] == "yes" else m     # not two methods of one name on one struct
        if t == "foreign" and name == "kb":
            tm += "kb"                              # the diamond's other side impls the same struct
        if own_name and target in ("Number", "Vector", "Round"):
            tm += name      # two packages the mode reaches may not give one built-in type a method of one name
        out += [f"pub trait {P}T {{ fn {tm}({recv}) -> Number; }}",
                f"impl {P}T for {target} {{ fn {tm}({recv}) -> Number {{ {body} }} }}"]
    calls = " + ".join(f"{d}::{d}f(0)" for d in below) or "0"
    if row["shape"] == "std":
        calls += " + std::math::clamp(n, 0, 100)"
    out.append(f"pub fn {name}f(n: Number) -> Number {{ return n + 1 + {calls}; }}")
    return out


def graph(row, seed):
    r = random.Random(f"pkggraph/{seed}/{sorted(row.items())}")
    order, direct = GRAPHS[row["shape"]]
    g = Graph(row, direct=list(direct))
    use = row["use"]
    g.used = [] if use == "none" else list(direct) if use == "all" else \
        sorted(r.sample(direct, max(1, len(direct) - 1)))
    deps = dict(order)
    reach, stack = set(), list(g.used)
    while stack:
        n = stack.pop()
        if n not in reach:
            reach.add(n)
            stack += deps[n]
    # Among the packages the mode reaches, a shared method name on a built-in or std type is the language's own
    # refusal (E0303) on both sides, which judges nothing: only the first reached keeps the shared name. An
    # unused package keeps it, so N10 (an unused package's clash) stays reachable.
    first = next((n for n, _ in order if n in reach), None)
    for name, below in order:
        g.packages[name] = (package(r, row, name, below, own_name=name in reach and name != first), below)
    m = g.mode
    m += ["global o: Number;", "global q: Number;", "struct S { n: Number }",
          "impl S { fn get(self) -> Number { return self.n * 2; } }"]
    calls = " + ".join(f"{d}::{d}f(1)" for d in g.used) or "0"
    m += ['rule "r" {', "    let a = S { n: 3 };", "    o = a.get() + a.n;", f"    q = {calls};", "}"]
    if row.get("calls") == "yes":
        calling(g, r, [n for n, _ in order if n in direct and n not in reach])
    return g


def calling(g, r, unused):
    """Give the first unused direct dependency a trait impl for Number and set `g.called`: the declared project
    whose mode also calls it by method syntax, and the value that call must give. When the mode uses every direct
    dependency, one more is declared for it, `tu`, which nothing names."""
    if not unused:
        g.packages["tu"] = (["pub fn tuf(n: Number) -> Number { return n + 1; }"], [])
        g.direct.append("tu")
        unused = ["tu"]
    name = unused[0]
    k = r.randint(1, 9)
    lines, below = g.packages[name]
    g.packages[name] = (lines + [f"pub trait {cap(name)}U {{ fn {name}u(self) -> Number; }}",
                                 f"impl {cap(name)}U for Number {{ fn {name}u(self) -> Number {{ return self + {k}; }} }}"],
                        below)
    recv = r.choice(["3", "a.n", "(1 + 2)"])
    files = g.files(True)
    mode = g.mode[:-1] + [f"    p = {recv}.{name}u();", "}"]
    files["main.ovr"] = "\n".join(["global p: Number;"] + mode) + "\n"
    g.called = (files, "p", 3 + k)


def from_tree(tree, without, called=None):
    """A seeded case: `tree` is the project as declared; `without` the files it has without the unused packages;
    `called` as `Graph.called`."""
    return Graph({"fixed": True}, fixed={"with": tree, "without": without}, called=called)
