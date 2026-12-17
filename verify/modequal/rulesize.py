"""The size of each rule as the game measures it (Script Diagnostics, "size of largest rule"; the game
refuses 98 KB), estimated from Workshop text in function-call syntax (`compile --verbose-syntax`) with the
coefficients of W0503's model (`crates/overrust-workshop/src/rule_size.rs`, fitted to 22 in-game readings,
provisional). The compiler applies the model to its IR; this reads the text instead, so it is a port, not
the compiler's own figure: a bare name is a value or an enum literal by the value names of
docs/reference/values.md, and an operator token (`==`) counts as a literal."""

import os
import re

from mode import REPO

LIMIT_KB = 98.0
MARGIN = 1.05
COST = {"numbers": 30.3, "values": 16.2, "literals": 23.2, "globals": 37.5, "players": 30.8,
        "references": 34.4, "texts": 13.3, "text_bytes": 1.0, "steps": 9.6}
TOKEN = re.compile(r'"(?:[^"\\]|\\.)*"|-?\d+(?:\.\d+)?(?![\w])|[A-Za-z_][\w\- \'.]*?(?=\s*[(),;]|$)|[(),;]|[^\s(),;"]+')
TITLE = re.compile(r'^(?:disabled )?rule\("(.*)"\)$')


def value_names(path=os.path.join(REPO, "docs", "reference", "values.md")):
    try:
        with open(path, encoding="utf-8") as f:
            return {m.group(1).strip() for m in re.finditer(r"^Workshop: (.+)$", f.read(), re.M)}
    except OSError:
        return set()


VALUES = value_names() | {"True", "False", "Null"}


def tokens(line):
    return [t.strip() for t in TOKEN.findall(line) if t.strip()]


class Shape:
    def __init__(self):
        self.n = dict.fromkeys(COST, 0)

    def kb(self):
        return sum(self.n[k] * COST[k] for k in COST) / 1000.0


def parse_args(toks, i):
    """Arguments of a call whose '(' is at toks[i]: list of token lists, and the index after ')'."""
    args, cur, depth = [], [], 0
    i += 1
    while i < len(toks):
        t = toks[i]
        if t == "(":
            depth += 1
        elif t == ")":
            if depth == 0:
                if cur:
                    args.append(cur)
                return args, i + 1
            depth -= 1
        elif t == "," and depth == 0:
            args.append(cur)
            cur = []
            i += 1
            continue
        cur.append(t)
        i += 1
    if cur:
        args.append(cur)
    return args, i


def expr(s, toks):
    """Count one expression given as tokens."""
    i = 0
    while i < len(toks):
        t = toks[i]
        call = i + 1 < len(toks) and toks[i + 1] == "("
        if t.startswith('"'):
            s.n["texts"] += 1
            s.n["text_bytes"] += len(t) - 2
            i += 1
        elif re.fullmatch(r"-?\d+(?:\.\d+)?", t):
            s.n["numbers"] += 1
            i += 1
        elif call:
            args, i = parse_args(toks, i + 1)
            if t == "Global Variable":
                s.n["globals"] += 1
            elif t == "Player Variable":
                s.n["players"] += 1
                if args:
                    expr(s, args[0])
            else:
                s.n["values"] += 1
                for a in args:
                    expr(s, a)
        elif t in ("(", ")", ",", ";"):
            i += 1
        else:
            s.n["values" if t in VALUES else "literals"] += 1
            i += 1


def statement(s, line):
    """Count one action or condition line."""
    s.n["steps"] += 1
    toks = tokens(line.rstrip(";"))
    if len(toks) < 2 or toks[1] != "(":
        return                      # `End`, `Else`, `Abort`, ...
    name = toks[0]
    args, _ = parse_args(toks, 1)
    ref = None
    if "Global Variable" in name or name in ("Call Subroutine", "Start Rule"):
        ref = 0
    elif "Player Variable" in name:
        ref = 1
    for k, a in enumerate(args):
        if k == ref:
            s.n["references"] += 1
        else:
            expr(s, a)


def estimate(text):
    """[(rule title, estimated KB, shape counts)] for every rule of a verbose-syntax Workshop text."""
    out, rule, section = [], None, None
    for raw in text.splitlines():
        line = raw.strip()
        m = TITLE.match(line)
        if m:
            rule = (m.group(1), Shape())
            out.append(rule)
            section = None
        elif rule is None:
            continue
        elif line in ("event", "conditions", "actions"):
            section = line
        elif line in ("{", "}", "") or line.startswith("//"):
            continue
        elif section in ("conditions", "actions"):
            statement(rule[1], line)
    return [(t, round(s.kb(), 2), dict(s.n)) for t, s in out]
