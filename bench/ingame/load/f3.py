"""F3: the server load of `Call Subroutine`, for outline's `balanced` rate (size study §8).

WITHDRAWN after review (2026-12-12), except F3-AA. `P:call_subroutine` already measured
+0.5 [-0.3, +1.2] at 640 calls a tick (docs/qualification/v0.9.0.md:471). That bounds the price
at about 0.03 load per 1,000 calls a second. These doses (64 to 256 a tick) would expect
0.24-0.48 at most, below the harness's limit of 1.5, so they cannot answer the question.
F3-AA (A and B identical) is kept as a sitting's null control. The other pastes are no longer
committed; this script can still write them.

    python bench/ingame/load/f3.py            write the pastes next to this file
    python bench/ingame/load/f3.py --list     sizes and expected A levels

This builds on load harness v2 (verify/load: gen.py, harness.py and experiments.py, read and imported
here, never edited), with the same blocks (A B B A A B B A of 20 s), sampling, guard and HUD
lines. One paste per experiment:

* F3-seq8-N:  A: an 8-action sequence written in the loop.
              B: `Call Subroutine(f3s8)`, whose subroutine holds the same 8 actions.
              N calls a tick, for N = 64 and 128 (two doses, to see if the price is linear).
* F3-seq2-N:  the same with a 2-action sequence, N = 256: is the price per call or per action?
* F3-AA:      A and B both the 8 actions inline. A null control: its interval should include 0.
              It gives this sitting's false-positive check for the paste kind.
* P:value is the positive control. Run verify/load/calibration/P-value.ow, unchanged, in the same
  sitting. If its B-A leaves its earlier interval (+12.6), this sitting's prices are specific to
  its server.

What B-A means. A runs the actions inline, B runs the same actions behind one call. B-A is the price
of N calls a tick: the `Call Subroutine` action itself, plus entering and leaving a subroutine.
Divided by N x 62.5, it is the load per call a second, in the units of the prices file.

The sizes keep the A level below about 60 (P:action: about 0.6 load per 1,000 actions a second).
At N = 128 the expected difference is about 4 if a call costs 0.5 per 1,000 a second, the first
guess. That is above the harness's detection limit of about 1.5.
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
LOAD = HERE.parents[2] / "verify" / "load"
sys.path.insert(0, str(LOAD))

import harness  # noqa: E402
from experiments import Exp, Part, loop_rule  # noqa: E402
from gen import DEFAULT_NOISE, RULE_BUDGET, TARGET_TIMES_NOISE, rule_count  # noqa: E402
from harness import Options, plan, program, seconds  # noqa: E402
from wtext import subroutine  # noqa: E402

# Eight cheap, distinct actions, typical of a moved sequence: variable writes with a value or two.
SEQ8 = ["Global.f0 = Global.a;", "Global.f1 = Global.b + 1;", "Global.f2 = Global.f0 * 2;",
        "Global.f3 = Global.a - Global.b;", "Global.f4 = Global.f1;", "Global.f5 = Global.zero + Global.a;",
        "Global.f6 = Global.f2;", "Global.f7 = Global.f3 + Global.f4;"]
SEQ2 = SEQ8[:2]
VARS = [f"f{k}" for k in range(8)]
SUBS = ["f3s8", "f3s2"]


def _calls(id_: str, seq: list[str], sub: str):
    def build(c, reps: int) -> Part:
        rules = [loop_rule(f"{id_} A", c.a, seq, reps), loop_rule(f"{id_} B", c.b, [f"Call Subroutine({sub});"], reps),
                 subroutine(sub, seq)]
        return Part(rules=rules, vars=list(VARS))
    return build


def _aa(id_: str, seq: list[str]):
    def build(c, reps: int) -> Part:
        return Part(rules=[loop_rule(f"{id_} A", c.a, seq, reps), loop_rule(f"{id_} B", c.b, seq, reps)],
                    vars=list(VARS))
    return build


def experiments() -> list[Exp]:
    out = []
    for n in (64, 128):
        out.append(Exp(f"F3-seq8-{n}", "f3", f"A: 8 actions inline   B: Call Subroutine of the same 8   ({n}/tick)",
                       _calls(f"F3-seq8-{n}", SEQ8, "f3s8"), lo=n, hi=n))
    out.append(Exp("F3-seq2-256", "f3", "A: 2 actions inline   B: Call Subroutine of the same 2   (256/tick)",
                   _calls("F3-seq2-256", SEQ2, "f3s2"), lo=256, hi=256))
    out.append(Exp("F3-AA", "f3", "A and B: the same 8 actions inline (null control, 128/tick)",
                   _aa("F3-AA", SEQ8), lo=128, hi=128))
    return out


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--list", action="store_true")
    ap.add_argument("--block", type=int, default=20)
    args = ap.parse_args(argv)
    for s in SUBS:
        if s not in harness.SUBROUTINES:
            harness.SUBROUTINES.append(s)
    opts = Options(session="f3", block=args.block, target=TARGET_TIMES_NOISE * DEFAULT_NOISE, cap=180.0,
                   inspector=False, prices={})
    for e in experiments():
        planned = plan([e], opts)
        text = program(planned, opts)
        n = rule_count(text)
        if n > RULE_BUDGET:
            print(f"{e.id}: {n} rules, over the budget", file=sys.stderr)
            return 1
        if args.list:
            print(f"{e.id:14} {n:3} rules  {seconds(planned, opts) / 60:.1f} min  {e.what}")
            continue
        out = HERE / f"{e.id}.ow"
        out.write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {out.name}: {n} rules")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
