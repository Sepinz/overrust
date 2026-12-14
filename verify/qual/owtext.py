"""Reading Workshop text, and what can be said of it without running it."""

import os
import re
from collections import namedtuple

Rule = namedtuple("Rule", "title event conditions actions disabled")
Text = namedtuple("Text", "globals players subs rules")

ENTRY = re.compile(r"^\s*(\d+): (\w+)$")
TITLE = re.compile(r'^(disabled )?rule\("(.*)"\)$')
STRING = re.compile(r'"(?:[^"\\]|\\.)*"')


def parse(ow):
    """Parse what the compiler prints: it writes one item a line, so this reads lines.
    The bodies of rules are kept as lines. A text that does not fit raises ValueError."""
    variables = {"global": {}, "player": {}}
    subs, rules = {}, []
    section = scope = None
    rule = None
    for line in ow.splitlines():
        s = line.strip()
        if line in ("variables", "subroutines"):
            section, rule = line, None
        elif m := TITLE.match(line):
            rule = Rule(m.group(2), [], [], [], bool(m.group(1)))
            rules.append(rule)
            section = None
        elif section == "variables" and s in ("global:", "player:"):
            scope = s[:-1]
        elif section and (m := ENTRY.match(line)):
            table = subs if section == "subroutines" else variables[scope]
            table[m.group(2)] = int(m.group(1))
        elif rule is not None:
            if s in ("event", "conditions", "actions") and line.startswith("\t") and line[1:2] != "\t":
                scope = s
            elif s not in ("{", "}", "") or line.startswith("\t\t"):
                if scope in ("event", "conditions", "actions") and s:
                    getattr(rule, scope).append(s)
    if not rules and "rule(" in ow:
        raise ValueError("no rule was read from a text that has some")
    return Text(variables["global"], variables["player"], subs, rules)


def bare(line):
    """A line with its strings blanked, so a variable's name in a text is not taken for the variable."""
    return STRING.sub('""', line)


GLOBAL_READ = re.compile(r"\bGlobal\.(\w+)")
CALL = re.compile(r"^(?:Call Subroutine|Start Rule)\((\w+)")
SET_GLOBAL = re.compile(r"\b(?:Set|Modify|Chase|Stop Chasing|For) Global Variable[^(]*\((\w+)")
ON_PLAYER = [re.compile(r"\bEvent Player\.(\w+)"),
             re.compile(r"\b(?:Set|Modify|Chase|Stop Chasing|For) Player Variable[^(]*\(Event Player, (\w+)")]

REFERENCE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "docs", "reference", "actions.md")


def live_actions(path=REFERENCE):
    """The actions whose arguments the game keeps reading, as docs/reference/actions.md marks them."""
    with open(path, encoding="utf-8") as f:
        names = re.findall(r"^Workshop: (.*)\n\* keeps evaluating", f.read(), re.M)
    if len(names) < 20:
        raise ValueError(f"{path}: only {len(names)} actions marked as evaluating their arguments again")
    return tuple(names)


LIVE = live_actions()


def event(rule):
    return rule.event[0].rstrip(";") if rule.event else ""


def reach(text, roots):
    """The rules `roots` and every subroutine rule they call or start, through others too."""
    by_sub = {r.event[1].rstrip(";"): r for r in text.rules if event(r) == "Subroutine"}
    seen, todo = [], list(roots)
    while todo:
        r = todo.pop()
        if any(r is x for x in seen):
            continue
        seen.append(r)
        for a in r.actions:
            if m := CALL.match(a):
                if m.group(1) in by_sub:
                    todo.append(by_sub[m.group(1)])
    return seen


def on_event_player(line):
    return [n for p in ON_PLAYER for n in p.findall(bare(line))]


def leaver_storage(text, declared):
    """Compiler-made variables that a left rule, or what it runs, keeps on the player who left."""
    left = [r for r in text.rules if event(r) == "Player Left Match"]
    return sorted({(r.title, n) for r in reach(text, left) for a in r.conditions + r.actions
                   for n in on_event_player(a) if n not in declared})


def live_shared(text, declared):
    """Live arguments that read a compiler-made global in code that only player rules run."""
    roots = [r for r in text.rules if event(r) not in ("Subroutine", "Ongoing - Global", "Player Left Match")]
    from_global = reach(text, [r for r in text.rules if event(r) == "Ongoing - Global"])
    found = set()
    for r in reach(text, roots):
        if any(r is g for g in from_global):
            continue
        for a in r.actions:
            if a.split("(")[0] in LIVE:
                found |= {(r.title, n) for n in GLOBAL_READ.findall(bare(a)) if n not in declared}
    return sorted(found)


def global_on_player(text, declared):
    """Compiler-made player variables used by a global rule or what it runs: nobody to hold them."""
    roots = [r for r in text.rules if event(r) == "Ongoing - Global"]
    return sorted({(r.title, n) for r in reach(text, roots) for a in r.conditions + r.actions
                   for n in on_event_player(a) if n not in declared})


def nobody_there(text, declared):
    """`Event Player` in a global rule or what it runs: the game gives 0 there, and the compiler refuses
    it where it sees it (E0407, E0504)."""
    roots = [r for r in text.rules if event(r) == "Ongoing - Global"]
    return sorted({(r.title, "Event Player") for r in reach(text, roots) for a in r.conditions + r.actions
                   if "Event Player" in bare(a) and not on_event_player(a)}
                  | {(r.title, f"Event Player.{n}") for r in reach(text, roots) for a in r.conditions + r.actions
                     for n in on_event_player(a) if n in declared})


def undeclared(text):
    """Variables the rules use and the variables section does not list."""
    names = set()
    for r in text.rules:
        for a in r.conditions + r.actions:
            b = bare(a)
            names |= {("global", n) for n in GLOBAL_READ.findall(b) + SET_GLOBAL.findall(b)
                      if n not in text.globals}
            names |= {("player", n) for n in on_event_player(a) if n not in text.players}
            if m := CALL.match(a):
                if m.group(1) not in text.subs:
                    names.add(("subroutine", m.group(1)))
    return sorted(names)


def over_limits(text):
    """Every limit of 128 the text breaks, by count and by slot number."""
    out = []
    for what, table in (("global variables", text.globals), ("player variables", text.players),
                        ("subroutines", text.subs)):
        top = max(table.values(), default=-1) + 1
        if len(table) > 128 or top > 128:
            out.append(f"{max(len(table), top)} {what}")
        if len(set(table.values())) != len(table):
            out.append(f"two {what} in one slot")
    return out


WORD = re.compile(r"\b[A-Za-z_]\w*\b")


def anonymous(rule, declared, text, subs=()):
    """A rule's text with each compiler-made variable written `?`, its scope kept, and each subroutine
    of `subs` written `?sub`. Names and slot sharing are free to change; scope, order and arithmetic
    are not."""
    made = (set(text.globals) | set(text.players)) - declared

    def blank(m):
        return "?" if m.group() in made else "?sub" if m.group() in subs else m.group()
    return "\n".join(WORD.sub(blank, bare_keep(a)) for a in [*rule.event, *rule.conditions, *rule.actions])


def bare_keep(line):
    """Strings stay readable but cannot match a variable's name."""
    return STRING.sub(lambda m: '"' + re.sub(r"\w", "s", m.group()[1:-1]) + '"', line)
