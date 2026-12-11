# Qualification: Phase II E4, hoisting without rescans

_2026-12-04, branch `p2/hoist`, against phase2/main 980ea1c. Second part
of package E item 4 of [docs/design/phase2.md](../design/phase2.md); the
first is [phase2-E4-speed.md](phase2-E4-speed.md)._

## What changed

Hoisting makes at most eight moves in a block. Before each one it
searched the whole block again, and every move rewrote every statement
of its range. The pass was linear, but each move cost a full pass over
the block. Three changes, none of which changes what is hoisted:

* **A move rewrites only what holds its expression.** `replace` rebuilt
  every node it visited and compared the new arguments with the old ones.
  A memo, kept per move, of which nodes hold the target (searched by the
  same rules: no literal setting, no lambda body) lets it return
  every other node as it is. Nodes are rebuilt where they were rebuilt
  before, in the same order, so the program's expressions are numbered
  as before.
* **Statements are scanned once.** Each statement's effects and
  occurrences are kept while its block is hoisted. After a move, only the
  new assignment and the statements the move changed are scanned again.
* **A range's effects are not merged.** Whether a range of statements
  holds a wait or call, a world action or a write of a variable is
  read from prefix counts and each variable's write positions. Before,
  the effects of the whole range were merged for every candidate, and
  a candidate's range can span most of a long rule.

## Timings

`overrust stats --goal size`, release build, this machine: no simulated
profile is run, so hoisting is what differs. Base: the compiler of
980ea1c. The rules are `out = out + distance_between(host_player(),
vector(i % 200, 2, 3)) * k`, alone or inside a `for` loop of ten.

| Rule | Statements | Base ms | Now ms |
|---|---|---|---|
| one rule | 2,000 | 18 | 15 |
| | 32,000 | 227 | 167 |
| in a loop | 2,000 | 33 | 23 |
| | 32,000 | 232 | 207 |

The 8,000-statement inputs are within noise (62 and 65, 62 and 54).
Timing hoisting alone on the 32,000-statement rule, with timers that were
removed afterwards, gave about 100 ms before and about 30 ms after.

On the 379 test and corpus inputs that compile, hoisting is 1 to 2 ms of a
compile. It is not what makes a compile slow. The simulated profile is:
the `balanced` goal runs one before hoisting a move out of a loop that
costs elements, and `--no-opt=hoist` skips it. Over those inputs,
compiling with `--no-opt=hoist` takes 3.5 s instead of 14.0 s (75%). The
simulator belongs to Session 2, and this has been passed on. The static
analysis measured 1.8% and 4.3% of compile time in two runs. Each figure
is the difference of two sums of noisy timings, so the 3% target can be
neither confirmed nor ruled out from them.

## Checks

| Check | Result |
|---|---|
| compare.py (default, goal-speed, verbose-syntax, portable: 427 inputs each; decompile 108; four OverPy corpus modes, 121 programs) | output, findings and exit codes identical |
| simulate.py (simulate 427, simulate corpus 121, cost 427) | identical |
| The six long rules above, compiled with goals balanced, size and speed | identical |
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite (f1cc0d9) | 87 suites, 915 tests, all ok |

Two new unit tests cover the new code:

* Every range's prefix-count answers match merging its effects.
* `replace` keeps a node without the target as it is, adds no node for
  it, and rebuilds one with it.

The last commit, 874d2d2, only moves a doc comment. fmt and clippy were
run on it again.

Evidence: C:\OverRust-durable\qual\e4-hoist-2026-12-04 (SHA256SUMS,
inputs, `share.txt` for the profile and analysis shares).

## Review

A rust-reviewer agent checked each point for equivalence and found
nothing blocking. It checked:

* the realignment of the kept scans after a move's two inserts;
* that a statement reported unchanged keeps the same scan;
* that every expression slot and nested body reports a change;
* that the memo marks exactly the nodes the old code rebuilt, so
  expressions are numbered as before;
* the bounds of the prefix counts.

It noted the misplaced doc comment (fixed) and that only the comparison
runs check end-to-end identity.
