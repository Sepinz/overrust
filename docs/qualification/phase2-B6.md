# Qualification: Phase II B6, constant tables

_2026-12-09, branch `p2/const-tables`, against phase2/main `8b086f9`.
Package B item 6 of [docs/design/phase2.md](../design/phase2.md)._

## What changed

`--experimental const-tables` (off by default). A constant array written
more than once is set once in a global variable, as the first action of
`OverRust: initialize globals`, and read from that variable wherever it
was written ([optimisation.md](../optimisation.md#const-tables-phase-ii-b6)).

* **What is a table**: a constant `Array(..)` (a `const` array or an array
  literal of constants) that is not inside another one. Expressions are
  hash-consed, so every copy of one array is one node, counted across
  every rule's conditions and actions.
* **When**: one table at a time, the largest pasted size first (at most
  32 tried); each is kept only if the whole program then counts fewer
  elements. Eight global variables stay free for hoisting.
* **Where it is set**: first in the initialisation rule, before the
  user's initialisers (which may read it); the rule is created as the
  first rule when the program has none. The variable is `_tableN`, or
  `_tableN_2` and so on when a user variable has that name.
* **Where it runs**: after the server-load rewrites, before hoisting, so
  hoisting sees the table's reads.

The game assumption is the one every `global x = ...` initialiser
already makes: the initialisation rule runs before every other rule in
the first tick (E9, `s1-init-order`, 2026-12-07). It stays a flag until
`verify/const-tables.ow` (T1 to T7) passes in game; promotion is the
user's decision.

## Saving

Every tracked `.ovr` of the tree, `overrust stats` with and without the
flag (`C:\OverRust-durable\evidence\b6-saving-2026-12-09.tsv`): 99
programs compile; 5 are smaller, none larger, 23 elements saved in all
(at most 8). The five, to reproduce with `overrust stats <file>` and
`overrust stats <file> --experimental const-tables`:

| Program | Elements | With the flag |
|---|---|---|
| `tests/behaviour/eval_order.ovr` | 1674 | 1666 |
| `tests/behaviour/places.ovr` | 911 | 905 |
| `verify/packed.ovr` | 1008 | 1002 |
| `verify/verify.ovr` | 2713 | 2711 |
| `tests/cases/tail_if_caller_local.ovr` | 591 | 590 |

Repeated constant arrays are
rare in this corpus; the new programs show the case the pass is for:
`behaviour/const_tables.ovr` 246 to 234, `verify/const-tables.ovr` 634
to 554. The server cost of reading a variable instead of building the
array is not measured.

## Corpus measurement and the fix (2026-12-10, branch `p2/const-tables-net`)

Every committed `.ovr` (137, of which 103 compile) and the 92 bench
corpus programs `bench/out/opy_diff/*.m.ovr` (test-only, not in the
repo), `overrust stats` with and without the flag, on phase2/main
`5bd6247` (`overrust-p2main-5bd6247-s1.exe`):

| | Smaller | Equal | Larger | Elements saved |
|---|---|---|---|---|
| Before the fix | 33 | 153 | 1 | 922 (1 more in the larger one) |
| After the fix | 33 | 154 | 0 | 922 |

The larger one was corpus program 44: 4185 elements without the flag,
4186 with it. Its table `Array(Button(Ability 1), Button(Ability 2),
Button(Ultimate))` replaced a `_hoist13` that hoisting made anyway in an
existing rule, and added a new `OverRust: initialize globals` rule. The
pass runs before hoisting and judged the table against the array written
out in full, so it could not see that hoisting would share the array.

The fix has two parts:

* `share` judges each try (and the starting point) after hoisting as it
  runs without a profile (only moves that save elements), not on the
  program as lowered. This is the estimate.
* `optimize_ir` then guarantees it: when `share` made at least one table,
  the program is finished with and without the tables (the later passes
  run twice) and the one with fewer elements after nesting is kept
  (`keep_tables`). The one without tables is kept on a tie, and whenever
  the table variant's nesting pass reports an error (for example E0500,
  no global left for a temporary): nesting runs with real diagnostics,
  and a variant that fails is ineligible, since it would keep its nest
  and count smaller. The plain program is kept even if it fails too,
  unless only it fails. The flag therefore never gives a program more
  elements. When no table is made nothing runs twice.
* The reserve of eight free globals in `share` equals what hoisting may
  take, so after the last table hoisting can use every slot left and
  starve nesting. The reserve is not enlarged: that case is caught by
  the eligibility check above (the table variant is dropped, the plain
  program compiles as without the flag).

This is a bound on elements only. The winner is chosen on elements
whatever the goal, and the server cost of reading a variable instead of
rebuilding the array is not measured, so the flag is not shown to be
no slower under `--goal speed`.

Without the flag the output is byte-identical to the base for all 103
committed programs that compile (`overrust compile`). Compile time, where
tables are made and so the passes run twice (`overrust stats`, time, three
runs): corpus 29 (31023 to 31005 elements) 128-135 ms to 246-262 ms, 31
(30774 to 30738) 96-97 ms to 165-183 ms, 60 (28619 to 28594) 85-103 ms to
163-167 ms, 28 (28611 to 28586) 89-96 ms to 154-156 ms. Where none is made
(the largest programs, 62, 78, 33: 80-100 ms) the time is unchanged.

The bound on compile time, with the flag: `share` tries at most 32
tables, each a clone, a hoist and a count (plus one for the starting
point); when it makes one, the passes after it run twice. If a goal
that spends elements puts a large program over the Workshop limit,
`optimize_within_limit` runs `optimize_ir` again for size, so that path
takes up to four runs of the passes (two variants, twice). Under `--goal
speed` each run also profiles the program (and `balanced` again, from
the start, when a move out of a loop wants a profile), so the profiling
doubles as well. Without the flag none of this applies.

Tests: `a_table_hoisting_would_share_anyway_is_not_made` (a constant
array read three times in one rule, no initialiser rule: the output with
the flag equals the output without); in `src/lib.rs`,
`tables_are_kept_only_when_smaller` (smaller kept, larger dropped, a tie
dropped) and `a_variant_that_cannot_be_finished_is_not_kept` (128
globals, nesting fails with E0500, the variant counts smaller and is
still dropped); `near_the_global_limit_the_flag_never_breaks_a_program`
(100 to 127 declared globals, a nest, two uses of an array and a repeated
expression: where the plain program compiles, so does the flagged one,
with no more elements); and
`without_the_flag_the_output_is_the_base_output` (FNV hashes of three
programs' output, taken from the `5bd6247` build).

## Tests

* `tests/const_tables.rs`: off by default; the table is the init rule's
  first action and the array is written once; an array used once and a
  table that saves nothing are left alone; the init rule is created first
  when there is none; a user variable named `_table2` keeps its name and
  the names stay unique; equal array literals share one table.
* `tests/behaviour/const_tables.ovr` (9 checks), run by
  `tests/simulate.rs` in every mode and with each flag: tables read in a
  global's initialiser, a first-pass global rule's condition, a `joined`
  rule, a function, a lambda, by index and as strings.
* `tests/const_tables.rs` also checks, after review: the table rule
  comes before the player-variable initialiser; with `inspector-off`
  the table is still set before any read; two tables get two
  variables, both set first; an array reading a variable is never a
  table; and the output is the same on every compile.
* `verify/const-tables.ovr` and `.ow`, rows T1 to T7, and
  `tests/const_tables_mode.rs`: every row passes in the simulator, the
  paste reads both tables from their variables, and the paste is the
  compiled mode.

## Evidence

Qualification `C:\OverRust-durable\qual\p2-b6c-2026-12-09` (sealed with
`SHA256SUMS`), branch at `9f8a27b` against phase2/main (the base
compiler is that of `8b086f9`, unchanged in `380c886`; `BASE.txt`):

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, `cargo +1.88 check` | pass |
| `cargo test --release --workspace` | 108 suites, 1228 passed, 0 failed |
| generators at 2000 programs (serverload, loop builtins, differential, conditions, structs) | pass |
| fuzz, 200 000 inputs | pass |
| compare (verbose syntax, portable, decompile, OverPy corpus compile and migrate) | 0 differ |
| simulate and cost, 462 inputs and the 121-program corpus | 0 differ |
| behaviour | 0 changed outputs |
| languages, 135 inputs x 14 | 0 differ |
| measure (goal-speed work) | 0 programs with more work |
| promotion pastes | out of date as on the base (they predate the branch) |

The flag is off by default, so no output changes. The first release
test and generator steps failed to link, because a test binary from a
stopped earlier run held the file; they were rerun on the same commit
(`NOTE-rerun.txt`, first logs kept). The two earlier runs,
`p2-b6-2026-12-09` (21fdd96) and `p2-b6b-2026-12-09` (ac44d93), were
stopped after review findings and are marked SUPERSEDED.

## In game (sitting 2026-12-09)

`verify/const-tables.ow`, row 2o of the sitting, run by Session 2
(evidence `C:\OverRust-durable\evidence\sitting-2026-12-09`, NOTES.md
and the shots `2o-const-tables` and `2o-const-tables-inspector`):

* T1, T2, T4, T5 and T6 pass: tables read in a global's initialiser, a
  global rule's first pass, actions, a lambda and a table of strings.
* T3 and T7 failed with -1, because the check read them too early. The
  Workshop Inspector shows the verification rule ran stages 1 to 7 at
  00:00:01, after its `Wait(1)`, and the host's `joined` and Each Player
  rules ran later in that second. They read the tables correctly then
  (`joined_read` 29, `each_cond` 44, the final globals), and
  `each_early`, the guard that is set if a table is read before it is
  set, stayed 0.
* So the table reads are correct in every place checked. The fault was
  the checker's timing: the simulator runs the host's rules in the
  first tick, and the game runs them later. The check now waits for
  both values (`Wait Until`, up to 10 seconds) before T3; the run of
  2026-12-10 passed all seven (see Not yet done).

## Decision for Phase II (2026-12-10): stays experimental

`--experimental const-tables` stays off by default under every goal.

The user asked for server load to be measured before any default changed,
judged per goal, with demonstrated neutrality kept apart from inconclusive
results, and for the optimisation to stay experimental "if the uncertainty
remains too large". The corpus comparison (evidence
`C:\OverRust-durable\evidence\ct-promo-d2dd90d-2026-12-10`) proposed a
size-only default with a cap of 112 declared globals (branch
`p2/ct-size-default`, prepared, not merged). The in-game load A/B
(`verify/load/const-tables/results-2026-12-10.md`, two sittings on
2026-12-10, A = `--no-opt=const-tables`, B = on, 95% interval on B - A
against delta = 1% of A) gave:

| Unit | Program | Result |
|---|---|---|
| U5 | 29 | no rise: -0.45, [-1.05, +0.15], delta 0.20 |
| U1 | 0 (reduced heroes) | inconclusive after the rerun: -2.47, [-8.51, +3.56], delta 1.05 |
| U3 | 11 | not measured: B refused (the Workshop Setting Combo fault below) |
| U8, U9 | 35 | not measured: the program destroys the load bots |
| U10 | 65 | dropped: no table under the cap |
| U12, U13 | 69, 6 | not measured: the team modes stopped at players 4 |

One unit of five shows no rise and none shows neutrality, so the criterion
(every size unit neutral or no rise) is not met, and the uncertainty is
too large to promote. No further sittings are planned for Phase II.
`p2/ct-size-default` stays parked.

The sitting also found a fault, fixed on `p2/ct-literal`: a table could
take the place of a Workshop setting's argument, and the game refused
`Workshop Setting Combo` with its options in a variable. Tables now skip
the arguments of every value the catalog tags `[literal]`, as hoisting
already did (test `a_workshop_setting_s_options_are_never_a_table`).

## Not yet done

* Promotion: not in Phase II (see the decision above). T3 and T7 passed in game on
  2026-12-10 with the corrected wait: 7 of 7 pass, report code 0
  (evidence `C:\OverRust-durable\evidenceatch-2026-12-09b`; observed
  lines in `verify/const-tables-observed.txt` on `origin/p2s/batch-2026-12-10`:
  `T3 29 (29)`, `T7 44 (44)`, `early 0 (0)`).
* An array that occurs only inside another table is not counted
  separately (it is shared only if it also occurs elsewhere); an array
  that is not constant (it reads a variable) is never a table.
* The simulator runs rules in list order (measured for global rules,
  E9), so T1 to T7 passing there shows the values are right, not that
  the game runs the initialisation rule first: only the in-game run of
  `verify/const-tables.ow` shows that.
