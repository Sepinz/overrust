"""Appends the load sampler to any Workshop program (Phase 3 of v0.9).

    python verify/load/wrap.py PROGRAM.ow -o OUT.ow --label A

The output is the program unchanged plus one rule that waits `--warmup`
seconds, then samples `Server Load Average` every 2 s for `--blocks`
blocks of `--block` seconds (the first 4 s of each block dropped, as in
the harness) and shows the block means at the top of the screen:

    load v2 build A | 31.2 30.8 32.0 | 31.5 30.9 31.1 | block 6 of 6

The rule keeps its state in one global array, olh_s, in a slot the program
does not use (so a program with one free slot can be measured), and uses
no subroutine. It has no A/B gating: wrap build A (without a
pass) and build B (with it) separately and paste them alternately, A B B
A A B B A (at least 8 pastes, 4 pairs), with the same bots and the same
map, then give the lines in that order to `decode.py --wrap`. It reports
a t-interval on the pairs' own spread (df = pairs - 1).

`--tag U3` puts a series name before the line, so several series can be
transcribed into one file (const-tables/build.py splits them), and
`--bots N` makes N dummy bots before the warm-up (`--bot-team teams`:
Team 1 and Team 2 in turn; `ffa`: All Teams); the line then ends with
the player count. ``--peaks`` adds a rule that reads Server Load Peak every`nquarter second and shows the highest in the blocks and in the warm-up`n(``peak 41.0 start 88.5``), for bursts the block means smooth away.

Each paste runs on a new server, so the noise between pastes includes
server-to-server variation, much larger than the noise within one paste
of the harness: expect inconclusive results unless the saving is large.
Real programs are never committed (licences).
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from wtext import GLOBAL, cstr, one_decimal, rule  # noqa: E402

PREFIX = "olh_"
SLOTS = 128
# The sampler keeps all its state in one global array, so that a program
# with a single free slot can still be measured: its indices.
K, J, SUM, CNT, ID, PK, PS, PT, MEANS = range(9)



def default_name(slot: int) -> str:
    """The game's name of a global slot that the variables block does not
    name: A..Z, then AA..AZ, BA..BZ, CA..CZ, DA..DX."""
    if slot < 26:
        return chr(65 + slot)
    first, second = divmod(slot - 26, 26)
    return chr(65 + first) + chr(65 + second)


def variables_block(text: str) -> re.Match | None:
    """The program's list, however its braces are placed: OverRust and the
    game write `{` on a line of its own, OverPy writes `variables {`."""
    m = re.search(r"^[ \t]*variables\s*\{[ \t]*\r?\n([^{}]*?)^[ \t]*\}", text, re.MULTILINE)
    if m is None and re.search(r"^[ \t]*variables\s*\{", text, re.MULTILINE):
        raise ValueError("the program's variables list has a form this script does not read")
    return m


def declared_globals(block: str) -> dict[int, str]:
    out: dict[int, str] = {}
    section = None
    for line in block.splitlines():
        s = line.strip()
        if s.endswith(":") and s[:-1] in ("global", "player"):
            section = s[:-1]
            continue
        m = re.match(r"(\d+)\s*:\s*(\w+)", s)
        if m and section == "global":
            out[int(m.group(1))] = m.group(2)
    return out


def referenced_globals(text: str) -> set[str]:
    names = set(re.findall(r"Global\.([A-Za-z_]\w*)", text))
    names |= set(re.findall(r"Global Variable(?: At Index)?\(\s*([A-Za-z_]\w*)", text))
    return names



def free_slots(text: str, count: int) -> list[tuple[int, str]]:
    """`count` (slot, name) pairs that nothing in `text` uses: olh_s, then
    olh_s1, olh_s2..."""
    m = variables_block(text)
    declared = declared_globals(m.group(1)) if m else {}
    used = referenced_globals(text) | set(declared.values())
    out = []
    for slot in range(SLOTS):
        if slot in declared or default_name(slot) in used:
            continue
        name = PREFIX + "s" + (str(len(out)) if out else "")
        if name in used:
            raise ValueError(f"the program already uses {name}")
        out.append((slot, name))
        if len(out) == count:
            return out
    raise ValueError(f"the program leaves fewer than {count} global variables free")

def with_variables(text: str, slots: list[tuple[int, str]]) -> str:
    lines = "".join(f"\t\t{slot}: {name}\n" for slot, name in slots)
    m = variables_block(text)
    if m is None:
        block = "variables\n{\n\tglobal:\n" + lines + "}\n\n"
        first = (re.search(r"^[ \t]*subroutines\s*\{", text, re.MULTILINE)
                 or re.search(r"^[ \t]*(?:disabled\s+)?rule\s*\(", text, re.MULTILINE))
        at = first.start() if first else len(text)
        return text[:at] + block + text[at:]
    rows = m.group(1).splitlines(keepends=True)
    headers = [r.strip() for r in rows]
    if "global:" not in headers:
        body = "\tglobal:\n" + lines + m.group(1)
    else:
        # After the last declaration of the global section.
        at = headers.index("global:") + 1
        while at < len(rows) and re.match(r"\d+\s*:", headers[at]):
            at += 1
        body = "".join(rows[:at]) + lines + "".join(rows[at:])
    return text[:m.start(1)] + body + text[m.end(1):]


BOT_TEAMS = ("teams", "ffa")


def bot_actions(bots: int, bot_team: str) -> list[str]:
    """Dummy bots made before the warm-up, the same in A and B: alternately
    in Team 1 and Team 2, or all in All Teams for a free-for-all mode.
    Only once the host has spawned, as in the harness: a bot made in the first
    pass can hold the host's slot, and is gone when the host joins."""
    if bot_team not in BOT_TEAMS:
        raise ValueError(f"bot team is one of {', '.join(BOT_TEAMS)}")
    out = ["Wait Until(Has Spawned(Host Player), 99999);", "Wait(2, Ignore Condition);"] if bots else []
    for i in range(bots):
        team = "All Teams" if bot_team == "ffa" else f"Team {1 + i % 2}"
        out.append(f"Create Dummy Bot(Hero(Zenyatta), {team}, -1, Nearest Walkable Position(Vector(0, 0, 0)), "
                   "Vector(0, 0, 1));")
    return out



def at(i: int | str) -> str:
    return f"Global.{PREFIX}s[{i}]"


def peak_rule() -> str:
    """Server Load Peak every quarter second from the start: the highest in
    the warm-up (the start-up, where the game closes servers on single-tick
    bursts) and the highest after it. The sampler sets PT when its warm-up
    ends. The same in A and B."""
    actions = [
        "Wait(0.250, Ignore Condition);",
        f"If({at(PT)} == 0);",
        f"{at(PS)} = Max({at(PS)}, Server Load Peak);",
        "Else;",
        f"{at(PK)} = Max({at(PK)}, Server Load Peak);",
        "End;",
        "Loop;",
    ]
    return rule("OverRust load peaks (verify/load/wrap.py)", GLOBAL, [], actions)


def sampler(label: str, blocks: int, block: int, warmup: int, drop: int = 2, tag: str = "", bots: int = 0,
            bot_team: str = "teams", peaks: bool = False) -> str:
    def v(j: int) -> str:
        if j >= blocks:
            return cstr("")
        # When the line is drawn, blocks 0..K have their means.
        return f"If-Then-Else({at(K)} >= {j}, {one_decimal(at(MEANS + j))}, {cstr('-')})"

    first = cstr("| {0} {1} {2}", v(0), v(1), v(2))
    second = cstr("| {0} {1} {2}", v(3), v(4), v(5))
    if bots:
        status = cstr("| block {0} of {1}, players {2}", f"{at(K)} + 1", str(blocks), "Number Of Players(All Teams)")
    else:
        status = cstr("| block {0} of {1}", f"{at(K)} + 1", str(blocks))
    if peaks:
        status = cstr("{0}, peak {1} start {2}", status, one_decimal(at(PK)), one_decimal(at(PS)))
    line = cstr("{0} {1} {2}", cstr(f"{tag + ' ' if tag else ''}load v2 build {label}"), first, cstr("{0} {1}", second, status))
    actions = [
        f"Global.{PREFIX}s = Array(0, 0, 0, 0, -1, 0, 0, 0);", *bot_actions(bots, bot_team),
        f"Wait({warmup}, Ignore Condition);",
        *([f"{at(PT)} = 1;"] if peaks else []),
        f"While({at(K)} < {blocks});",
        f"{at(SUM)} = 0;", f"{at(CNT)} = 0;", f"{at(J)} = 0;",
        f"While({at(J)} < {block // 2});",
        "Wait(2, Ignore Condition);",
        f"If({at(J)} >= {drop});",
        f"{at(SUM)} += Server Load Average;", f"{at(CNT)} += 1;",
        "End;",
        f"{at(J)} += 1;",
        "End;",
        f"{at(f'{MEANS} + {at(K)}')} = {at(SUM)} / {at(CNT)};",
        f"If({at(ID)} != -1);", f"Destroy HUD Text({at(ID)});", "End;",
        f"Create HUD Text(All Players(All Teams), Null, Null, {line}, Top, 99, Color(White), Color(White), "
        "Color(Yellow), None, Default Visibility);",
        f"{at(ID)} = Last Text ID;",
        f"{at(K)} += 1;",
        "End;",
    ]
    return rule("OverRust load sampler (verify/load/wrap.py)", GLOBAL, [], actions)


def wrap(text: str, label: str, blocks: int = 6, block: int = 20, warmup: int = 30, tag: str = "", bots: int = 0,
         bot_team: str = "teams", peaks: bool = False) -> str:
    if blocks > 6:
        raise ValueError("the line shows at most 6 blocks")
    text = text.replace("\r\n", "\n")
    out = with_variables(text, free_slots(text, 1))
    out = out.rstrip("\n") + "\n\n" + sampler(label, blocks, block, warmup, tag=tag, bots=bots, bot_team=bot_team,
                                                peaks=peaks)
    return out + ("\n" + peak_rule() if peaks else "")


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("program")
    ap.add_argument("-o", "--output", required=True)
    ap.add_argument("--label", default="A", help="shown on screen: A (without the pass) or B (with it)")
    ap.add_argument("--blocks", type=int, default=6)
    ap.add_argument("--block", type=int, default=20)
    ap.add_argument("--warmup", type=int, default=30, help="seconds before the first block")
    ap.add_argument("--tag", default="", help="shown before the line, to tell series apart (letters and digits)")
    ap.add_argument("--bots", type=int, default=0, help="dummy bots made before the warm-up")
    ap.add_argument("--bot-team", default="teams", choices=BOT_TEAMS)
    ap.add_argument("--peaks", action="store_true", help="also show the highest Server Load Peak in the warm-up and after")
    args = ap.parse_args(argv)
    text = Path(args.program).read_text(encoding="utf-8")
    try:
        out = wrap(text, args.label, args.blocks, args.block, args.warmup, args.tag, args.bots, args.bot_team, args.peaks)
    except ValueError as e:
        sys.exit(f"wrap.py: {e}")
    Path(args.output).write_text(out, encoding="utf-8", newline="\n")
    print(f"wrote {args.output}: {args.blocks} blocks of {args.block} s after {args.warmup} s")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
