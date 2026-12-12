# Large-program scaling: where the time goes (P3 profile)

_2026-12-12, M1. Work package P3 (F6) in
[phase3-work-packages.md](../../design/phase3-work-packages.md)._

## Question

The baseline found OverRust's compile time at 3.0–7.6 µs per element on
corpus programs, against 0.7 µs on `rules1000`. What is super-linear?

## Method

- Build: `phase3/main` at `3bee01c`, `--release`.
- Each program is compiled three times with `overrust stats`, keeping the
  fastest run. The corpus stays a black box: only the `elements` count and
  the `time` line of the report were read.
- Temporary timers, printed only with an environment variable and since
  removed, split the `emit` phase of `stats` into its parts.
- The machine was not quiet (other builds ran), so the absolute times are
  rough. The shares and the ratios between runs of the same build are what
  this note relies on. The official figures remain the method of the
  baseline (Session 2, quiet machine, release build, two passes).

## Finding

`stats` reports the time from the end of optimisation to the text as
`emit`. On large corpus programs that is 75% of the compile time. Almost
all of it is one step: the **simulation profile behind hoisting**.

In `optimize_passes`, under the default goal, `hoist` first decides by
elements alone. If a move out of a loop would cost elements
(`wants_profile`), it starts again with a profile: `profile_all` simulates
the whole program for 313 ticks in each default scenario, then hoists
again with the envelope of those runs.

On `cb2873206` (22,611 elements, fastest of three):

| step | ms |
|---|---|
| OverPy front end (parse and lower) | about 31 |
| rewrites, first hoist, unnest, analysis, nesting check | about 7 |
| **hoisting profile (`profile_all`)** | **133** |
| writing the text | 0.6 |
| total | 176 |

Over the corpus:

- 24 of the 48 programs OverRust compiles trigger the profile.
- It accounts for 63% of the corpus's total compile time (1,636 of
  2,581 ms).
- On programs of 1,000 elements or more, the median cost per element is
  4.14 µs with the profile and 1.45 µs without it. `rules1000` is 0.75 µs:
  it never triggers the profile.
- `koth` (776 elements) spends 2.3 of 5.0 ms on it.

The rest of the gap to `rules1000`, about 1.45 against 0.75 µs per
element, is mostly the OverPy front end, which `rules1000` (OverRust
source) does not use.

## What this means for P3

The target, within 2× of `rules1000` (1.5 µs per element), is reached
without the profile. The fix is to decide hoisting moves without
simulating the whole program, or to simulate much less. Options, to be
measured, with their effect on output:

1. Settle moves statically where a bound decides: a move whose element
   cost is small next to the loop's minimum iterations needs no profile.
2. Profile fewer ticks, or one scenario, when the program is large. This
   is cheaper, but it changes decisions on some programs.
3. Profile only the rules whose loops are at stake, with the rest of the
   program stubbed. This is only sound where those rules read no state
   that other rules write.
4. Cache the profile in the language server and `watch` between edits that
   leave the program's behaviour unchanged.

Any option that changes which moves are made changes the output, so it is
qualified like other code-generation changes:
- the suites in every mode;
- `perf_baseline`;
- an element and work comparison on the workloads and the corpus.

P2 (hoist temporaries) is changing the same code. The P3 fix follows P2.

## Fix

_2026-12-12, branch `phase3/scaling`. Same method as above: release
builds, fastest of three runs, runs of the builds interleaved, the 48
corpus programs OverRust compiles and the 23 workloads. Elements, the
`global vars` line and the work (`cost --json`: actions and values per
second in each default scenario) were compared from reports; no corpus
program or output was read._

### What the profile decides

Under the default goal, `hoist` makes the moves that save elements. A
move out of a loop that costs elements (a `Set Global Variable` and the
temporary's reads against the copies it replaces) is `needs_work`: it is
made only when `rate * saved_work / seconds > elements_cost`, with
`rate = 0.25`, `seconds = 5.0`, and `saved_work` read from the envelope
of the scenarios' runs: the evaluations of the looped copies at their
fewest runs, less the assignment at the most entries. Over the corpus
every such move costs 1 or 2 elements. The profile therefore settles,
for a few elements each, whether a loop runs often enough: about 20
actions' worth of saved work in the 5 simulated seconds per element. No
static bound decides that: iteration counts and how often a rule starts
are not known without running it. Most of the moves it declines
are in loops that never ran in any scenario.

### Where the simulation's time goes

`cb2873206` (22,611 elements): skirmish 32 ms, brawl 128 ms, full 131 ms.
`profile_all` already runs the scenarios on one thread each, so the wall
time is the slowest scenario; fewer scenarios do not help much. In the
timed runs about 70% of the simulation is rule conditions (up to 340,000
checks per scenario, most evaluated in full: the kept-result memo serves
7 to 31% of the condition checks), 9% is actions. Timers in `Sim`
(temporary, removed; their own cost inflates the absolute times) gave
these shares.

### Options measured

All 71 programs (rows come from separate runs on a machine that was not
always quiet: compare the rows loosely, the columns of one run exactly),
total compile time (ms), median compile time per element on the 38
programs of 1,000+ elements, and what changed in the output against the
baseline build:

| option | total ms | median us/el | output |
|---|---|---|---|
| baseline (`3b9ecd9`) | 2,553 | 4.00 | |
| a. settle moves statically, exactly | | | not possible (above) |
| c. profile 104 ticks, not 313 | 1,360 | 2.11 | 10 programs differ |
| c. profile skirmish only | 1,306 | 2.05 | 12 programs differ |
| d. counts-only profile (identical decisions) | 1,883 | 2.75 | none differs |
| accept every move out of a loop, no profile | 925 | 1.34 | 25 differ, +668 elements, one program +2.9% work |
| reject every such move, no profile | 918 | 1.33 | 14 differ, -184 elements, work +0.74% at most; but a hot loop in a large program loses 47% to 133% of its work (review) |
| b. profile unless the stake is under 1% (first fix) | 958 | 1.37 | same as reject-all: the review's three hot loops lose work |
| b'. as b, but profile when a move is hot (**chosen**) | 1,712 | 2.24 | 2 programs differ |
| e. as b, but take the hot moves and never simulate | 957 | 1.36 | 20 differ, -25 elements, work +0.66% at most; not chosen |

- Fewer ticks or scenarios cut the time but not enough, and change
  decisions with it (a shorter run also raises the per-second rate of work
  done at start-up).
- **Counts-only profile (kept, identical decisions).** Hoisting reads only
  `counts`, `low` and `seconds` of a profile. `profile_run` also kept a
  per-entry value count, condition statistics and condition-result
  patterns (for outlining and condition ordering), which made every
  condition check build a vector. `sim::profile_counts` leaves them out.
  Counts are the same run for run (tests
  `a_lean_profile_has_the_counts_of_the_full_one` and
  `a_lean_profile_follows_random_conditions_and_stopped_runs`, which has a
  `Random` in a later condition and a run stopped by the tick budget);
  elements, global variables and work are the same on all 71 programs. It
  saves 26% of the total. It is used unless outlining (experimental, off)
  is on.
- **Stake (kept).** The moves that need the profile cost 1 or 2 elements
  each, so they can only change a program's size by their sum, the
  *stake*. `hoist::at_stake` makes all of them (on a copy of the rules; it
  costs 1 to 2 ms on the largest programs) and adds up the elements they
  cost. When that is at most 1% of the program, nothing is hot (below),
  and the goal's rate is at most the default's (0.25), the first pass
  stands and the simulation is skipped. The size is then decided by
  elements alone, as at `--goal size`. A higher rate (`--goal speed`,
  `--goal rate=...`) always profiles.
- **Why the stake is not enough (review of the first fix).** A move out of
  a loop costs 2 elements however large the expression, so the elements
  say nothing about the work: in programs of 2,450 elements a hot loop
  lost 47% (`flat`), 60% (`each`) and 133% (`nest`) of its work with 0.16%
  of the elements at stake.
- **Hot guard (kept).** The probe also reports *hot* when any move it makes
  is out of a loop that is likely to run often, by what is known without
  running: (1) its copies are two loops deep or more, counting a
  rule-level `While`/`loop` (`nest`, `flat` and `each` are all this);
  (2) the loops around it have constant bounds and the trips times the
  value count less one reach 20 per entry, the break-even of the rate over
  the profile's 5 seconds (`for i in 0..60`). Then the profile decides, as
  before. "Each player" was tried and dropped: 20 of the 25 programs
  with such moves are each-player rules (OverPy writes most rules so), so
  it would undo the fix; the loop that makes one hot is caught by (1)
  anyway. Hot moves exist in 18 of the 24 corpus programs that have moves
  of this kind, so those 18 profile again (the workloads: none).

### Before and after

| | before | after |
|---|---|---|
| corpus compile time, 48 programs | 2,489 ms | 1,652 ms |
| median us/element, 1,000+ elements (38 programs) | 4.00 | 2.24 |
| `rules1000` | 0.71 | 0.72 |
| `koth` (776 elements) | 5.07 ms, 6.53 us/el | 2.64 ms, 3.40 us/el |
| elements, 71 programs | 620,709 | 620,701 |

**The median is 2.24 us per element, above the 1.5 target** (2x
`rules1000` is 1.44). The 18 programs that profile again are where the
time is; the counts-only profile alone gets them from 4.0 to about 2.8.
The guard is kept: without it, option b reaches 1.37.

### Output against `3b9ecd9`

69 of 71 programs have the same elements, global variables and work, among
them the 23 workloads and `koth`. Two corpus programs differ: `ccca95b88`
(26,909 to 26,905 elements, work +0.27%) and `c5b4e8b89` (29,366 to
29,362, +0.26%), each a cold loop whose move is left out. The review's
`nest`, `flat` and `each` are again as the baseline made them (work per
second 242,189 / 24,063 / 29,188 to 201,187, as before) and are tests in
`tests/hoist_stake.rs`, which assert that a hot loop in a program of
2,000+ elements is hoisted and has less work than with the move left out.
That file also states the rule precisely: in a program of 200 elements or
more, one 2-element move is under 1%, so a cold loop there is skipped;
koth (776 elements) has one and does not profile; only a program of fewer
elements profiles it.

Regenerated for the first fix and still current: `verify/audit.ow`
(temporaries renumbered), `verify/compressed.ow` (two loops keep
`Count Of(want)` in the `For` stop), `verify/struct-arrays.ow` (`_hoist33`
is gone), and the pins of `generics.ovr`, `struct_arrays.ovr`,
`audit.ovr`, `promo-o6.ovr`: single loops of unknown length. `perf_baseline`
is unchanged.

### Proposal

To reach 1.5 without losing the hot loops, take the moves the guard calls
hot and make them without simulating (option e): median 1.36, work at most
+0.66% on the corpus, elements -25 in all (at most +12 on a program), but
20 programs differ and the reviewer's three come out within 0.4% to 7% of
the profiled work in one scenario. It trades exactness on hot loops for the
target. It is not implemented.

### Risks

- A cold loop in a large program that is not marked hot may still cost
  more work than the profile would have allowed (a constant-bound loop of
  fewer than 20 saved evaluations, a loop of unknown length run often by a
  rule that is not itself a loop). The guard is a heuristic, not a bound.
- Three `verify` pastes changed (renumbering, or fewer temporaries). They
  behave the same in the simulator, but were checked in game before.
- Simulation cost remains for the 18 programs, `--goal speed` and
  outlining: conditions every tick are 70% of it.
