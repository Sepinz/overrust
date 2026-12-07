# Qualification: a countdown's whole seconds

_2026-12-07, branch `p2/timer-round` on `phase2/main` `5370c57`. A
correctness fix in `std::timer`, found while qualifying S2's
`p2s/join-delay`._

## What was wrong

`Countdown::seconds_left()` and `Countdown::show()` worked out
`end - now` and rounded it up. The clock is a float, so a countdown
started for 1 second could read a hair over 1, which rounds up to 2. The
game's clock has the same kind of rounding, so a player could see one
second too many.

It showed up when join-delay made tests start at 1.024 s: the clock
reads 1.02400006 there, and `std/tests/timer.ovr`'s
`a_countdown_runs_out` saw `seconds_left() == 2` right after `start(1)`.

## The fix

Both places now drop 0.001 s before rounding up. A tick is about
0.016 s, so a countdown never shows a whole second early either.

Limit: if the clock is a 32-bit float, as the simulator's reads, its
error in `end = now + k` stays under 0.001 s until about 32768 s
(9.1 hours) of match clock. Past that, a countdown can read one second
too many again. A match that long is not expected; a margin that grows
with the clock would remove the limit.

A new test, `seconds_left_is_whole_on_every_tick`, starts 1-second and
3-second countdowns on 90 consecutive ticks. It fails on the std of
`12a884a` (`2 != 1`) and passes with the fix.

## Effect on output

Only programs that use `seconds_left()` or `show()` change. Of the
inputs, that is `verify/hud-std.ovr`. In its row G2 the countdown's
HUD text reads `Max(0, (end - Total Time Elapsed) - 0.001)` before
rounding up, which adds 3 elements and about 0.1 work per second.

`verify/hud-std.ow` is re-blessed. G2 checks that the HUD changes on its
own, without the rule running again. That passed in game on
2026-12-01, and this change does not affect it. The next sitting's
paste of `hud-std.ow` carries the new text.

In `overrust simulate`, the HUD text and every value in the run are the
same. Only the source lines in the trace move, because `timer.ovr`
gained three comment lines, and two more values are evaluated
(`hud-std-simulate.diff` in the evidence folder).

## Evidence

C:\OverRust-durable\qual\p2-timer-round-2026-12-07b (SHA256SUMS).

* Base: `bin/overrust-p2main-5370c57-s1.exe`.
* New: `bin/overrust-p2tr-a68bebf-s1.exe`.
* Folder `p2-timer-round-2026-12-07` is void (`VOID.txt`): its release
  suite stopped on the golden `verify/hud-std.ow`, which was not yet
  re-blessed.

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 92 suites, 1023 tests, all ok |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| Compiled output, four modes, 440 inputs | 1 differs in each mode: `verify/hud-std.ovr`, as above |
| Decompile, 109 inputs | 0 differ |
| OverPy corpus, 121 programs, compile and migrate, with and without scripts | 0 differ |
| `overrust simulate` and cost, 440 inputs and the corpus | 1 differs: `verify/hud-std.ovr`, trace source lines and 2 values |
| Behaviour and measure | 0 behave differently; `hud-std.ovr` +3 elements, +0.1 work/s |

## Review

A code-reviewer agent read the change once and approved it.

* MEDIUM: the limit above. It is documented here.
* LOW, left as they are:
  * When less than 0.001 s is left, `seconds_left()` reads 0 while
    `is_running()` is still true. That window is under a tick.
  * The expression is written in both `seconds_left()` and `show()`
    rather than shared.
  * The new test runs early in the match, where the float error is far
    below the margin. It reproduces the defect but does not probe the
    margin itself.

`Cooldown`, `Stopwatch` and `std::hud` do not round up, so they do not
have this defect.
