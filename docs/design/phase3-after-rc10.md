# Phase III after 1.0.0-rc.10: reassessment

_2027-01-01, after rc.10's public files were verified. The owner's priorities
for what is left: resource efficiency, fresh competitive evidence, comparisons
of actual server load, and readiness for a stable 1.0. The plan itself is
[phase3.md](phase3.md). Nothing below has started unless it says so._

## Where the milestones stand

| Milestone | Done | Left |
|---|---|---|
| M0 Open the door | fast CI, editor latency, first-hour fixes, the two possible defects | extension in the Marketplace; design partners; the first-hour test with newcomers. All need the owner's accounts or contacts |
| M1 Baseline and size study | done; its 1.5 us target was retired by the owner | none |
| M2 First libraries | `entity`, `ui`, the library design, the flagship's source | the flagship published and played as a whole (no record of either found); partners' feedback; one migrated project |
| M3 Fit and size | the size goal, the default goal's rewrites | a partner's mode measured |
| M4 Wave B | clock, stage, scoreboard, streaks, modifiers, groups, moving zones, tutorial | the tutorial timed by three newcomers; `spawn` when a mode needs it; stable std after two outside modes |
| M5 Proof release | the released baseline | fresh programs, load in the game, the proof page |

Most of what is left is evidence and people, not compiler features.

## 1. Resource efficiency

Work in this order; each is measured first and changed only for a cause that
was found.

| Id | Question | Known | Done when |
|---|---|---|---|
| R10-1 | Why are repetitive programs slower at `--goal size`? | 2,000 statements 372 to 620 ms, 8,000 statements 2.7 to 3.8 s. Cycles on one program: rc.9 1,629 M, `b90d4691` 1,856 M, `aea1a70b` 3,379 M, rc.10 3,062 M | the cause is named; fixed with identical output and without the memory coming back, or recorded as the price of the memory fix with numbers |
| R10-2 | Why does one of 48 programs take 18% longer at default and speed? | not from `aea1a70b`; at size +1.2%. The program is licensed: only the runner's counts may be read | the commit is found by bisecting with the runner; then as R10-1 |
| R10-3 | Where do the 13 to 26 more global variables over 48 programs come from? | rc.9 2,277 / 2,262 / 2,266, rc.10 2,290 / 2,288 / 2,287 (default, speed, size) | the cause is named, and whether any program comes nearer to 128 |
| R10-4 | Which work figures still rest on the old order of rules? | listed in the [erratum](../qualification/errata-rule-order-work.md) | measured again, or marked as history |

No hunt for small percentages of compile time, and no new dependencies, as the
owner decided before.

## 2. Fresh competitive evidence

What exists was measured on programs OverRust was developed on, against saved
outputs of versions that are no longer the newest. At the size goal OverRust is
3.8% smaller than OverPy in all, but larger in 26 of 65 programs, with the
typical program level. Fresh programs may show no difference; that would be
reported.

1. A rehearsal on the development programs with the newest versions: elements,
   variables, subroutines, compile time, memory, simulated work.
2. The registered new set (HO-3), the only source of an independent claim. If
   it finds fewer than 20 programs from 10 owners, it supports none.

Session 2 runs both, under its registered criteria.

## 3. Actual server load

No complete output of any compiler was ever compared in the game. Simulated
work is not server load and is never called that. A pilot compares OverRust
with itself first (is the method good enough?), then with OverPy on one mode
written for the purpose. It also shows whether simulated work predicts load at
all. If it does not, resource work must be judged in the game.

## 4. Stable 1.0

A proposal for the owner. 1.0 is ready when:

| Condition | State |
|---|---|
| No known fault that compiles to a wrong program without a message | one left: a group of players that the source calls `Player` is taken for one player |
| A whole mode compiled by the release candidate is played in the game | open for every release so far |
| The cases of the rule order that programs rest on are read | open: a subroutine a player rule starts (13 of 48 programs) |
| A new audit of malformed input, resource use and packages | the last is from 2026-11-30, before Phase III |
| A written promise of what 1.0 keeps stable | open; std's new parts stay outside it until two outside modes use them |
| People outside have used it | no issue has been filed by anyone; the downloads include our own checks, so they show little |
| The extension can be installed from a marketplace | waits for the owner's accounts |

The competitive evidence is for the proof page. 1.0 need not wait for it, as
long as 1.0 claims nothing that rests on it.

## Order

1. R10-1 to R10-3: no approval needed, small builds.
2. The rehearsal of section 2, beside it: needs approval to download the tools.
3. The modes and pastes for the load pilot, then one sitting that also plays the
   flagship and reads the open case of the rule order.
4. HO-3: needs the owner's start.
5. The audit and the stability promise, then a last release candidate.
