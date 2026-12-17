# M3-a adversarial cases: subroutine inlining and outlining

`cases.py` writes small Workshop modes whose behaviour is visible (rules append to `Global.log`). They stress
the control flow that moving actions into or out of a subroutine can change: Abort, Abort If, Loop If, Skip If
(inside a callee and over a call), If left open in a callee, While with Break and Continue, For, bounded
recursion, Start Rule beside Call Subroutine, Event Player in a callee reached from a player rule and a global
rule, call depth 3 with waits, Wait Abort When False in a conditioned rule, and repeated sequences (outlining
candidates) holding each of those. `scaling()` adds rules sharing one sequence (25 to 1000) and many single-caller
subroutines (16 to 128, the limit).

    python -I run.py --overrust BIN --out DIR [--goals default,size,no-opt] [--scaling] [--seconds 10]

Each build is compared with the original text in every world (`compare --scenario all,bots`); compile time,
elements, rules, actions, subroutines, and work per second over the stated window are recorded. No game
behaviour is assumed: only the simulator judges, the same compiler on both sides.

Baseline (phase3/dev 244206a9, 2026-12-17): 27 cases, every build behaves as the original. A planted change
(`Abort If` condition flipped) is caught. Compile time stays under 0.06 s up to 1000 rules (size: 25,000 to
4,023 elements). At 127 subroutines the size goal outlines one more (128); at 128 it adds none.
