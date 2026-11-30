"""Workshop text helpers for the load harness (verify/load/).

Everything here writes plain Workshop text, the form the game's paste
button reads, in the style OverRust's own output uses.
"""

from __future__ import annotations

NL = "\n"
TAB = "\t"

# Lines that open a block in an action list, and lines that close one.
_OPEN = ("For Global Variable(", "For Player Variable(", "If(", "While(")
_MIDDLE = ("Else;", "Else If(")


def rule(name: str, event: list[str], conditions: list[str], actions: list[str]) -> str:
    """One rule. `event` holds the event lines (`Ongoing - Global;`, or
    `Ongoing - Each Player;` followed by its team and player filters)."""
    out = f'rule("{name}")' + NL + "{" + NL + TAB + "event" + NL + TAB + "{" + NL
    out += "".join(TAB * 2 + e + NL for e in event) + TAB + "}" + NL
    if conditions:
        out += NL + TAB + "conditions" + NL + TAB + "{" + NL
        out += "".join(TAB * 2 + c + NL for c in conditions) + TAB + "}" + NL
    if actions:
        out += NL + TAB + "actions" + NL + TAB + "{" + NL
        depth = 2
        for a in actions:
            if a == "End;" or a.startswith(_MIDDLE):
                depth -= 1
            out += TAB * depth + a + NL
            if a.startswith(_OPEN + _MIDDLE):
                depth += 1
        out += TAB + "}" + NL
    return out + "}" + NL


def subroutine(name: str, actions: list[str]) -> str:
    return rule(f"harness: {name}", ["Subroutine;", f"{name};"], [], actions)


GLOBAL = ["Ongoing - Global;"]


def each_player(team: str = "All", player: str = "All") -> list[str]:
    """Event lines of an `Each Player` rule (`team`: All, Team 1, Team 2;
    `player`: All, a slot, or a hero name)."""
    return ["Ongoing - Each Player;", f"{team};", f"{player};"]


# The map every load session runs on: flat, empty and the same every time.
# Unverified in game: a wrong map setting makes the paste fail visibly.
MAP = "Workshop Expanse"


def settings(description: str) -> str:
    return (
        "settings" + NL + "{" + NL
        + TAB + "main" + NL + TAB + "{" + NL
        + TAB * 2 + f'Description: "{description}"' + NL
        + TAB + "}" + NL
        + TAB + "modes" + NL + TAB + "{" + NL
        + TAB * 2 + "Skirmish" + NL + TAB * 2 + "{" + NL
        + TAB * 3 + "enabled maps" + NL + TAB * 3 + "{" + NL
        + TAB * 4 + MAP + NL
        + TAB * 3 + "}" + NL
        + TAB * 2 + "}" + NL
        + TAB * 2 + "General" + NL + TAB * 2 + "{" + NL
        + TAB * 3 + "Game Mode Start: Immediately" + NL
        + TAB * 2 + "}" + NL
        + TAB + "}" + NL + "}" + NL
    )


def variables(globals_: list[str], subroutines: list[str]) -> str:
    if len(globals_) > 128:
        raise ValueError(f"{len(globals_)} global variables, the game has 128")
    if len(set(globals_)) != len(globals_):
        raise ValueError("a global variable is declared twice")
    out = "variables" + NL + "{" + NL + TAB + "global:" + NL
    out += "".join(f"{TAB * 2}{k}: {n}{NL}" for k, n in enumerate(globals_))
    out += "}" + NL
    if subroutines:
        out += NL + "subroutines" + NL + "{" + NL
        out += "".join(f"{TAB}{k}: {n}{NL}" for k, n in enumerate(subroutines))
        out += "}" + NL
    return out


def cstr(fmt: str, *args: str) -> str:
    """`Custom String` with at most three `{n}` fields (the game's limit)."""
    if len(args) > 3:
        raise ValueError("a Custom String takes at most 3 values; nest them")
    if len(fmt) > 120:
        raise ValueError(f"custom string too long ({len(fmt)}): {fmt}")
    if '"' in fmt:
        raise ValueError("a custom string cannot hold a quote")
    return f'Custom String("{fmt}"' + "".join(", " + a for a in args) + ")"


def one_decimal(value: str) -> str:
    """`value` rounded to one decimal, as a number (shows like `23.4`)."""
    return f"Round To Integer(({value}) * 10, To Nearest) / 10"


def sum_of(term: str, k: int) -> str:
    """`term + term + ... ` (k terms): 2k - 1 values."""
    return " + ".join([term] * k)
