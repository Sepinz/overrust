#!/usr/bin/env python3
"""Random-program differential test of OverRust's OverPy front end.

  python bench/opy_fuzz.py [--programs N] [--seed S] [--keep]

Generates N random OverPy programs (our own generator: arithmetic,
comparisons, logic, arrays, comprehensions, strings, if/elif/else, while,
for, functions; with and without OverPy's optimiser), compiles each with
OverPy (bench/opy_reference.js) and with OverRust, and runs both outputs in
the simulator (`overrust compare`). A program that one compiler refuses, or
whose outputs end with different variables, is reported with its seed; it
is written to bench/out/opy_fuzz/, and `--reduce FILE` deletes lines from it
while the two outputs still differ.

OverPy refusing a program OverRust compiles is reported but not counted as
a failure (OverPy's optimiser fails on some programs, and it cannot nest
comprehensions), nor is OverPy writing `NaN` into its output. Powers of
negative numbers are left out until in-game check A17 says what the game
gives (OverPy folds them to 0).

The same seed gives the same programs. Requires node, the OverPy package
(bench/setup_competitors.py) and a release build.
"""
from __future__ import annotations

import json
import random
import subprocess
import sys
from pathlib import Path

BENCH = Path(__file__).resolve().parent
sys.path.insert(0, str(BENCH))
import clipping  # noqa: E402
ROOT = BENCH.parent
EXE = ROOT / "target" / "release" / ("overrust.exe" if sys.platform == "win32" else "overrust")
OVERPY = BENCH / "competitors" / "overpy" / "node_modules" / "overpy"
OUT = BENCH / "out" / "opy_fuzz"

NUMS = ["n0", "n1", "n2", "n3"]
ARRS = ["a0", "a1"]
STRS = ["s0"]
LOOPS = ["i0", "i1"]
VECS = ["v0"]
SUBS = ["f0", "f1"]


class Gen:
    def __init__(self, rnd: random.Random):
        self.r = rnd
        self.loops_in_use: list[str] = []
        # Inside a comprehension's element or condition: OverPy cannot nest
        # another one there (`Current Array Element` would be shadowed).
        self.in_comp = 0

    def pick(self, xs):
        return self.r.choice(xs)

    def lit(self) -> str:
        r = self.r.random()
        if r < 0.6:
            return str(self.r.randint(-6, 12))
        if r < 0.85:
            return str(round(self.r.uniform(-5, 5), self.r.choice([1, 2])))
        return self.pick(["0", "1", "100", "0.5", "-1"])

    def num(self, d: int = 0) -> str:
        if d > 3 or self.r.random() < 0.3:
            r = self.r.random()
            if r < 0.45:
                return self.lit()
            if r < 0.8:
                return self.pick(NUMS)
            if r < 0.9 and self.loops_in_use:
                return self.pick(self.loops_in_use)
            return f"len({self.arr(d + 1)})"
        k = self.r.randint(0, 11)
        a = lambda: self.num(d + 1)
        if k <= 3:
            op = self.pick(["+", "-", "*", "/", "%", "+", "-", "*"])
            return f"({a()} {op} {a()})"
        if k == 4:
            return f"{self.pick(['min', 'max'])}({a()}, {a()})"
        if k == 5:
            return f"{self.pick(['abs', 'floor', 'ceil', 'round'])}({a()})"
        if k == 6:
            return f"(-{a()})"
        if k == 7:
            return f"({a()} if {self.cond(d + 1)} else {a()})"
        if k == 8:
            return f"{self.arr(d + 1)}[{self.r.randint(-1, 4)}]"
        if k == 9:
            # Powers of negative numbers are open (check A17): OverPy folds
            # them to 0, the simulator computes them.
            return f"(abs({a()}) ** {self.r.randint(0, 3)})"
        if k == 10:
            return self.pick([f"{self.arr(d + 1)}.index({a()})", f"{self.vec(d + 1)}.{self.pick('xyz')}",
                              f"distance({self.vec(d + 1)}, {self.vec(d + 1)})",
                              f"dotProduct({self.vec(d + 1)}, {self.vec(d + 1)})"])
        return f"(1 if {self.cond(d + 1)} else 0)"

    def cond(self, d: int = 0) -> str:
        if d > 3 or self.r.random() < 0.35:
            op = self.pick(["==", "!=", "<", "<=", ">", ">="])
            return f"{self.num(d + 1)} {op} {self.num(d + 1)}"
        k = self.r.randint(0, 5)
        if k == 0:
            return f"({self.cond(d + 1)} and {self.cond(d + 1)})"
        if k == 1:
            return f"({self.cond(d + 1)} or {self.cond(d + 1)})"
        if k == 2:
            return f"not ({self.cond(d + 1)})"
        if k == 3:
            neg = self.pick(["", "not "])
            return f"{self.num(d + 1)} {neg}in {self.arr(d + 1)}"
        if k == 4 or self.in_comp:
            return self.pick(["true", "false"])
        return f"{self.pick(['any', 'all'])}([e > {self.inner(d + 1)} for e in {self.arr(d + 1)}])"

    def inner(self, d: int) -> str:
        """A number inside a comprehension's element or condition."""
        self.in_comp += 1
        try:
            return self.num(d)
        finally:
            self.in_comp -= 1

    def arr(self, d: int = 0) -> str:
        if d > 3 or self.in_comp or self.r.random() < 0.4:
            if self.r.random() < 0.5:
                return self.pick(ARRS)
            return "[" + ", ".join(self.lit() for _ in range(self.r.randint(0, 4))) + "]"
        k = self.r.randint(0, 4)
        if k == 0:
            return f"sorted({self.arr(d + 1)})"
        if k == 1:
            return f"[e for e in {self.arr(d + 1)} if e {self.pick(['<', '>', '!='])} {self.inner(d + 1)}]"
        if k == 2:
            return f"[e * {self.inner(d + 1)} for e in {self.arr(d + 1)}]"
        if k == 3:
            return f"{self.arr(d + 1)}.slice({self.r.randint(0, 2)}, {self.r.randint(0, 3)})"
        return f"sorted({self.arr(d + 1)}, lambda e: -e)"

    def vec(self, d: int = 0) -> str:
        if d > 3 or self.r.random() < 0.4:
            return self.pick(VECS + ["Vector.UP", "Vector.LEFT", "vect(1, 2, 3)"])
        k = self.r.randint(0, 3)
        if k == 0:
            return f"vect({self.num(d + 1)}, {self.num(d + 1)}, {self.num(d + 1)})"
        if k == 1:
            return f"({self.vec(d + 1)} {self.pick(['+', '-'])} {self.vec(d + 1)})"
        if k == 2:
            return f"({self.vec(d + 1)} * {self.num(d + 1)})"
        return f"crossProduct({self.vec(d + 1)}, {self.vec(d + 1)})"

    def string(self) -> str:
        r = self.r.random()
        if r < 0.5:
            return f'"{{}} and {{}}".format({self.num(1)}, {self.num(1)})'
        if r < 0.8:
            return f'"v: {{0}}".format({self.pick(NUMS + ARRS)})'
        return f'"{self.pick(["a", "Hello", "x y", ""])}"'

    def stmts(self, ind: int, n: int, d: int) -> list[str]:
        out: list[str] = []
        for _ in range(n):
            out += self.stmt(ind, d)
        return out

    def stmt(self, ind: int, d: int) -> list[str]:
        p = "    " * ind
        k = self.r.randint(0, 14)
        if d > 2 and k >= 9:
            k = self.r.randint(0, 8)
        if k <= 3:
            return [f"{p}{self.pick(NUMS)} = {self.num()}"]
        if k == 4:
            return [f"{p}{self.pick(NUMS)} {self.pick(['+=', '-=', '*=', '/=', '%='])} {self.num(1)}"]
        if k == 5:
            return [f"{p}{self.pick(ARRS)} = {self.arr()}"]
        if k == 6:
            a = self.pick(ARRS)
            return [self.pick([f"{p}{a}.append({self.num(1)})", f"{p}{a}[{self.r.randint(0, 3)}] = {self.num(1)}",
                               f"{p}{a}.remove({self.num(1)})", f"{p}{a} += [{self.lit()}]"])]
        if k == 7:
            return [f"{p}{self.pick(STRS)} = {self.string()}"]
        if k == 8:
            r = self.r.random()
            if r < 0.25:
                return [f"{p}wait()"]
            if r < 0.5 and d < 2:
                return [f"{p}{self.pick(SUBS)}()"]
            if r < 0.75:
                return [f"{p}{self.pick(VECS)} = {self.vec()}"]
            return [f"{p}{self.pick(NUMS)} = {self.num()}"]
        if k in (9, 10):
            out = [f"{p}if {self.cond()}:"] + self.stmts(ind + 1, self.r.randint(1, 3), d + 1)
            for _ in range(self.r.randint(0, 2)):
                out += [f"{p}elif {self.cond()}:"] + self.stmts(ind + 1, self.r.randint(1, 2), d + 1)
            if self.r.random() < 0.5:
                out += [f"{p}else:"] + self.stmts(ind + 1, self.r.randint(1, 2), d + 1)
            return out
        free = [v for v in LOOPS if v not in self.loops_in_use]
        if not free:
            return [f"{p}{self.pick(NUMS)} = {self.num()}"]
        v = free[0]
        self.loops_in_use.append(v)
        if k in (11, 12):
            lo, hi = self.r.randint(-2, 2), self.r.randint(0, 5)
            step = self.pick(["", "", ", 2", ", -1"])
            if step == ", -1":
                lo, hi = hi, lo
            out = [f"{p}for {v} in range({lo}, {hi}{step}):"] + self.stmts(ind + 1, self.r.randint(1, 3), d + 1)
        else:
            out = [f"{p}{v} = 0", f"{p}while {v} < {self.r.randint(0, 4)}:"]
            out += self.stmts(ind + 1, self.r.randint(1, 2), d + 1)
            out += [f"{p}    {v} += 1"]
            if self.r.random() < 0.3:
                out[-1:-1] = [f"{p}    if {self.cond(2)}:", f"{p}        break"]
        self.loops_in_use.remove(v)
        return out

    def program(self, optimise: bool) -> str:
        head = "" if optimise else "#!disableOptimizations\n"
        decl = "".join(f"globalvar {v}\n" for v in NUMS + ARRS + STRS + LOOPS + VECS)
        decl += "".join(f"subroutine {f}\n" for f in SUBS)
        init = ['rule "init":'] + [f"    {v} = {self.lit()}" for v in NUMS]
        init += [f"    {a} = [{', '.join(self.lit() for _ in range(self.r.randint(0, 4)))}]" for a in ARRS]
        init += [f'    {STRS[0]} = ""']
        init += [f"    {VECS[0]} = vect(0, 1, 2)"]
        body = self.stmts(1, self.r.randint(4, 10), 0)
        subs = []
        for f in SUBS:
            # A subroutine body calls no subroutine (depth 2 makes none).
            subs += ["", f"def {f}():"] + self.stmts(1, self.r.randint(1, 4), 2)
        return head + decl + "\n".join(init + body + subs) + "\n"


def run(args, timeout=600):
    return subprocess.run(args, capture_output=True, text=True, encoding="utf-8",
                          errors="replace", timeout=timeout)


def differs(text: str) -> bool:
    """Both compile `text`, and their outputs end differently."""
    d = OUT / "reduce"
    d.mkdir(parents=True, exist_ok=True)
    f = d / "r.opy"
    f.write_text(text, encoding="utf-8", newline="\n")
    ref = run(["node", str(BENCH / "opy_reference.js"), str(OVERPY), str(d / "w1"), str(f)])
    rec = next((json.loads(l) for l in ref.stdout.splitlines() if l.startswith("{")), {})
    if not rec.get("ok"):
        return False
    if run([str(EXE), "compile", str(f), "-q", "-o", str(d / "r.w3.ow")]).returncode != 0:
        return False
    c = run([str(EXE), "compare", rec["out"], str(d / "r.w3.ow"), "--seconds", "3",
             "--scenario", "duel"])
    return c.returncode != 0


def reduce(path: Path) -> str:
    """Deletes lines (a block with its body, then single lines) while the
    outputs still differ; prints and returns the smallest program."""
    lines = path.read_text(encoding="utf-8").splitlines()
    assert differs("\n".join(lines) + "\n"), "the program does not differ"
    changed = True
    while changed:
        changed = False
        i = 0
        while i < len(lines):
            ind = len(lines[i]) - len(lines[i].lstrip())
            j = i + 1
            while j < len(lines) and len(lines[j]) - len(lines[j].lstrip()) > ind:
                j += 1
            for lo, hi in ((i, j), (i, i + 1)):
                cand = lines[:lo] + lines[hi:]
                if hi > lo and differs("\n".join(cand) + "\n"):
                    lines = cand
                    changed = True
                    break
            else:
                i += 1
    out = "\n".join(lines) + "\n"
    print(out)
    return out


def main() -> int:
    argv = sys.argv[1:]
    if "--reduce" in argv:
        reduce(Path(argv[argv.index("--reduce") + 1]))
        return 0
    n = int(argv[argv.index("--programs") + 1]) if "--programs" in argv else 200
    seed = int(argv[argv.index("--seed") + 1]) if "--seed" in argv else 1
    OUT.mkdir(parents=True, exist_ok=True)
    files = []
    for i in range(n):
        g = Gen(random.Random(seed * 100003 + i))
        f = OUT / f"p{i}.opy"
        f.write_text(g.program(optimise=i % 2 == 0), encoding="utf-8", newline="\n")
        files.append(f)
    recs = {}
    for k in range(0, n, 100):  # in batches: a command line has a length limit
        batch = files[k:k + 100]
        ref = run(["node", str(BENCH / "opy_reference.js"), str(OVERPY), str(OUT / f"w1_{k}"),
                   *map(str, batch)], timeout=3600)
        for line in ref.stdout.splitlines():
            if line.startswith("{"):
                r = json.loads(line)
                recs[Path(r["file"]).name] = r
    counts: dict[str, int] = {}
    bad = []
    for i, f in enumerate(files):
        r = recs.get(f.name, {"ok": False, "error": "OverPy did not run"})
        w3 = OUT / f"p{i}.w3.ow"
        ours = run([str(EXE), "compile", str(f), "-q", "-o", str(w3), "--color", "never"])
        if not r.get("ok") and ours.returncode != 0:
            status = "both refuse"
        elif not r.get("ok"):
            status = "only OverPy refuses"
            bad.append((i, status, r.get("error", "")))
        elif ours.returncode != 0:
            status = "ONLY OVERRUST REFUSES"
            err = next((l for l in ours.stderr.splitlines() if l.startswith("error")), ours.stderr[:200])
            bad.append((i, status, err))
        elif run([str(EXE), "check", r["out"], "-q"]).returncode != 0:
            # OverPy's own output is not Workshop text (it writes `NaN`
            # where its constant folding produced one): nothing to compare.
            status = "OverPy writes invalid text"
        else:
            c = run([str(EXE), "compare", r["out"], str(w3), "--seconds", "3", "--scenario", "duel"])
            try:
                verdict = clipping.compare_verdict(c.returncode, c.stdout)
            except clipping.OldBuild:
                raise clipping.refuse_old(str(EXE)) from None
            if verdict == "clipped":
                # Only the ticks before a simulator cap's cut were compared.
                status = "clipped"
            elif verdict == "same":
                status = "same"
            else:
                status = "DIFFERENT"
                bad.append((i, status, c.stdout.strip().splitlines()[-1][:300] if c.stdout.strip()
                            else c.stderr[:300]))
        counts[status] = counts.get(status, 0) + 1
    for i, status, why in bad:
        print(f"p{i}.opy (seed {seed}, {'optimised' if i % 2 == 0 else 'not optimised'}): {status}: {why}")
    print(f"\n{n} programs, seed {seed}: " + ", ".join(f"{v} {k}" for k, v in sorted(counts.items())))
    (OUT / "result.json").write_text(json.dumps({"seed": seed, "counts": counts,
                                                 "bad": bad}, indent=1), encoding="utf-8")
    return 1 if any(s in ("ONLY OVERRUST REFUSES", "DIFFERENT") for _, s, _ in bad) else 0


if __name__ == "__main__":
    sys.exit(main())
