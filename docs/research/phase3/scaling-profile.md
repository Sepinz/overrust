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
total compile time (ms), median compile time per element
on the 38 programs of 1,000+ elements, and what changed in the output
against the baseline build:

| option | total ms | median us/el | output |
|---|---|---|---|
| baseline (`40b8595`) | 2,538 | 3.98 | |
| a. settle moves statically | | | not possible exactly (above) |
| c. profile 104 ticks, not 313 | 1,360 | 2.11 | 10 programs differ |
| c. profile skirmish only | 1,306 | 2.05 | 12 programs differ |
| d. counts-only profile (identical decisions) | 1,883 | 2.75 | none differs |
| accept every move out of a loop, no profile | 925 | 1.34 | 25 differ, +668 elements, one program +2.9% work |
| reject every such move, no profile | 918 | 1.33 | 14 differ, -184 elements, work +0.74% at most |
| b. profile only when the stake exceeds 1% (chosen) | 958 | 1.37 | the same 14; the stake probe costs 40 ms in all |

- Fewer ticks or scenarios cut the time but not enough, and change
  decisions with it (a shorter run also raises the per-second rate of work
  done at start-up).
- **Counts-only profile (kept, identical decisions).** Hoisting reads only
  `counts`, `low` and `seconds` of a profile. `profile_run` also kept a
  per-entry value count, condition statistics and condition-result
  patterns (for outlining and condition ordering), which made every
  condition check build a vector. `sim::profile_counts` leaves them out.
  Counts are the same run for run (test
  `a_lean_profile_has_the_counts_of_the_full_one`); elements, global
  variables and work are the same on all 71 programs. It saves 26% of the
  total. It is used unless outlining (experimental, off) is on.
- **Stake (kept).** The moves that need the profile cost 1 or 2 elements
  each, so they can only change a program's size by their sum, the
  *stake*. `hoist::at_stake` makes all of them (on a copy of the rules, as
  hoisting is cheap, 1 to 2 ms on the largest programs) and adds up the
  elements they cost. When that is at most 1% of the program, and the
  goal's rate is at most the default's (0.25), the first pass stands and
  the simulation is skipped. Size is therefore decided by elements alone,
  as at `--goal size`. A higher rate (`--goal speed`, `--goal rate=...`)
  and a program whose stake exceeds 1% (the small ones) still profile. In
  the corpus the stake is 0.03% to 0.51% of the elements, so the profile
  is no longer taken on any of the 71 programs.

### Before and after

| | before | after |
|---|---|---|
| corpus compile time, 48 programs | 2,474 ms | 898 ms |
| median us/element, 1,000+ elements (38 programs) | 3.98 | 1.37 |
| `rules1000` | 0.71 | 0.70 |
| `koth` (776 elements) | 4.89 ms, 6.30 us/el | 2.58 ms, 3.32 us/el |
| elements, 71 programs | 620,709 | 620,525 |

The median is within 2x of `rules1000` (1.37 against 2 x 0.70).

### Output

The 23 workloads are byte-identical (`koth` too). On the corpus 14 of 48
programs differ; the others have the same elements, global variables and
work. Elements before and after, and the work (actions plus values per
second, summed over the three scenarios) after as a change from before:

| program | elements | work |
|---|---|---|
| `c86754b49`, `cb0b9f20e`, `cc4f43ee3`, `cd91d6a6c` | 23,650 to 23,620 | +0.74% |
| `ccca95b88` | 26,909 to 26,905 | +0.27% |
| `c5b4e8b89` | 29,366 to 29,362 | +0.26% |
| `c5c6d6f73` | 17,698 to 17,686 | +0.06% |
| `cff03e651` | 31,031 to 31,025 | +0.06% |
| `cd7210b34` | 31,120 to 31,119 | +0.01% |
| `c9761fff5`, `c300fe921` | 13,963 to 13,957 | -0.06% |
| `c476bd3c6`, `c21db6700` | 13,542 to 13,536 | -0.08% |
| `c19fc3ac3` | 14,292 to 14,279 | -0.08% |

Elements fall by 184 in all (at most 0.13% of a program); work rises by at
most 0.74% on four programs of one family. The profile had accepted a few
moves that the static decision leaves out, each one a loop that runs
enough to repay its two elements.

The same holds for the programs in the repository: `verify/audit.ow`
(temporaries renumbered), `verify/compressed.ow` (two loops keep
`Count Of(want)` in the `For` stop; the temporary `_hoist10` is gone),
`verify/struct-arrays.ow` (`_hoist33` is gone) and the pinned
`generics.ovr`, `struct_arrays.ovr`, `audit.ovr`, `promo-o6.ovr` were
regenerated. `perf_baseline` is unchanged. A fresh test
(`tests/hoist_stake.rs`) shows both sides: the same hot loop is hoisted in
a small program, left alone in a large one (equal to the `--goal size`
output), and hoisted again in the large one at `--goal speed` or a rate
above 0.25, with the size difference under 1%.

### Risks

- A hot loop in a large program costs more work than the profile would
  have allowed: bounded by 1% in elements, but not in work. Where that
  matters, `--goal speed` or a higher rate still decides by simulation.
- Four `verify` pastes changed (renumbering, or fewer temporaries). They
  behave the same in the simulator, but were checked in game before.
- The simulation's cost remains for `--goal speed` and for outlining:
  conditions every tick are 72% of it. Evaluating them is the next
  hot spot (`analyze` and `simulate` share it).
