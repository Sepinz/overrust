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
