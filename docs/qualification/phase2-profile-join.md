# Profile-guided compile on the measured join: tried, not adopted

_2026-12-07, branch `p2s/profile-join`, on `phase2/main` `4b7294e`.
Evidence: `C:\OverRust-durable\evidence\profile-join-2026-12-07`
(`README.md`, `variant-A.diff`, the scripts and their reports)._

The compiler's profile-guided passes (outlining, hoisting) profile the
program in the default scenarios with every player present from the
first tick (`Scenario::config_for_decisions`, `Join::SameTick`).
`simulate`, `test` and the debugger use the measured join instead: the
first player joins 60 ticks after the first pass and each further player
one tick later (`p2s/join-delay`, [details](phase2-join-delay.md)). This
note records the attempt to move the profiles to the measured join, and
why the pin stays. No code changes.

## What was tried

The change is to `profile_all` in `crates/overrust-compiler/src/lib.rs`.
There were two variants:

* **A.** `s.config(PROFILE_TICKS)` replaces
  `s.config_for_decisions(PROFILE_TICKS)`. The profile keeps its 313
  ticks, but the players are absent for the first second, so it sees about
  4 s of play instead of 5 s.
* **B.** Like A, but the profile runs for `PROFILE_TICKS +
  JOIN_DELAY_TICKS` plus the number of players. It still sees 5 s of play
  after the last player has joined.

## Which compiles change

Each variant compiled the 440 compile inputs, with the base `4b7294e`, in
four modes:

| Mode | A | B |
|---|---|---|
| default (balanced) | 24 | 27 |
| `--goal size` | 0 | 0 |
| `--goal speed` | 19 | 26 |
| `--no-opt` | 0 | 0 |

No exit code or W06xx finding changed. Of this repository's files, A
changes four compiles at `--goal speed`: `checks.ovr`, `option_match.ovr`,
`option_try.ovr` and `subroutines.ovr` (`crates/overrust-compiler/tests/behaviour/`).

## Measured work

The bar was per input: for each compile that changes, are the moved
hoists no worse?

For each such input, the base and the variant outputs were simulated in
duel, skirmish, full and brawl, under the measured join. The outputs
were held in memory, and only the work figures were kept. Each input was
scored by the compiler's own objective (`goal.rs`):

* at the default goal, elements + 0.25 × actions per second;
* at `--goal speed`, actions per second.

The score is taken in the worst scenario.

| Variant | Run | Changed compiles | Worse in some scenario |
|---|---|---|---|
| A | 10 s | 43 | 18 |
| A | 20 s | 43 | 21 |
| B | 10 s | 53 | 24 |

The losses are small:

* at the default goal, one more element, or about one more action per
  second;
* at `--goal speed`, 0.1 more actions per second (one action in a 10 s
  run).

Of this repository's four, three are worse at `--goal speed`:
`checks.ovr`, `option_match.ovr` and `subroutines.ovr`. `option_try.ovr`
does the same work with 13 fewer elements.

Some wins are larger, and in aggregate A is slightly better: at the
default goal, 0.34% fewer actions and 0.14% more values. But that is not
the bar.

`perf_baseline` fails on A:

* `checks speed full.actions` goes from 111.2 to 111.4;
* `checks speed skirmish.actions` goes from 106.4 to 106.6.

B is worse than A, and a longer measured run makes A worse, not better
(18 to 21).

## Why the pin stays

Neither variant shows that the moved decisions are no worse. The
profiles stay on the same-tick join through
`Scenario::config_for_decisions`. The decision aids that share it stay
there too, so their figures agree with what the compiler decided:
`overrust cost`, `overrust compare` and `overrust analyze --simulate`.

## What would justify another look

Any of these:

* **A change to the profile.** For example, profiling both joins and
  taking the envelope. A new attempt would have to be no worse, input by
  input, on the same measurement:
  * the compiler's objective in every standard scenario under the
    measured join, at 10 s and 20 s;
  * `perf_baseline` unchanged or better.
* **In-game evidence that the first second matters to server load.** For
  example, a mode whose players act at once and whose load in game
  follows the measured-join simulation rather than the same-tick one.
* **A server-load calibration** (`verify/runtime/`) that replaces the
  balanced rate. The objective above would then change, and the
  measurement should be run again under it.
