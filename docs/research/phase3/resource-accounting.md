# Where variables and elements go (P7, F measurements 1 and 2)

_2026-12-12, M2. Work packages P7 and D0.3 in
[phase3-work-packages.md](../../design/phase3-work-packages.md); the
measurements the F1-F3 decisions wait for
([phase3.md](../../design/phase3.md), F)._

## Question

F1 (explicit variable sharing), F2 (generic subroutines) and F3 (rule-size
check) are built only if a measurement on real programs shows the pain. The
measurements: where the 128 variables of each scope go, and where the
elements go, per source function and per library call.

## Method

`overrust stats` now reports both, report-only (the compiled text is
byte-identical: the output of `compile`, with the default options, `--no-opt`
and `--goal size`, hashed before and after on `examples/`, `verify/*.ovr`,
`koth.ovr` and the 23 workloads, is the same, and so is the usual `stats`
report):

- `stats --variables`: per scope (global, player) the variables split into
  declared by the author, struct fields (one per leaf), pooled locals (the
  shared slots rules' locals use when they live across no wait), a rule's
  own locals (live across a wait, or shown by a HUD), subroutine slots, and
  the optimiser's hoist temporaries. The categories add up to the totals
  `stats` prints (a test checks it on every program it compiles).
- `stats --by-function`: per source function (std too) and per rule, its
  *own* elements (its statements, every inlined copy added up, and for a
  rule its header and conditions), its *total* (with what it calls) and its
  *calls*; a glue row for code that has no source function; they add up to
  the program.
- `--json` writes both as one object.

Attribution works from the source map: each compiled action has the
statement it came from and the chain of calls it was inlined into. Its
elements go to the function holding the statement (own) and to every
function in the chain (total).

Limit: a function whose body is a single expression is inlined into the
expression that calls it, and an expression has no origin of its own, so
its elements are in the *caller's* statement. Such a function shows `calls`
and 0 own elements. For std this is most of the library, so D0.3's table
(`docs/std-costs.md`) prices one call of each function by compiling a
probe, and a program's std elements are its `calls` times that table.

Programs: our own only. `bench/modes/koth/koth.ovr` (also workload `koth`),
the 23 hand-written and generated workloads of the benchmark
(`hand_written()`; they are our files, not the licensed corpus),
`verify/verify.ovr` and `examples/`. The licensed and held-out corpora were
not run. Debug build of `phase3/accounting`; element and variable figures
do not depend on the build.

## Finding 1: where the variables go

| Program | Global | Declared | Pooled | Rule's own | Subroutine | Hoisted | Player |
|---|---:|---:|---:|---:|---:|---:|---:|
| `koth.ovr` | 20 | 16 | 2 | 1 | 0 | 1 | 6 |
| `verify/verify.ovr` | 91 | 39 | 10 | 37 | 0 | 5 | 3 |
| `examples/streaks.ovr` | 2 | 1 | 0 | 0 | 0 | 1 | 2 |

- **Author declarations are the bulk** in every mode-shaped program: koth
  16 of 20 global variables and all 6 player ones; the 23 workloads 0-8
  globals, almost all declared.
- **Pooled locals work.** koth's locals share 2 slots; the pool is 0-2 slots
  on every workload, however many rules (`rules1000` has 1004 rules and 6
  globals, one of them the pool).
- **A rule's own locals are the one place variables grow without
  declarations.** koth has 1; `verify.ovr`, a long straight rule that waits
  between reports, has 37 (its 99 locals: 32 share 12 pooled slots, 37 have
  slots of their own, and 30 needed no slot at all). 91 of 128 global variables is the
  closest any of our programs comes to the limit, and it is locals across
  `wait`, not state. That is the case F1 would address, but it is a
  verification program, not a mode.
- **No struct variables in any of them** (0 struct fields). The std types
  (`Countdown`, `Circle`, `Round`) would add one variable per field: koth's
  port (P6) will be the first program that measures it.
- **Subroutine slots: 0** in these, 1 subroutine each in koth and streaks.
- **Hoist temporaries: 0-5**, never a pressure.

No program here is anywhere near 128 variables because of declarations,
and pooling is not the problem. What these programs do not show is a
mode-sized program with many per-player and per-team fields; for that the
migrated projects and design partners' modes are needed. F1 has no case in
our own programs.

## Finding 2: where the elements go

`koth.ovr`: 776 elements (2.4% of the limit), 20 rules.

- All 776 are in rules or subroutines: `Capture progress` 115, `Setup`
  101, `Leaderboard` 72, the next five 52-33. Subroutines: `spawn_hill` 52
  (2 calls) and `reset_player` 7. Glue: 0.
- `owner_color` and `team_number` are expression functions: 1 call each,
  0 own elements (inlined into their callers' statements).
- No std function is called: koth predates the std port. The std elements
  it would have are the table below times its calls.

`verify/verify.ovr`: 2702 elements, 4 subroutines. The one program where
inlining is the cost: `report` (27 calls) is **1352 elements, half the
program**; `info` 99 over 8 calls; the main rule's own 1076. Glue 17
(generated). A function with that many copies is the case for F2 (generic
subroutines) or `#[subroutine]` by hand, which `--by-function` now shows
at once.

Workloads (all 23; `koth` is the same program as above): every one has its
elements in its rules, with no glue. Outside koth and the generated
`rulesN` family, none has a function with elements of its own.
`rulesN` has 4 helper functions (`reset_0..3`) and 24.6 elements per rule
from 1 to 1000 rules, linear. `c07_helper` calls `score_of` 6 times: all
in the caller's statement. The full table, as `stats --json` gave it:

| Workload | Elements | Rules | Global (declared / pooled / own / hoisted) | Player (declared / pooled / own) |
|---|---:|---:|---|---|
| `c01_identities` | 43 | 1 | 10 (8 / 0 / 0 / 2) | 0 |
| `c02_builtins` | 32 | 1 | 5 (5 / 0 / 0 / 0) | 0 |
| `c03_vectors` | 13 | 1 | 6 (6 / 0 / 0 / 0) | 0 |
| `c04_constarrays` | 141 | 1 | 3 (3 / 0 / 0 / 0) | 0 |
| `c05_skipif` | 43 | 1 | 1 (1 / 0 / 0 / 0) | 2 (2 / 0 / 0) |
| `c06_zeroone` | 20 | 1 | 3 (3 / 0 / 0 / 0) | 1 (1 / 0 / 0) |
| `c07_helper` | 94 | 1 | 5 (3 / 0 / 0 / 2) | 4 (4 / 0 / 0) |
| `koth` | 776 | 20 | 20 (16 / 2 / 1 / 1) | 6 (6 / 0 / 0) |
| `p00_control` | 19 | 1 | 2 (2 / 0 / 0 / 0) | 1 (1 / 0 / 0) |
| `p01_constfold` | 23 | 1 | 6 (6 / 0 / 0 / 0) | 0 |
| `p02_deadbranch` | 11 | 1 | 2 (2 / 0 / 0 / 0) | 0 |
| `p03_cse` | 39 | 1 | 1 (0 / 0 / 0 / 1) | 2 (2 / 0 / 0) |
| `p04_strings` | 32 | 1 | 3 (3 / 0 / 0 / 0) | 1 (1 / 0 / 0) |
| `p05_arrays` | 49 | 1 | 5 (5 / 0 / 0 / 0) | 1 (1 / 0 / 0) |
| `p06_temps` | 35 | 1 | 1 (1 / 0 / 0 / 0) | 2 (1 / 1 / 0) |
| `rules1` | 57 | 5 | 5 (5 / 0 / 0 / 0) | 3 (3 / 0 / 0) |
| `rules3` | 113 | 7 | 5 (5 / 0 / 0 / 0) | 3 (3 / 0 / 0) |
| `rules10` | 290 | 14 | 6 (5 / 1 / 0 / 0) | 3 (3 / 0 / 0) |
| `rules30` | 768 | 34 | 6 (5 / 1 / 0 / 0) | 3 (3 / 0 / 0) |
| `rules100` | 2510 | 104 | 6 (5 / 1 / 0 / 0) | 3 (3 / 0 / 0) |
| `rules300` | 7428 | 304 | 6 (5 / 1 / 0 / 0) | 3 (3 / 0 / 0) |
| `rules1000` | 24710 | 1004 | 6 (5 / 1 / 0 / 0) | 3 (3 / 0 / 0) |
| `trivial` | 3 | 1 | 1 (1 / 0 / 0 / 0) | 0 |

## Finding 3: per library call (D0.3)

[`docs/std-costs.md`](../../std-costs.md) is the cost of one call of each
public std function, generated and checked in CI. What it shows:

- Elements per call run from 1 to 57. The cheap ones are field reads and
  timer updates (`Countdown::stop` 2, `Round::number` 2). The costly ones
  are vector and zone tests: `vec::in_box` 53, `Box::contains` 56,
  `Box::players` 57, `Box::between` 44 (it min/maxes six components);
  `held_by_one` 38, because it calls `holders` twice.
- **Most calls are fixed; 23 of 72 depend on their arguments.** An inlined
  function evaluates an argument where its body names it, so a body that
  names an argument twice evaluates it twice. The table measures this one
  argument at a time, dividing the extra cost by what one read of it costs
  extra: `clamp` (`Min(Max(x, lo), hi)`) reads each argument once and is
  fixed at 8, whoever the arguments are; `lerp` (`a + (b - a) * t`) reads
  `a` twice; `vec::in_box` reads `p` 6 times and `lo` and `hi` 3 times each
  (53 elements with variables); `Box::between` reads each of its arguments 6
  times. A call that passes a stored variable pays 2 per read; one that
  passes an expression pays for the expression each time, though the
  optimiser often hoists a repeated expression into a variable.
  (An earlier version of the table compared the costlier probe with the
  plain one without subtracting the extra cost of the arguments
  themselves, and marked nearly everything as depending; corrected.)
- **Library calls create no variables** except in two places: `array::sum_by`
  needs 3 (an accumulator, the array and the loop index) and the effect
  functions need 1 each (`Circle::show`, `Cooldown::show_bar`): a value an effect
  keeps re-reading is held in a variable of its own.
- **Texts and entities** are static: `Countdown::show` 1 text, 1 entity;
  `hud::team_scores` and `players_alive` 1 and 1; `match_time` 0 and 1;
  `Cooldown::show_bar` 1 and 1; `Circle::show` 0 and 1. How many entities
  a rule creates depends on how often it runs and for whom; D0.4 asks the
  game.

## What this supports

- **F1 (variable sharing): no case from our programs.** Declared state is
  the bulk and pooling is working; the one program near the limit
  (`verify.ovr`, 91 global) is near it through 37 rule-own locals across
  waits, which the author can end before the wait. Wait for the migrated
  corpus (E1) and design partners' modes, where per-entity state is likely
  to be larger.
- **F2 (generic subroutines): the signal is in `--by-function`.**
  `verify.ovr` spends half its elements on 27 copies of one function. No
  mode here reaches the element limit (`rules1000` is the largest, 75% of
  it, and is generated). The std table says no single library call costs
  over 60 elements, so F2 would be justified by user functions or by many
  calls of a costly library function, which this evidence lacks.
- **F3 (rule-size check)** waits for D0.4's in-game rule-size
  measurement: the heaviest rule here is `verify.ovr`'s main rule at 2600
  total elements.
- **D1 libraries** can quote the table; an entity library has to count
  entities per call, which the table now does.

## Caveats

- Our own programs only: a mode by an outside author may differ a lot,
  notably in struct fields (none here) and in how many variables per
  player it keeps.
- Expression functions have no own elements (see Method): a program's
  std elements are not in the std rows of `--by-function`. The table prices
  them; the bound is the call count.
- The std table prices a call as an operand with variable arguments; a call
  inside a closure, a condition or an `if` may cost a little more through
  the optimiser's choices there.

## Attribution notes (review follow-up)

- A program over the element limit is accounted too (the text is kept for
  the report): that is when it is needed.
- Under `--goal size`, code the compiler outlines into `_outlineN`
  subroutines is a row of its own (`outlined`), with the functions and rules
  that call it and how many call sites each has; the callers keep their
  header, the call and their other statements. `verify.ovr` under the size
  goal: 2636 elements, `_outline2` 14 of them called twice from the main
  rule.
- The statements that set the globals' initial values have the global's
  origin: one row, `initial values of globals` (35% of `verify/widths.ovr`
  is that, no longer "generated"); only the generated rule's header is
  glue.
