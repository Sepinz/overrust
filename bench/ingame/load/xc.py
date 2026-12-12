"""XC: compare the server load of two compilers' outputs of one program, inside one paste.

    python bench/ingame/load/xc.py --name p05 --a or=OUT_A.ow --b opy=OUT_B.ow [--copies 12] [--tick] -o X.ow

Why inside one paste. Every paste runs on a new server, and between-paste noise includes
server-to-server variation. A whole-program A/B across pastes (verify/load/wrap.py) resolved
about ±0.6 at a load of 20 with 8 pairs, and about ±6 near saturation (const-tables, 2026-12-10).
Load harness v2's within-paste blocks (A B B A A B B A, 20 s each) resolve about 1.5 with
4 pairs. This tool puts both builds in one paste, so the harness's within-paste method applies
to whole compiled programs.

How. Both outputs are Workshop text. For each build:
1. Its `variables` and `subroutines` blocks are read. Every global, player variable and
   subroutine is renamed to a short name unique to the build (x<k>g<i>, x<k>p<i>, x<k>s<i>).
   The settings block is dropped. Rule titles get the build's label.
2. Every rule that is not a subroutine gets one more condition, `Global.gk == <code>`. This is
   the harness's gate, so the build's rules run only during its own blocks. A rule that loops
   with `Loop If Condition Is True` stops when the block ends, and starts again in the next
   block of its kind.
3. `--copies K` writes every gated rule K times. The work is the build's own, run K times a
   tick, because the copies share the build's variables and each does the same computation.
   This multiplies the load to a size the harness can resolve. Both builds get the same K.
4. `--tick` replaces the program's waits of 0.25 s or more by `Wait(0.016, ...)` in both
   builds, so a loop that ran once a second runs every tick. The number of replacements must
   match between the builds, or the tool stops. Only a wait whose first argument is a number
   literal is replaced.

Fairness. The edits are mechanical and identical for every build. The renaming keeps every
output's own expressions and layout (only names change), and gating adds the same condition to
every rule. Before a sitting, check equivalence with `overrust compare` on the un-merged
outputs. Also run `overrust check` on the merged paste, and keep the A level below about 60.

The program must not create entities or bots, or destroy the harness's bots: its rules run
again every block. A program that reads `Event Player` needs Each Player rules, and the harness
host and its bots provide the players.
"""
from __future__ import annotations

import argparse
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

HERE = Path(__file__).resolve().parent
LOAD = HERE.parents[2] / "verify" / "load"
sys.path.insert(0, str(LOAD))

import harness  # noqa: E402
from experiments import Exp, Part  # noqa: E402
from gen import DEFAULT_NOISE, RULE_BUDGET, TARGET_TIMES_NOISE, rule_count  # noqa: E402
from harness import Options, plan, program  # noqa: E402

IDENT = r"[A-Za-z_][A-Za-z0-9_]*"


# ------------------------------------------------------------ reading Workshop text


def strip_comments(t: str) -> str:
    """Drop // comments outside strings."""
    out, i, n, q = [], 0, len(t), False
    while i < n:
        c = t[i]
        if q:
            out.append(c)
            if c == "\\" and i + 1 < n:
                out.append(t[i + 1])
                i += 2
                continue
            if c == '"':
                q = False
        elif c == '"':
            q = True
            out.append(c)
        elif t.startswith("//", i):
            while i < n and t[i] != "\n":
                i += 1
            continue
        else:
            out.append(c)
        i += 1
    return "".join(out)


def block_end(t: str, start: int) -> int:
    """Index just past the `}` matching the `{` at or after `start`, skipping strings."""
    i = t.index("{", start)
    depth, q = 0, False
    while i < len(t):
        c = t[i]
        if q:
            if c == "\\":
                i += 2
                continue
            if c == '"':
                q = False
        elif c == '"':
            q = True
        elif c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    raise ValueError("unbalanced braces")


@dataclass
class Program:
    globals_: dict[str, int] = field(default_factory=dict)   # name -> index
    players: dict[str, int] = field(default_factory=dict)
    subs: dict[str, int] = field(default_factory=dict)
    rules: list[str] = field(default_factory=list)


def _names(body: str) -> dict[str, int]:
    return {m.group(2): int(m.group(1)) for m in re.finditer(rf"(\d+)\s*:\s*({IDENT})", body)}


def read(text: str) -> Program:
    t = strip_comments(text.replace("\r\n", "\n"))
    p = Program()
    i = 0
    while True:
        m = re.compile(r"(?m)^\s*(settings|variables|subroutines|(?:disabled\s+)?rule\s*\()").search(t, i)
        if not m:
            break
        kind = m.group(1)
        end = block_end(t, m.end())
        chunk = t[m.start():end]
        if kind == "variables":
            body = chunk[chunk.index("{") + 1:-1]
            g = re.search(r"global\s*:(.*?)(?=player\s*:|$)", body, re.S)
            pl = re.search(r"player\s*:(.*)$", body, re.S)
            p.globals_ = _names(g.group(1)) if g else {}
            p.players = _names(pl.group(1)) if pl else {}
        elif kind == "subroutines":
            p.subs = _names(chunk[chunk.index("{") + 1:-1])
        elif kind.startswith("rule") or kind.startswith("disabled"):
            if not kind.startswith("disabled"):
                p.rules.append(chunk.strip())
        i = end
    return p


# ------------------------------------------------------------ renaming


def split_args(s: str, start: int) -> tuple[list[tuple[int, int]], int]:
    """Spans of the top-level arguments of the call whose `(` is at s[start]; and the index of
    its `)`."""
    spans, depth, q, a = [], 0, False, start + 1
    i = start
    while i < len(s):
        c = s[i]
        if q:
            if c == "\\":
                i += 2
                continue
            if c == '"':
                q = False
        elif c == '"':
            q = True
        elif c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0:
                spans.append((a, i))
                return spans, i
        elif c == "," and depth == 1:
            spans.append((a, i))
            a = i + 1
        i += 1
    raise ValueError("unbalanced parentheses")


def outside_strings(s: str) -> list[tuple[int, int]]:
    """Spans of s that are not inside a string literal."""
    spans, q, a = [], False, 0
    i = 0
    while i < len(s):
        c = s[i]
        if q:
            if c == "\\":
                i += 2
                continue
            if c == '"':
                q = False
                a = i + 1
        elif c == '"':
            spans.append((a, i))
            q = True
        i += 1
    if not q:
        spans.append((a, len(s)))
    return spans


class Renamer:
    def __init__(self, k: int, p: Program):
        self.g = {n: f"x{k}g{i}" for n, i in p.globals_.items()}
        self.pv = {n: f"x{k}p{i}" for n, i in p.players.items()}
        self.s = {n: f"x{k}s{i}" for n, i in p.subs.items()}
        self.unknown: set[str] = set()

    def _name(self, table: dict[str, str], name: str) -> str:
        if name in table:
            return table[name]
        self.unknown.add(name)
        return name

    def rule(self, r: str) -> str:
        edits: list[tuple[int, int, str]] = []
        for a, b in outside_strings(r):
            seg = r[a:b]
            for m in re.finditer(rf"\bGlobal\.({IDENT})", seg):
                edits.append((a + m.start(1), a + m.end(1), self._name(self.g, m.group(1))))
            for m in re.finditer(rf"(?<![0-9])\.({IDENT})", seg):
                if seg[max(0, m.start() - 6):m.start()] == "Global" or seg[max(0, m.start() - 1):m.end()] == "D.Va":
                    continue
                edits.append((a + m.start(1), a + m.end(1), self._name(self.pv, m.group(1))))
            for m in re.finditer(r"\bGlobal Variable(?: At Index)?(?: [A-Za-z ]+)?\s*\(", seg):
                spans, _ = split_args(r, a + m.end() - 1)
                s0, s1 = spans[0]
                nm = r[s0:s1].strip()
                if re.fullmatch(IDENT, nm):
                    off = r.index(nm, s0)
                    edits.append((off, off + len(nm), self._name(self.g, nm)))
            for m in re.finditer(r"\bPlayer Variable(?: At Index)?(?: [A-Za-z ]+)?\s*\(", seg):
                spans, _ = split_args(r, a + m.end() - 1)
                if len(spans) >= 2:
                    s0, s1 = spans[1]
                    nm = r[s0:s1].strip()
                    if re.fullmatch(IDENT, nm):
                        off = r.index(nm, s0)
                        edits.append((off, off + len(nm), self._name(self.pv, nm)))
            for m in re.finditer(rf"\b(?:Call Subroutine|Start Rule)\s*\(\s*({IDENT})", seg):
                edits.append((a + m.start(1), a + m.end(1), self._name(self.s, m.group(1))))
            for m in re.finditer(rf"\bSubroutine\s*;\s*({IDENT})\s*;", seg):
                edits.append((a + m.start(1), a + m.end(1), self._name(self.s, m.group(1))))
        out, last = [], 0
        for s0, s1, new in sorted(set(edits)):
            if s0 < last:
                continue
            out.append(r[last:s0])
            out.append(new)
            last = s1
        out.append(r[last:])
        done = "".join(out)
        for a, b in outside_strings(done):
            for m in re.finditer(rf"(?<![0-9])\.({IDENT})", done[a:b]):
                if done[a:b][max(0, m.start() - 1):m.end()] == "D.Va":
                    continue
                if not re.fullmatch(r"x\d+[gp]\d+", m.group(1)):
                    raise SystemExit(f"a variable access was not renamed: .{m.group(1)}")
        return done


# ------------------------------------------------------------ gating, copies, ticks

WAIT = re.compile(r"\bWait\s*\(\s*(\d+(?:\.\d+)?)\s*([,)])")


def tick(r: str) -> tuple[str, int]:
    n = 0

    def f(m: re.Match) -> str:
        nonlocal n
        if float(m.group(1)) >= 0.25:
            n += 1
            return f"Wait(0.016{m.group(2)}"
        return m.group(0)

    return WAIT.sub(f, r), n


def is_subroutine(r: str) -> bool:
    ev = re.search(r"event\s*\{(.*?)\}", r, re.S)
    return bool(ev and re.match(r"\s*Subroutine\s*;", ev.group(1)))


def gate(r: str, code: int, title: str) -> str:
    r = re.sub(r'^\s*rule\s*\(\s*"(?:[^"\\]|\\.)*"', f'rule("{title}"', r, count=1)
    if is_subroutine(r):
        return r
    cond = f"\t\tGlobal.gk == {code};\n"
    m = re.search(r"conditions\s*\{", r)
    if m:
        return r[:m.end()] + "\n" + cond + r[m.end():].lstrip("\n")
    ev_end = block_end(r, r.index("event"))
    return r[:ev_end] + "\n\n\tconditions\n\t{\n" + cond + "\t}" + r[ev_end:]


@dataclass
class Build:
    label: str
    rules: list[str]
    globals_: list[str]
    players: list[str]
    subs: list[str]
    waits: int
    once: list[int]


def prepare(k: int, label: str, path: Path, code_of, copies: int, to_tick: bool) -> Build:
    p = read(path.read_text(encoding="utf-8-sig"))
    rn = Renamer(k, p)
    rules, waits, once = [], 0, []
    for idx, r in enumerate(p.rules):
        r = rn.rule(r)
        if to_tick:
            r, n = tick(r)
            waits += n
        if is_subroutine(r):
            rules.append(gate(r, 0, f"{label} sub {idx}"))
            continue
        if re.search(r"\bWhile\s*\(\s*True\s*\)", r):
            raise SystemExit(f"{label} rule {idx}: While(True) would run on outside its blocks; not supported")
        # An unconditional Loop would keep running into the other build's blocks: once the gate
        # exists, Loop If Condition Is True is the same loop, stopped by the gate.
        r = re.sub(r"\bLoop\s*;", "Loop If Condition Is True;", r)
        loops = bool(re.search(r"\bLoop If Condition Is (?:True|False)\b|\bLoop If\s*\(", r))
        # A rule that runs once per block start is written once, not K times: K copies would be a
        # single-tick burst (the game closes on those).
        for c in range(copies if loops else 1):
            rules.append(("GATE", r, f"{label} r{idx}.{c}"))
        if not loops:
            once.append(idx)
    if rn.unknown:
        raise SystemExit(f"{label}: names not declared in the variables/subroutines blocks: {sorted(rn.unknown)}")
    return Build(label, rules, sorted(rn.g.values()), sorted(rn.pv.values()), sorted(rn.s.values()), waits, once)


def merged(name: str, a: Build, b: Build) -> Exp:
    def part_of(build: Build, code: int) -> list[str]:
        return [gate(x[1], code, x[2]) if isinstance(x, tuple) else x for x in build.rules]

    def build(c, reps: int) -> Part:
        return Part(rules=part_of(a, c.a) + part_of(b, c.b), vars=a.globals_ + b.globals_)

    return Exp(f"XC-{name}", "xc", f"A: {a.label}   B: {b.label}   (whole program, gated)", build, lo=1, hi=1)


def add_players_and_subs(text: str, players: list[str], subs: list[str]) -> str:
    """The harness writes only globals and its own subroutines: add the builds' player variables
    and subroutines to its blocks."""
    if players:
        m = re.search(r"variables\s*\{", text)
        end = block_end(text, m.start())
        body = text[m.end():end - 1].rstrip()
        body += "\n\tplayer:\n" + "".join(f"\t\t{i}: {n}\n" for i, n in enumerate(players))
        text = text[:m.end()] + body + "}" + text[end:]
    if subs:
        m = re.search(r"subroutines\s*\{", text)
        end = block_end(text, m.start())
        have = _names(text[m.end():end - 1])
        nxt = max(have.values(), default=-1) + 1
        add = "".join(f"\t{nxt + i}: {n}\n" for i, n in enumerate(subs))
        text = text[:end - 1] + add + text[end - 1:]
    return text


def limits(text: str) -> None:
    m = re.search(r"variables\s*\{", text)
    body = text[m.end():block_end(text, m.start()) - 1]
    g = re.search(r"global\s*:(.*?)(?=player\s*:|$)", body, re.S)
    pl = re.search(r"player\s*:(.*)$", body, re.S)
    m2 = re.search(r"subroutines\s*\{", text)
    subs = _names(text[m2.end():block_end(text, m2.start()) - 1]) if m2 else {}
    for what, n in (("global variables", len(_names(g.group(1))) if g else 0),
                    ("player variables", len(_names(pl.group(1))) if pl else 0), ("subroutines", len(subs))):
        if n > 128:
            raise SystemExit(f"{n} {what} in the merged paste, over 128")


def emit_parts(d: Path, *builds: Build) -> None:
    d.mkdir(parents=True, exist_ok=True)
    for b in builds:
        head = "variables\n{\n\tglobal:\n" + "".join(f"\t\t{i}: {n}\n" for i, n in enumerate(b.globals_))
        if b.players:
            head += "\tplayer:\n" + "".join(f"\t\t{i}: {n}\n" for i, n in enumerate(b.players))
        head += "}\n\n"
        if b.subs:
            head += "subroutines\n{\n" + "".join(f"\t{i}: {n}\n" for i, n in enumerate(b.subs)) + "}\n\n"
        body = [x[1] if isinstance(x, tuple) else x for x in b.rules]
        (d / f"{b.label}.ow").write_text(head + "\n\n".join(body) + "\n", encoding="utf-8", newline="\n")


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--name", required=True)
    ap.add_argument("--a", required=True, help="label=path of build A's output")
    ap.add_argument("--b", required=True, help="label=path of build B's output")
    ap.add_argument("--copies", type=int, default=1)
    ap.add_argument("--tick", action="store_true")
    ap.add_argument("--block", type=int, default=20)
    ap.add_argument("-o", "--output", required=True)
    ap.add_argument("--emit-parts", metavar="DIR",
                    help="also write each build's transformed rules (renamed, copied, ticked, ungated) as a "
                         "standalone program, to `overrust compare` the two and `overrust cost` each for sizing")
    args = ap.parse_args(argv)
    (la, pa), (lb, pb) = (x.split("=", 1) for x in (args.a, args.b))
    a = prepare(1, la, Path(pa), None, args.copies, args.tick)
    b = prepare(2, lb, Path(pb), None, args.copies, args.tick)
    if args.tick and a.waits != b.waits:
        raise SystemExit(f"--tick replaced {a.waits} waits in {la} and {b.waits} in {lb}: not comparable")
    if args.emit_parts:
        emit_parts(Path(args.emit_parts), a, b)
    for s in a.subs + b.subs:
        if s not in harness.SUBROUTINES:
            harness.SUBROUTINES.append(s)
    opts = Options(session="xc", block=args.block, target=TARGET_TIMES_NOISE * DEFAULT_NOISE, cap=180.0,
                   inspector=False, prices={})
    planned = plan([merged(args.name, a, b)], opts)
    text = program(planned, opts)
    text = add_players_and_subs(text, a.players + b.players, [])
    limits(text)
    n = rule_count(text)
    if n > RULE_BUDGET:
        raise SystemExit(f"{n} rules, over the budget of {RULE_BUDGET}: lower --copies")
    Path(args.output).write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.output}: {n} rules; waits ticked {a.waits}/{b.waits}; "
          f"globals {len(a.globals_)}+{len(b.globals_)}, players {len(a.players)}+{len(b.players)}; "
          f"run-once rules written once: {la} {a.once}, {lb} {b.once}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
