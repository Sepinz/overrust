"""Small diagnostic pastes for the load harness (verify/load/).

The harness pastes of 2026-12-01 were closed by the game ("The server
closed due to excessive Workshop script load"), one at start and two
after about 20 minutes, at readouts far below any expected limit. Each
probe here isolates one factor, so a closure (or its absence) says which
one matters:

  rules      N always-present rules (start-up and per-tick rule count)
  load       a per-tick loop of K actions (a steady load level)
  spike      a burst of K actions once every P seconds (transient peaks)
  churn      HUD texts or bots destroyed and created again every P seconds
             (resources that might accumulate)
  walkable   K Nearest Walkable Position calls every P seconds (the
             construct whose loop closed the server on 2026-12-01)

Every probe shows, in the left column (small text, nothing at the top of
the screen), the seconds since the host spawned, the load now, its peak
and average, and the highest peak and average seen so far. The last
screenshot before a closure therefore says when and at what load it
happened.

Usage:
  python verify/load/probe.py rules 600 [--cond gate|gate+sum|sum] [--event global|player] -o p.ow
  python verify/load/probe.py load 400 -o p.ow
  python verify/load/probe.py spike 4000 --period 20 -o p.ow
  python verify/load/probe.py churn hud --period 2 -o p.ow
  python verify/load/probe.py churn bots --period 20 -o p.ow
  python verify/load/probe.py walkable 1 --period 1 -o p.ow
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from wtext import GLOBAL, cstr, each_player, one_decimal, rule, settings, sum_of, variables  # noqa: E402

SUM = "(" + sum_of("Total Time Elapsed", 11) + ") < 0;"
CONDITIONS = {
    "gate": ["Global.gate == 1;"],
    "gate+sum": ["Global.gate == 1;", SUM],
    "sum": [SUM],
}
VARS = ["gate", "t0", "mp", "ma", "i", "j", "ids", "bots"]


def hud(text: str, sort: int) -> str:
    """A small left-column text, its string re-evaluated (probes only: the
    harness never re-evaluates its texts)."""
    return (f"Create HUD Text(All Players(All Teams), Null, Null, {text}, Left, {sort}, Color(White), "
            "Color(White), Color(White), String, Default Visibility);")


def monitor(title: str) -> list[str]:
    """The probe's own rules: start time, the readout and running maxima."""
    elapsed = "Round To Integer(Total Time Elapsed - Global.t0, Down)"
    now = cstr("load {0}  peak {1}  avg {2}", one_decimal("Server Load"), one_decimal("Server Load Peak"),
               one_decimal("Server Load Average"))
    most = cstr("highest peak {0}  highest avg {1}", one_decimal("Global.mp"), one_decimal("Global.ma"))
    start = rule("probe: start", GLOBAL, [], [
        "Global.gate = 0;", "Global.ids = Empty Array;", "Global.bots = Empty Array;",
        "Wait Until(Has Spawned(Host Player), 99999);",
        "Global.t0 = Total Time Elapsed;",
        hud(cstr(title), 0),
        hud(cstr("{0} s since spawn", elapsed), 1),
        hud(now, 2),
        hud(most, 3),
    ])
    track = rule("probe: maxima", GLOBAL, [], [
        "Wait(0.25, Ignore Condition);",
        "Global.mp = Max(Global.mp, Server Load Peak);",
        "Global.ma = Max(Global.ma, Server Load Average);",
        "Loop;",
    ])
    return [start, track]


def paste(title: str, body: list[str]) -> str:
    return "\n".join([settings(f"OverRust load probe: {title}. Stand still; read the left column."),
                      variables(VARS, []), *monitor(title), *body])


def rules_probe(n: int, cond: str, event: str) -> tuple[str, list[str]]:
    ev = GLOBAL if event == "global" else each_player()
    body = [rule(f"probe rule {k}", ev, CONDITIONS[cond], []) for k in range(n)]
    return f"rules {n} {cond} {event}", body


def busy(k: int) -> list[str]:
    """`k` cheap actions in a loop (each one a Set Global Variable)."""
    return [f"For Global Variable(i, 0, {k}, 1);", "Global.j = Global.i;", "End;"]


def load_probe(k: int) -> tuple[str, list[str]]:
    body = [rule("probe: load", GLOBAL, [], [
        "Wait Until(Global.t0 > 0, 99999);", *busy(k), "Wait(0.016, Ignore Condition);", "Loop;"])]
    return f"load {k} actions a tick", body


def spike_probe(k: int, period: float) -> tuple[str, list[str]]:
    body = [rule("probe: spike", GLOBAL, [], [
        "Wait Until(Global.t0 > 0, 99999);", f"Wait({period:g}, Ignore Condition);", *busy(k), "Loop;"])]
    return f"spike {k} actions every {period:g} s", body


def walkable_probe(k: int, period: float) -> tuple[str, list[str]]:
    body = [rule("probe: walkable", GLOBAL, [], [
        # Loop restarts the action list: the start delay is a condition on
        # the time, so it delays only the first pass.
        "Wait Until(Global.t0 > 0 && Total Time Elapsed > Global.t0 + 10, 99999);",
        f"For Global Variable(i, 0, {k}, 1);",
        "Global.j = Nearest Walkable Position(Position Of(Host Player) + Vector(0, 3, 0));", "End;",
        f"Wait({period:g}, Ignore Condition);", "Loop;"])]
    return f"walkable {k} every {period:g} s from 10 s", body


def churn_probe(what: str, period: float) -> tuple[str, list[str]]:
    if what == "hud":
        actions = ["For Global Variable(i, 0, 20, 1);",
                   "Destroy HUD Text(Global.ids[Global.i]);",
                   f"Create HUD Text(All Players(All Teams), Null, Null, {cstr('churn {0}', 'Global.i')}, Right, "
                   "Global.i, Color(White), Color(White), Color(White), None, Default Visibility);",
                   "Global.ids[Global.i] = Last Text ID;", "End;"]
    else:
        actions = ["Destroy All Dummy Bots;", "Wait(0.5, Ignore Condition);",
                   "For Global Variable(i, 0, 4, 1);",
                   "Create Dummy Bot(Hero(Ana), Team 2, Global.i, Nearest Walkable Position(Position Of(Host Player)"
                   " + Vector(Global.i * 2 - 4, 0, 5)), Vector(0, 0, 1));",
                   "End;"]
    body = [rule("probe: churn", GLOBAL, [], [
        "Wait Until(Global.t0 > 0, 99999);", f"Wait({period:g}, Ignore Condition);", *actions, "Loop;"])]
    return f"churn {what} every {period:g} s", body


def build(args: argparse.Namespace) -> str:
    if args.kind == "rules":
        title, body = rules_probe(int(args.size), args.cond, args.event)
    elif args.kind == "load":
        title, body = load_probe(int(args.size))
    elif args.kind == "walkable":
        title, body = walkable_probe(int(args.size), args.period)
    elif args.kind == "spike":
        title, body = spike_probe(int(args.size), args.period)
    else:
        title, body = churn_probe(args.size, args.period)
    return paste(title, body)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("kind", choices=("rules", "load", "spike", "churn", "walkable"))
    ap.add_argument("size", help="a count (rules, load, spike, walkable) or hud / bots (churn)")
    ap.add_argument("--cond", choices=tuple(CONDITIONS), default="gate")
    ap.add_argument("--event", choices=("global", "player"), default="global")
    ap.add_argument("--period", type=float, default=20.0)
    ap.add_argument("-o", "--output", required=True)
    args = ap.parse_args(argv)
    if args.kind == "churn" and args.size not in ("hud", "bots"):
        ap.error("churn takes hud or bots")
    if args.kind != "churn" and not args.size.isdigit():
        ap.error(f"{args.kind} takes a whole number")
    Path(args.output).write_text(build(args), encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
