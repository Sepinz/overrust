# Qualification: Phase II E3, a temporary for an expensive argument

_2026-12-05, branch `p2/arg-temp`, against phase2/main 3064dfb. Package E
item 3 of [docs/design/phase2.md](../design/phase2.md)._

## What is new

An expression function that reads an argument twice (`fn sq(x) { x * x }`)
is inlined with the argument written twice. Under the `balanced` and
`size` goals the hoisting pass already took a temporary for it; under
`--goal speed` it did not. A move's cost was charged at the most entries
of a scenario and its saving credited at the fewest runs of another, so
in a mixed scenario set a twice-read argument never looked worth a `Set`.

* A group of copies that are all evaluated exactly once each time their
  statement is entered (not in a loop or a branch of it, and with the
  same `Abort`/`Break`/`Continue` points before them) is weighed per
  entry, in one scenario at a time: the copies beyond the first are
  saved on every entry that pays for the temporary.
* When any copy is in a branch of an `If-Then-Else`, nothing is weighed
  per entry and the move is priced as before. A branch runs only when it
  is taken, which the profile does not count: combining per-entry credit
  for the straight copies with statement-rate credit for the branch
  copies justified moves that add work (round 1 below).

## Rounds

| Round | Commit | Branch copies | Outcome |
|---|---|---|---|
| 1 | 63d693e | credited at their statement's runs | 6v6 `dev_main` (`16.m.ovr`) hoisted a clamp whose input is always below its range under speed: more work. Evidence in `prev-63d693e/` |
| 2 | 597af67 | credited nothing | sound, but lost base moves: default +85 elements and more work, speed +3906 elements. Evidence in `prev-597af67/` |
| 3 | 9c4677f | the group is priced as before | this note |

## Evidence

C:\OverRust-durable\qual\p2-arg-temp-2026-12-05 (SHA256SUMS). Base:
`bin/overrust-s8h-bd2839c-s1.exe` (phase2/main 3064dfb's compiler); new:
`bin/overrust-p2at-9c4677f-s1.exe`. Work is actions + 0.25 x values per
second in the default scenarios (skirmish, full, brawl), the pass's own
exchange rate.

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 88 suites, 988 tests, all ok |
| `tests/hoist_envelope.rs`: a squared count taken once; a clamp and an `Abort` between copies never add work; behaviour the same | 4 ok; the first three fail without their change (on 3064dfb, without the exits guard, and on 63d693e) |
| Compiled output, four modes, 427 inputs | default 48, goal-speed 89, verbose 48, portable 48 differ |
| OverPy corpus, 121 programs | compile 16/17 differ; migrate identical; decompile identical |
| Changed outputs run in the simulator against the base | 233 changed; 0 behave differently |
| `overrust simulate` outputs that differ | 40; all only in counts of work |
| goal-speed, 89 programs | elements -3180 (none more); work/s -3230, -10155, -5110 |
| default, 48 programs | elements -162; work/s +162, -3, +60 |
| OverPy compile, 16 programs | elements -54; work/s +54, -1, +20 |

The six goal-speed programs with more work in one scenario (+20.1 work/s
in skirmish: `anapaintball` and its copies) stop on the simulator's tick
budget; their work counts only up to the stop and moves with it.

Under `balanced` (the default) the pass trades elements for work at its
stated price of 0.25 element per work/s, as round 1 did: `27.m.ovr`
saves 6 elements for 15 work/s in skirmish (3.75 elements' worth).

## Review

A rust-reviewer agent found nothing critical or high. MEDIUM: `Skip` and
`Skip If` were not among the actions after which a copy may run fewer
times. Not reachable: a rule that jumps by counting actions keeps its
exact layout (`Special::counted_jumps`), and the pass changes nothing in
it (checked: the test program below is compiled the same with and
without the fix). Both are now listed anyway, with a test
(`speed_hoisting_never_adds_work_across_a_skip`). LOW: a statement
missing from the profile was priced as free; it is now not priced (it
cannot happen: every statement is profiled). Neither changes any output,
so the evidence above stands for the reviewed commit.

## Limits

A copy in a branch is still credited at its statement's rate when the
group is priced the old way, which can over-estimate what the branch
saves; that estimate is the base's, unchanged.
