# Qualification: Phase II B6, const-tables under `--goal size`

_2026-12-10, branch `p2/ct-size-default`, from phase2/main `d2dd90d`._

**Status: prepared, not merged. Enabled only if the criteria in section 4
are met.** The branch makes `const-tables` a default under `--goal size`
and adds a cap on global variables for every goal. It is not to be merged,
tagged or released until the in-game load results justify it and the user
approves. Until then `const-tables` stays `--experimental` under every
goal, as in [phase2-B6.md](phase2-B6.md).

## 1. Evidence

The sweep of phase2/main `d2dd90d` (234 programs: 137 committed `.ovr`
and 92 corpus `*.m.ovr` plus 5 added since), each program under each goal,
with and without `--experimental const-tables`. Evidence, scripts and raw
data: `C:\OverRust-durable\evidence\ct-promo-d2dd90d-2026-12-10\REPORT.md`
(not in the repo; the bench corpus is test-only).

* 191 programs compile under every goal; 43 are error-case files that
  fail the same way with and without the flag.
* No program's exit code differs between the flag being off and on.

| | size | balanced | speed |
|---|---|---|---|
| tables made (programs) | 33 | 33 | 32 |
| elements smaller / equal / larger | 33 / 158 / 0 | 33 / 158 / 0 | 32 / 159 / 0 |
| elements saved | 922 | 922 | 968 |
| output changed where no table is made | 0 | 0 | 0 |
| declared global variables | +75 in 31 programs (one -1) | +75 in 31 (one -1) | +86 in 30 |
| programs brought to >= 124 globals by the flag | 3 (65 and 81: 119 to 126; 31: 123 to 124) | same 3 | same 3 |
| steady simulated work (on-change-strict, 3 scenarios) | -0.001% to -0.003% | same | same |
| programs with more work per second (10 s) | 20 / 13 / 13 (skirmish/full/brawl) | same | same |
| busiest tick higher (program-scenarios) | 81, at most +1.47% | 81 | 82 |
| compile time where a table is made: median (max) | x1.17 (x1.86) | x1.52 (x1.91) | x1.70 (x1.89) |
| compile time where none is made: median (max) | x1.01 (x1.12) | x1.01 (x1.08) | x1.01 (x1.09) |
| compile time, all 191 programs | 3.7 s to 4.1 s (x1.11) | 5.7 s to 6.9 s (x1.22) | 6.2 s to 7.8 s (x1.24) |
| peak memory (0, 29, 65.m.ovr) | +3% to +6% | +4% to +8% | +5% to +8% |

The "more work" rows are a one-time setup cost (the table's initialising
action, its values and one condition check): measured over 60 s instead of
10 s the per-second rise falls about sixfold, and every rise in the busiest
tick is in the first tick. Server load cannot be priced yet (the load2
refit is rejected by its own chi2 test, phase2-load2-refit.md); the real
reading is the in-game A/B of section 4.

Hoisting and nesting temporaries (`_hoistN`, `_nestN`) took 0 to 9 global
variables in the 191 programs without the flag (0: 80 programs, 1: 33, 2:
17, 3: 11, 4: 23, 5: 4, 6: 3, 7: 5, 8: 14, 9: 1).

## 2. Why size only

* **The same saving under every goal.** 922 elements in 33 programs under
  size and balanced, 968 in 32 under speed. The goal does not change what a
  table saves, so the goal that asks for fewest elements has the case for
  it and the others have no more.
* **The compile cost differs.** Where a table is made the passes run
  twice (with and without it, and the smaller is kept). Compile time rises
  by a median of x1.17 under size, but x1.52 under balanced and x1.70 under
  speed, which also profile the program again.
* **No measured runtime gain.** Simulated steady work moves by -0.001% to
  -0.003% under every goal, and the first tick costs more. Balanced and
  speed would pay x1.5 to x1.7 compile time and the same global variables
  for nothing they measure.
* **The Phase II rule**: a feature that costs compile time stays opt-in.
  Under balanced and speed it stays `--experimental const-tables`. Under
  size the cost is the smallest and the goal asks for what the table gives.

## 3. The variable cap (every goal, with or without the flag)

A table is kept only if the finished program declares at most **112** of
the 128 global variables, counting the compiler's own temporaries
(`_hoistN`, `_nestN`, `_tableN`) after hoisting and nesting. A program
that already declares more than 112 without a table gets none. The
constant is `TABLE_GLOBALS_CAP`, judged in `keep_tables` on the programs as
finished.

* Hoisting and nesting temporaries took at most 9 globals across the 191
  programs that compile (distribution in section 1).
* 16 free covers those 9 and leaves room for the user's later additions
  and other allocations, so that a later edit does not meet the variable
  limit because a table took a slot.
* The sweep had corpus 65 and 81 go from 119 to 126 globals with the flag
  (seven tables took two programs to 126 of 128); under the cap they make no table.

`share` (the pass that picks tables, before hoisting) used a reserve of 8
free globals, which is what hoisting may take. It now stops trying once the
program declares 112 before the next table. That is only a hint: no pass
removes a declared variable, so a program that declares 112 already cannot
finish under the cap with one more. The decision is `keep_tables`.

Tests: the cap at 112 exactly (a table that takes a finished program to
112 is kept, one more global and it is not), a program at about 100
globals still gets its table under every goal, a program already over the
cap gets none, and the near-limit test (`tests/const_tables.rs`).

## 4. In-game decision criteria

Session 2's sitting, branch `p2s/ct-load`, units U1, U3, U5, U8 and U10
for the size goal. Each unit is an A/B over 4 interleaved pairs (A: the
plain program, B: with tables) with a 95% t-interval on B minus A.
delta = 1% of the unit's A load.

* **Neutral demonstrated**: the whole interval lies within [-delta, +delta].
* **No rise demonstrated**: the upper bound is at most +delta but the lower
  bound is below -delta (a possible saving).
* **Rise**: the lower bound is above 0. This blocks promotion.
* **Inconclusive**: the upper bound is above +delta and the lower bound is
  at most 0. The unit gets one rerun of 4 more pairs (pooled, 7 degrees of
  freedom). If it is still inconclusive, it counts as NOT demonstrated.
* **Startup**: the warm-up peak of B must not exceed A's by more than the
  spread of A's own warm-up peaks. Any server closure or overload with B
  fails the unit.

Promotion requires every size unit to be neutral or no-rise, none a rise,
no closures, and the user's approval. If any unit stays inconclusive,
`const-tables` stays experimental under size as well. No promotion is
forced.

## 5. What the branch changes

* `--goal size`: tables on unless `--no-opt=const-tables` (also in
  `--no-opt=help`). `--no-opt` with no list turns every pass off.
  `--goal size --experimental const-tables` is allowed and simply on.
* Balanced, speed and numeric goals: tables only with
  `--experimental const-tables`. Their output is byte-identical to
  `d2dd90d` (golden tests and the FNV pins pass unchanged).
* The W0502 fallback (a compile over the element limit re-optimised for
  size) does not turn tables on: the decision is taken on the goal the
  user chose. With the flag given it uses them.
* Tests: `tests/const_tables.rs` (goal size makes a table by default and
  `--no-opt=const-tables` restores the plain output, pinned to the
  `d2dd90d` hashes; the W0502 fallback with and without the flag; the cap)
  and `keep_tables` unit tests in `src/lib.rs`.

## 6. Re-measurement on the branch

The sweep scripts of section 1 (flag off against `--experimental
const-tables`, under each goal; "off" under size is `--no-opt=const-tables`)
were run with the branch build (`59196a6`) on the same 234 programs.
Output and scripts: `C:\OverRust-durable\wip\ct-promo\ctsize\` (not in the
repo; `cap_effect.txt`, `identical.txt`, `report.txt`, `report2.txt`).

| | size | balanced | speed |
|---|---|---|---|
| programs with a table | 30 | 30 | 29 |
| tables made | 63 | 63 | 62 |
| elements saved | 788 | 788 | 834 |
| most globals declared, programs with a table | 98 | 98 | 95 |
| programs the cap stopped | 3 | 3 | 3 |
| elements the cap gave up | 134 | 134 | 134 |
| compile time where a table is made: median (max) | x1.18 (x1.75) | x1.38 (x1.88) | x1.61 (x1.92) |
| compile time where none is made: median (max) | x1.01 (x1.12) | x1.01 (x1.22) | x1.01 (x1.22) |

(The compile times were taken on a machine shared with other builds; the
ratios are as noisy as that makes them, with the same ordering as
section 1: size cheapest.)

* **The programs stopped** are corpus 65 and 81 (seven tables each, 119 to
  126 globals, 49 elements more without them) and corpus 31 (one table,
  123 to 124 globals: its plain program already declares more than 112).
  The same three under every goal. Nothing else changed: against the
  `d2dd90d` build, every other program's output with the flag is
  byte-identical.
* **Without the flag** the output under balanced and speed is
  byte-identical to `d2dd90d` for all 234 programs, and so is goal size
  with `--no-opt=const-tables`. No program's exit code changed.
* The programs at 128 globals already (corpus 19, 20, 21, 22, 62, 78)
  declare 128 with or without the flag and get no table.
* No program declares more globals with a table than the cap allows (the
  most, 98, are programs that had room).
* Simulated work: the same as section 1 (-0.001% steady, a first-tick setup
  cost; provisional load index -0.000% to -0.003%).

## 7. Status

Prepared, not merged; enabled only if the criteria are met.
