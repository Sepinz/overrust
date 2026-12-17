# Contract: `std::timer` (Countdown, Cooldown, Stopwatch)

Candidate: `origin/phase3/rc5-docs` dec9ee20, `crates/overrust-compiler/std/timer.ovr`
(147 lines), docs `docs/std.md#stdmod-timer`, costs `docs/std-costs.md`.
Derived from the docs first and the code second; where they differ or the docs
are silent, the row says so and names a question (QUESTIONS.md), never an
assumption. Status words as in lib-verify-design.md: **documented** (the docs
say it), **measured** (game, row cited), **derived**, **assumed**, **unknown**,
and **sim** (what the simulator r8-dec9ee20 showed: a smoke test, not evidence).

## What it promises

| Row | Promise | Status | Checked by |
|---|---|---|---|
| T1 | A timer stores one moment (its end, its ready time, its start) and reads `Total Time Elapsed` when asked; no rule runs while it counts | documented; compiled output inspected (one variable, no rule) | budgets; props `timer_seq_*` |
| T2 | `Countdown::start(s)` / `of(s)` end `s` seconds from now; `s <= 0` is done at once, `remaining()` 0 | documented (s > 0); s <= 0 sim | limits `limit_t2_*` |
| T3 | `seconds_left()` is the remaining time rounded up to whole seconds (3, 2, 1, 0) | documented | limits `limit_t3_*` (N = 0, 1, 3, 10, 60; ±1..3 ticks); props; paste S1 K1, K2 |
| T4 | A thousandth of a second is dropped before rounding: with 0 < remaining <= 0.001, `seconds_left()` is 0 while `is_running()` is true | documented (as the reason for the drop) | limits `limit_t4_*`; S1 K2; exact 0.001 is `probe_t4` (reads 1 in sim: float) |
| T5 | `is_running()` before the end, `is_done()` from the end on, never both | documented | limits `limit_t5_*` (±1..3 ticks); end tick `probe_t5_end_exact` (done, sim); S1 K3 |
| T6 | `extend(s)` adds `s` to a **running** countdown | documented for a running countdown only | props (extend only while running); probes `probe_t6_*` for the rest (Q-T2) |
| T7 | `stop()` ends it now: done, `remaining()` 0 | documented | `limit_t7_stop`; props |
| T8 | `Countdown::show(label)`: one HUD text for everyone, top, header `label N`, re-evaluated every tick it changes, for as long as the match lasts | documented | limits `limit_s1_countdown_show_*`; S1 K9 (by eye) |
| C1 | `Cooldown::start(s)`: not ready until `s` from now; `is_ready()`, `remaining()` | documented | props |
| C2 | `reset()`: ready now; `fraction(x)` 0 | documented | `limit_c2_ready_after_reset` |
| C3 | `fraction(seconds)` = time left / `seconds`: "1 just used, 0 ready" | documented when `seconds` is the duration used; above 1 when `seconds` is shorter (sim: 2.0 for 4 s used, `fraction(2)`) | `limit_c3_*` (seconds >= used), `probe_c3_*` (below; Q-C1) |
| C4 | `fraction(0)` | **unknown**: the body divides by 0; sim gives 0 (`x / 0`), the game's `x / 0` is not in the ledger | `probe_c4_*`; S1 K6 (Q-C2) |
| C5 | `Cooldown::show_bar(label, seconds)`: a progress bar on the left of the event player's screen, 0..100, full when ready | documented; must run where there is an event player (E0504 in a global rule: compile error) | interaction I1, I7; S1 K10 (by eye) |
| W1 | `Stopwatch::elapsed()` = time since `started()`/`restart()` | documented | props |

## Limits

* **Clock precision.** End moments are 32-bit numbers; the 0.001 s drop covers
  the error of `now + s` only up to about 32,768 s (9.1 h) of `Total Time Elapsed`
  (docs/qualification/phase2-timer-round.md). Beyond that `seconds_left()` can
  read one second too many. Not in docs/std.md: Q-T4. Not testable in the
  simulator in reasonable time, and not in game: contract only.
* **The clock itself.** `Total Time Elapsed` is the base of every timer. That it
  advances one second per second (S1 K0), what it reads at the first rule (S1 K8),
  and whether it pauses or restarts across the game's own round transitions,
  hero select or `Pause Match Time` are **unknown** (no ledger row): Q-T3.
* **Conditions.** A rule condition that reads a timer is re-checked every tick
  (documented); `cond.volatile` is unknown in the ledger. The documented
  remedy is to put cheaper terms first. The "wait on it" pattern the koth port
  used (friction F2) is not in the docs: Q-T5.
* **No pause.** A countdown cannot be paused (koth friction F2): by design.

## Resource use (std-costs.md, checked against compiled output)

| Item | Variables | Elements per call | Texts | Entities |
|---|---|---|---|---|
| `Countdown`, `Cooldown`, `Stopwatch` | 1 each where the mode declares it (global or player) | 1-12 per method (table) | 0 | 0 |
| `Countdown::show` | 0 with a literal label (1 if the label is not a constant) | 26 | 1 per call, never freed | 0 |
| `Cooldown::show_bar` | 0 with literals | 29 | 1 per call per player | 0 |

`show`/`show_bar` return nothing: the text is never destroyed by the library
and cannot be by the mode except through `Destroy All` (Q-T1). It is counted
by `std::entity::texts_free` (which reads the game's `Text Count`) but held in
no pool.

## Failure behaviour

* At the text cap (128), `show` and `show_bar` make nothing and report nothing
  (sim: `limit_s1_*` at 125..128; game: C2/C11 measured for HUD texts, bars
  derived C3).
* Invalid durations are not refused: `start(-3)` is done at once; `fraction(0)`
  divides by zero (C4).
* Out-of-scope `extend`: on a countdown that ended by itself, `extend(s)`
  revives it if the old end plus `s` is still ahead (sim: revived, 2.74 s left);
  after `stop()` (end 0) it revives only while `Total Time Elapsed < s`, i.e. in
  the first seconds of a game (code reading; sim held done at 3 s). Q-T2.

## Questions for Session 1

Q-T1, Q-T2, Q-T3, Q-T4, Q-T5, Q-C1, Q-C2 (QUESTIONS.md).
