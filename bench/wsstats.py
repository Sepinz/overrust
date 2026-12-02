#!/usr/bin/env python3
"""Independent Workshop-text analyser used to compare every compiler's output.

It parses the Workshop text that any tool emits (OverRust, OverPy, WrightKit,
OSTW) and computes, with the same code for every tool:

* element count (cost model of docs/research/workshop.md section 2.1),
* rules / conditions / actions (enabled and disabled),
* global and player variables declared and referenced, subroutines,
* maximum expression nesting depth and maximum control-flow block depth,
* output size in bytes.

The parser accepts both text dialects in use: C-style infix
(`Global.x += 1`, `a && b`, `c ? a : b`, `x[i]`) and the older function form
(`Modify Global Variable(x, Add, 1)`, `And(a, b)`, `Compare(a, >, b)`,
`Global Variable(x)`, `Player Variable(p, x)`, `Value In Array(a, i)`).
Both are normalised to one tree before counting, so equivalent code costs the
same whichever form a tool prints.

Cost model (per node, before the argument discount):

  rule                         1  (disabled rules, conditions, actions count in full)
  action / generic value       1 + sum(children)
  number literal               2
  Custom String(...)           1 + 1 (text) + 3 argument slots (missing -> Null = 1)
  String(...) (localized)      1 + 2 (text) + 3 argument slots
  Global.x                     2  (value + variable reference)
  P.x                          2 + cost(P)
  x[i], a op b, !a, c ? a : b  1 + children   (Value In Array, Add, And, Not, If-Then-Else)
  a < b as a value             2 + children   (Compare: its operator is an enum argument, like Add in Modify)
  Array(...), Evaluate Once    2 + children
  bare constant / variable name 1  (Event Player, True, Ignore Condition, var name slot)
  All Teams / Team 1 / Team 2  2  (Team value + constant, like Hero(Ana) = 2)
  Workshop Setting Integer/Real children - 3 ; Workshop Setting Combo children - 2

  action:     1 + sum(cost(arg) - 1)        (top-level arguments are discounted by 1)
  condition:  1 + (cost(lhs) - 1) + (cost(rhs) - 1)

Known simplification: the "each pair of hero literals adds 1" rule is not modelled.

Usage:
  python bench/wsstats.py FILE.ow [FILE.ow ...] [--json] [--rules]
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

# --------------------------------------------------------------------- AST


@dataclass(frozen=True)
class Node:
    kind: str  # num, enum, str, gvar, pvar, index, bin, not, ternary, call, const
    name: str = ""
    args: tuple["Node", ...] = ()


def cost(n: Node) -> int:
    k = n.kind
    if k == "num":
        return 2
    if k == "enum":
        return 1
    if k == "const":
        # `All Teams` / `Team 1` / `Team 2` are shorthand for the Team value
        # wrapping a team constant, like Hero(Ana): 2 elements.
        return 2 if n.name in TEAM_CONSTANTS else 1
    if k == "gvar":
        return 2
    if k == "pvar":
        return 2 + cost(n.args[0])
    if k == "str":
        text_cost = 2 if n.name == "String" else 1
        slots = list(n.args) + [Node("const", "Null")] * max(0, 3 - len(n.args))
        return 1 + text_cost + sum(cost(a) for a in slots)
    base = 1 + sum(cost(a) for a in n.args)
    if k == "bin" and n.name in COMPARE_OPS:
        return base + 1  # Compare(a, op, b): the operator is an enum argument
    if k == "call":
        if n.name in ("Array", "Evaluate Once"):
            return base + 1
        if n.name in ("Workshop Setting Integer", "Workshop Setting Real"):
            return base - 3
        if n.name == "Workshop Setting Combo":
            return base - 2
    return base


TEAM_CONSTANTS = {"All Teams", "Team 1", "Team 2"}


def depth(n: Node) -> int:
    return 1 + max((depth(a) for a in n.args), default=0)


def action_cost(args: list[Node]) -> int:
    return 1 + sum(cost(a) - 1 for a in args)


# ----------------------------------------------------------------- lexer

TOKEN_RE = re.compile(
    r"""
    (?P<ws>\s+)
  | (?P<lcomment>//[^\n]*)
  | (?P<bcomment>/\*.*?\*/)
  | (?P<str>"(?:\\.|[^"\\])*")
  | (?P<num>\d+(?:\.\d+)?|\.\d+)
  | (?P<op>min=|max=|\+=|-=|\*=|/=|%=|\^=|==|!=|<=|>=|&&|\|\||[-+*/%^<>=!?:;,()\[\]{}.])
  | (?P<word>[^\W\d][\w'\-]*)
    """,
    re.X | re.S | re.U,
)


@dataclass
class Tok:
    kind: str
    text: str
    pos: int
    space_before: bool


def tokenize(src: str) -> list[Tok]:
    out: list[Tok] = []
    pos = 0
    space = True
    while pos < len(src):
        m = TOKEN_RE.match(src, pos)
        if not m:
            raise SyntaxError(f"bad character {src[pos]!r} at {line_of(src, pos)}")
        kind = m.lastgroup
        if kind in ("ws", "lcomment", "bcomment"):
            space = True
        else:
            out.append(Tok(kind, m.group(), pos, space))
            space = False
        pos = m.end()
    return out


def line_of(src: str, pos: int) -> str:
    return f"line {src.count(chr(10), 0, pos) + 1}"


def unquote(s: str) -> str:
    body = s[1:-1]
    return re.sub(r"\\(.)", lambda m: {"n": "\n", "r": "\r"}.get(m.group(1), m.group(1)), body)


# ---------------------------------------------------------------- parser

ASSIGN_OPS = {"=", "+=", "-=", "*=", "/=", "%=", "^=", "min=", "max="}
MODIFY_OP = {"+=": "Add", "-=": "Subtract", "*=": "Multiply", "/=": "Divide",
             "%=": "Modulo", "^=": "Raise To Power", "min=": "Min", "max=": "Max"}
COMPARE_OPS = {"==", "!=", "<", "<=", ">", ">="}
FUNC_BINOPS = {"Add": "+", "Subtract": "-", "Multiply": "*", "Divide": "/",
               "Modulo": "%", "Raise To Power": "^", "And": "&&", "Or": "||"}
# Values whose single argument is an enum constant that may contain dots,
# colons or digits (Hero(D.Va), Hero(Soldier: 76), Button(Ability 1)).
ENUM_WRAPPERS = {"Hero", "Map", "Game Mode", "Button", "Color", "Team", "Icon String"}
# Blocks that open (and are closed by End).
BLOCK_OPEN = {"If", "While", "For Global Variable", "For Player Variable"}
BLOCK_MID = {"Else If", "Else"}


class Parser:
    def __init__(self, src: str) -> None:
        self.src = src
        self.toks = tokenize(src)
        self.i = 0

    # -- helpers
    def peek(self, off: int = 0) -> Tok | None:
        j = self.i + off
        return self.toks[j] if j < len(self.toks) else None

    def at(self, text: str, off: int = 0) -> bool:
        t = self.peek(off)
        return t is not None and t.text == text and t.kind != "str"

    def next(self) -> Tok:
        t = self.peek()
        if t is None:
            raise SyntaxError("unexpected end of input")
        self.i += 1
        return t

    def expect(self, text: str) -> Tok:
        t = self.next()
        if t.text != text:
            raise SyntaxError(f"expected {text!r}, got {t.text!r} at {line_of(self.src, t.pos)}")
        return t

    def name(self) -> str:
        """A multi-word Workshop name: words joined by spaces, plus `X: Y` forms."""
        t = self.next()
        if t.kind != "word":
            raise SyntaxError(f"expected a name, got {t.text!r} at {line_of(self.src, t.pos)}")
        parts = [t.text]
        while True:
            n = self.peek()
            if n is None:
                break
            if n.kind == "word" and n.space_before:
                parts.append(n.text)
                self.i += 1
            elif n.kind == "num" and n.space_before and parts:
                # "Slot 0", "Team 1", "Ability 1"
                parts.append(n.text)
                self.i += 1
            elif n.text == ":" and not n.space_before and self.peek(1) is not None \
                    and self.peek(1).kind in ("word", "num"):
                parts[-1] += ":"
                self.i += 1
            else:
                break
        return " ".join(parts)

    def raw_until_paren(self) -> str:
        """Raw text of an enum argument up to the matching ')'."""
        start = self.peek().pos
        level = 0
        while True:
            t = self.next()
            if t.text == "(":
                level += 1
            elif t.text == ")":
                if level == 0:
                    self.i -= 1
                    return self.src[start:t.pos].strip()
                level -= 1

    # -- expressions (precedence low -> high: ?:, ||, &&, !, compare, + -, * / %, ^)
    def expr(self) -> Node:
        c = self.or_()
        if self.at("?"):
            self.next()
            a = self.expr()
            self.expect(":")
            b = self.expr()
            return Node("ternary", "If-Then-Else", (c, a, b))
        return c

    def or_(self) -> Node:
        n = self.and_()
        while self.at("||"):
            self.next()
            n = Node("bin", "||", (n, self.and_()))
        return n

    def and_(self) -> Node:
        n = self.not_()
        while self.at("&&"):
            self.next()
            n = Node("bin", "&&", (n, self.not_()))
        return n

    def not_(self) -> Node:
        if self.at("!"):
            self.next()
            return Node("not", "Not", (self.not_(),))
        return self.cmp()

    def cmp(self) -> Node:
        n = self.add()
        while self.peek() is not None and self.peek().text in COMPARE_OPS and self.peek().kind == "op":
            op = self.next().text
            n = Node("bin", op, (n, self.add()))
        return n

    def add(self) -> Node:
        n = self.mul()
        while self.at("+") or self.at("-"):
            op = self.next().text
            n = Node("bin", op, (n, self.mul()))
        return n

    def mul(self) -> Node:
        n = self.pow_()
        while self.at("*") or self.at("/") or self.at("%"):
            op = self.next().text
            n = Node("bin", op, (n, self.pow_()))
        return n

    def pow_(self) -> Node:
        n = self.unary()
        while self.at("^"):
            self.next()
            n = Node("bin", "^", (n, self.unary()))
        return n

    def unary(self) -> Node:
        if self.at("-"):
            self.next()
            if self.peek() is not None and self.peek().kind == "num":
                self.next()
                return self.postfix(Node("num"))
            # No negate value exists; tools emit 0 - x or -1 * x. Count as -1 * x.
            return Node("bin", "*", (Node("num"), self.unary()))
        if self.at("!"):
            self.next()
            return Node("not", "Not", (self.unary(),))
        return self.postfix(self.primary())

    def postfix(self, n: Node) -> Node:
        while True:
            if self.at(".") and self.peek(1) is not None and self.peek(1).kind == "word":
                self.next()
                var = self.next().text
                if n.kind == "const" and n.name == "Global":
                    n = Node("gvar", var)
                else:
                    n = Node("pvar", var, (n,))
            elif self.at("["):
                self.next()
                idx = self.expr()
                self.expect("]")
                n = Node("index", "Value In Array", (n, idx))
            else:
                return n

    def call_args(self) -> list[Node]:
        self.expect("(")
        args: list[Node] = []
        if self.at(")"):
            self.next()
            return args
        while True:
            args.append(self.expr())
            if self.at(","):
                self.next()
                continue
            self.expect(")")
            return args

    def primary(self) -> Node:
        t = self.peek()
        if t is None:
            raise SyntaxError("unexpected end of input in expression")
        if t.kind == "num":
            self.next()
            return Node("num")
        if t.kind == "str":
            self.next()
            return Node("str", "Custom String")  # bare string (rare); treat as custom string
        if t.text == "(":
            self.next()
            n = self.expr()
            self.expect(")")
            return n
        if t.kind != "word":
            raise SyntaxError(f"unexpected {t.text!r} at {line_of(self.src, t.pos)}")
        name = self.name()
        if not self.at("("):
            return Node("const", name)
        if name in ENUM_WRAPPERS:
            self.next()
            raw = self.raw_until_paren()
            self.expect(")")
            return Node("call", name, (Node("enum", raw),))
        if name in ("Custom String", "String"):
            self.expect("(")
            s = self.next()
            if s.kind != "str":
                raise SyntaxError(f"expected string literal at {line_of(self.src, s.pos)}")
            args: list[Node] = []
            while self.at(","):
                self.next()
                args.append(self.expr())
            self.expect(")")
            return Node("str", name, tuple(args))
        if name == "Compare":
            self.expect("(")
            a = self.expr()
            self.expect(",")
            op = self.next().text
            self.expect(",")
            b = self.expr()
            self.expect(")")
            return Node("bin", op, (a, b))
        args = self.call_args()
        return normalise_call(name, args)

    # -- statements
    def statement(self) -> tuple[str, list[Node], bool] | None:
        """Parse one `[disabled] stmt;`. Returns (action name, args, disabled).

        Returns None for a comment string (a bare string literal before a statement).
        """
        disabled = False
        if self.at("disabled"):
            self.next()
            disabled = True
        t = self.peek()
        if t is not None and t.kind == "str" and not disabled:
            nxt = self.peek(1)
            if nxt is None or nxt.text != ";":
                self.next()
                return None
        lhs = self.expr()
        t = self.peek()
        if t is not None and t.kind == "op" and t.text in ASSIGN_OPS:
            op = self.next().text
            rhs = self.expr()
            self.expect(";")
            name, args = assignment(lhs, op, rhs, self.src, t.pos)
            return name, args, disabled
        self.expect(";")
        if lhs.kind == "call":
            return lhs.name, list(lhs.args), disabled
        if lhs.kind == "const":
            return lhs.name, [], disabled
        raise SyntaxError(f"statement is not an action at {line_of(self.src, t.pos if t else 0)}")


def normalise_call(name: str, args: list[Node]) -> Node:
    if name == "Global Variable" and len(args) == 1:
        return Node("gvar", args[0].name)
    if name == "Player Variable" and len(args) == 2:
        return Node("pvar", args[1].name, (args[0],))
    if name == "Value In Array" and len(args) == 2:
        return Node("index", "Value In Array", tuple(args))
    if name == "Compare" and len(args) == 3:
        return Node("bin", args[1].name, (args[0], args[2]))
    if name in FUNC_BINOPS and len(args) == 2:
        return Node("bin", FUNC_BINOPS[name], tuple(args))
    if name == "Not" and len(args) == 1:
        return Node("not", "Not", tuple(args))
    if name == "If-Then-Else" and len(args) == 3:
        return Node("ternary", "If-Then-Else", tuple(args))
    return Node("call", name, tuple(args))


def assignment(lhs: Node, op: str, rhs: Node, src: str, pos: int) -> tuple[str, list[Node]]:
    """Map C-style assignment to the equivalent action and argument list."""
    index = None
    target = lhs
    if target.kind == "index":
        target, index = target.args
    if target.kind == "gvar":
        scope, pre = "Global", []
    elif target.kind == "pvar":
        scope, pre = "Player", [target.args[0]]
    else:
        raise SyntaxError(f"cannot assign to {lhs.kind} at {line_of(src, pos)}")
    var = Node("const", target.name)
    at = " At Index" if index is not None else ""
    idx = [index] if index is not None else []
    if op == "=":
        return f"Set {scope} Variable{at}", pre + [var] + idx + [rhs]
    return f"Modify {scope} Variable{at}", pre + [var] + idx + [Node("const", MODIFY_OP[op]), rhs]


# ---------------------------------------------------------------- program


@dataclass
class RuleStats:
    name: str
    event: str
    disabled: bool
    elements: int = 0
    conditions: int = 0
    actions: int = 0
    disabled_items: int = 0
    disabled_conditions: int = 0
    disabled_actions: int = 0
    expr_depth: int = 0
    block_depth: int = 0


@dataclass
class Stats:
    path: str
    bytes: int
    elements: int = 0
    rules: int = 0
    disabled_rules: int = 0
    conditions: int = 0
    actions: int = 0
    # Every rule, condition and action, disabled ones included: the totals
    # `overrust stats` reports (the game charges disabled items in full).
    all_rules: int = 0
    all_conditions: int = 0
    all_actions: int = 0
    subroutines: int = 0
    global_vars_declared: int = 0
    player_vars_declared: int = 0
    global_vars_used: int = 0
    player_vars_used: int = 0
    max_expr_depth: int = 0
    max_block_depth: int = 0
    rule_list: list[RuleStats] = field(default_factory=list)


GLOBAL_VAR_ACTIONS = ("Global Variable",)
PLAYER_VAR_ACTIONS = ("Player Variable",)


def collect_vars(n: Node, g: set[str], p: set[str]) -> None:
    if n.kind == "gvar":
        g.add(n.name)
    elif n.kind == "pvar":
        p.add(n.name)
    for a in n.args:
        collect_vars(a, g, p)


def action_var_refs(name: str, args: list[Node], g: set[str], p: set[str]) -> None:
    """Bare variable-name slots in Set/Modify/For/Chase/Stop Chasing actions."""
    if "Global Variable" in name and args and args[0].kind == "const":
        g.add(args[0].name)
    elif "Player Variable" in name and len(args) > 1 and args[1].kind == "const":
        p.add(args[1].name)


def skip_block(pr: Parser) -> None:
    pr.expect("{")
    level = 1
    while level:
        t = pr.next()
        if t.kind == "str":
            continue
        if t.text == "{":
            level += 1
        elif t.text == "}":
            level -= 1


def parse_var_block(pr: Parser) -> tuple[int, int, set[str]]:
    """variables { global: 0: a  player: 0: b } -> counts and subroutine-free names."""
    pr.expect("{")
    scope = None
    counts = {"global": 0, "player": 0}
    while not pr.at("}"):
        t = pr.next()
        if t.kind == "word" and pr.at(":") and t.text in counts:
            pr.next()
            scope = t.text
            continue
        if t.kind == "num" and pr.at(":"):
            pr.next()
            pr.next()  # the name
            if scope:
                counts[scope] += 1
    pr.expect("}")
    return counts["global"], counts["player"], set()


def parse_sub_block(pr: Parser) -> int:
    pr.expect("{")
    n = 0
    while not pr.at("}"):
        t = pr.next()
        if t.kind == "num" and pr.at(":"):
            pr.next()
            pr.next()
            n += 1
    pr.expect("}")
    return n


def parse_event(pr: Parser) -> str:
    pr.expect("{")
    start = pr.peek().pos
    level = 1
    while True:
        t = pr.next()
        if t.text == "}":
            level -= 1
            if level == 0:
                return " ".join(pr.src[start:t.pos].split())
        elif t.text == "{":
            level += 1


def parse_rule(pr: Parser, disabled: bool, stats: Stats, g: set[str], p: set[str]) -> RuleStats:
    pr.expect("(")
    name_tok = pr.next()
    pr.expect(")")
    rs = RuleStats(unquote(name_tok.text), "", disabled)
    pr.expect("{")
    elements = 1
    while not pr.at("}"):
        section = pr.next().text
        if section == "event":
            rs.event = parse_event(pr)
            continue
        pr.expect("{")
        level = 0
        while not pr.at("}"):
            if section == "conditions":
                item = parse_condition(pr)
                if item is None:
                    continue
                c, nodes, dis = item
                if dis or disabled:
                    # Disabled items count in full (measured in game).
                    rs.disabled_items += 1
                    rs.disabled_conditions += 1
                    elements += c
                    continue
                rs.conditions += 1
                elements += c
                for n in nodes:
                    rs.expr_depth = max(rs.expr_depth, depth(n))
                    collect_vars(n, g, p)
            elif section == "actions":
                st = pr.statement()
                if st is None:
                    continue
                name, args, dis = st
                if dis or disabled:
                    rs.disabled_items += 1
                    rs.disabled_actions += 1
                    elements += action_cost(args)
                    continue
                rs.actions += 1
                elements += action_cost(args)
                action_var_refs(name, args, g, p)
                for n in args:
                    rs.expr_depth = max(rs.expr_depth, 1 + depth(n))
                    collect_vars(n, g, p)
                if name in BLOCK_OPEN:
                    level += 1
                    rs.block_depth = max(rs.block_depth, level)
                elif name == "End":
                    level = max(0, level - 1)
            else:
                raise SyntaxError(f"unknown rule section {section!r}")
        pr.expect("}")
    pr.expect("}")
    rs.elements = elements
    return rs


def parse_condition(pr: Parser) -> tuple[int, list[Node], bool] | None:
    disabled = False
    if pr.at("disabled"):
        pr.next()
        disabled = True
    t = pr.peek()
    if t is not None and t.kind == "str" and not disabled and not (pr.peek(1) and pr.peek(1).text in COMPARE_OPS):
        pr.next()
        return None
    n = pr.expr()
    pr.expect(";")
    if n.kind == "bin" and n.name in COMPARE_OPS:
        a, b = n.args
        return 1 + (cost(a) - 1) + (cost(b) - 1), [a, b], disabled
    # A bare boolean condition: count as `x == True`.
    return 1 + (cost(n) - 1), [n], disabled


def analyse(text: str, path: str = "<text>") -> Stats:
    pr = Parser(text)
    st = Stats(path=path, bytes=len(text.encode("utf-8")))
    g: set[str] = set()
    p: set[str] = set()
    while pr.peek() is not None:
        t = pr.next()
        if t.text == "settings":
            skip_block(pr)
        elif t.text == "variables":
            st.global_vars_declared, st.player_vars_declared, _ = parse_var_block(pr)
        elif t.text == "subroutines":
            st.subroutines = parse_sub_block(pr)
        elif t.text == "disabled" and pr.at("rule"):
            pr.next()
            st.rule_list.append(parse_rule(pr, True, st, set(), set()))
        elif t.text == "rule":
            st.rule_list.append(parse_rule(pr, False, st, g, p))
        else:
            raise SyntaxError(f"unexpected top-level {t.text!r} at {line_of(text, t.pos)}")
    for r in st.rule_list:
        st.all_rules += 1
        st.all_conditions += r.conditions + r.disabled_conditions
        st.all_actions += r.actions + r.disabled_actions
        if r.disabled:
            st.disabled_rules += 1
            st.elements += r.elements
            continue
        st.rules += 1
        st.elements += r.elements
        st.conditions += r.conditions
        st.actions += r.actions
        st.max_expr_depth = max(st.max_expr_depth, r.expr_depth)
        st.max_block_depth = max(st.max_block_depth, r.block_depth)
    if st.subroutines == 0:
        st.subroutines = sum(1 for r in st.rule_list if r.event.startswith("Subroutine"))
    st.global_vars_used = len(g)
    st.player_vars_used = len(p)
    return st


def analyse_file(path: str | Path) -> Stats:
    text = Path(path).read_text(encoding="utf-8-sig")
    return analyse(text, str(path))


def summary(st: Stats) -> dict:
    d = {k: v for k, v in st.__dict__.items() if k != "rule_list"}
    return d


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("files", nargs="+")
    ap.add_argument("--json", action="store_true", help="print JSON")
    ap.add_argument("--rules", action="store_true", help="include per-rule element counts")
    args = ap.parse_args()
    results = []
    rc = 0
    for f in args.files:
        try:
            st = analyse_file(f)
        except SyntaxError as e:
            print(f"{f}: parse error: {e}", file=sys.stderr)
            rc = 1
            continue
        d = summary(st)
        if args.rules:
            d["rule_list"] = [r.__dict__ for r in st.rule_list]
        results.append(d)
    if args.json:
        print(json.dumps(results, indent=2))
    else:
        for d in results:
            print(d["path"])
            for k, v in d.items():
                if k not in ("path", "rule_list"):
                    print(f"  {k:22} {v}")
            for r in d.get("rule_list", []):
                print(f"    {r['elements']:7}  {r['name']}")
    return rc


if __name__ == "__main__":
    sys.exit(main())
