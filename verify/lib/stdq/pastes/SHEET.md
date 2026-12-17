# In-game sheet: std qualification pastes S1, S2

**PREPARED, NOT RUN.** Nobody imports these or launches Overwatch without the
owner's approval. Built by `build.py` with r8-dec9ee20 (MANIFEST.tsv has the
sha256 of each .ow and its source). The simulator column (`*.sim.txt`, the
`bots` scenario) is a smoke test that every control row passes, not evidence.
No paste holds the string the game's filter refuses at import (checked by
`build.py` and `test_stdq.py`).

Procedure, each paste: Workshop Settings, Import (paste the .ow), Script
Diagnostics (expect no errors), start, stand still, wait for `stage 99` and
the top line `N passed N failed`; screenshot the left (PASS/FAIL) and right
(INFO) columns; then by-eye rows. About 3 minutes each with import and
screenshots.

## S1 `std-clock` (s1-std-clock.ow): timer and math on the game's clock

| Row | Kind | What it reads | Expected (docs) | Sim | Settles |
|---|---|---|---|---|---|
| K0 | PASS control | `Total Time Elapsed` over `wait(1)` | 0.9..1.1 | 1.01 | the probe works; T1 base |
| K1 | PASS | `seconds_left()` right after `start(1)`/`start(3)`, 60 ticks running | 0 of 120 off | 0 | T3 in game (the phase-2 fix, never read in game directly) |
| K2 | PASS | seconds_left at 1 s ± 1..3 ticks, and at 0.0005 s (0 while running) | 0 of 7 off | 0 | T3, T4 |
| K3 | PASS | running a tick before the end; done two ticks after; the end tick shown | before True, after True | end False | T5; the game's tick (0.016 s assumed, `world.match-time-tick`) |
| K4 | INFO | `remaining()` after `extend(3)` half a second past the end | 0 stays done, ~2.75 revived | 2.74 | Q-T2 (same code in game; a control of the clock) |
| K5 | INFO | wrap, snap, inverse_lerp with a divisor of 0; percent of 0 | 0 if `x / 0` and `x % 0` are 0 | 0 0 0 0 | Q-M3 (ledger has no row) |
| K6 | INFO | `Cooldown::fraction(0)` | 0 if `x / 0` is 0 | 0 | Q-C2 |
| K7 | INFO | `sign` of 1e-6, 1e-5, 2e-5 | 0, 0, 1 if the order band is 1.1e-5 | 0 0 1 | Q-M5; num.order-tolerance |
| K8 | INFO | `Total Time Elapsed` in the first rule | small (game start) | 0 | Q-T3 |
| K9 | by eye | `Countdown::show` of 5 s at the top | 5 4 3 2 1 0, never 6 | | T8 |
| K10 | by eye | `Cooldown::show_bar`: press Ability 1 | empties, refills over 6 s | | C5 |

Report code bits: K0 1, K1 2, K2 4, K3 8.

## S2 `std-zone` (s2-std-zone.ow): zone and players with two dummy bots

Stand on open, flat ground. Two Ana bots on the other team, 3 m and 15 m away.
Every geometry row compares with the distance the game reports after the bots
settle, so the map's floor cannot decide a row.

| Row | Kind | What it reads | Expected (docs) | Sim | Settles |
|---|---|---|---|---|---|
| Z0 | PASS control | both bots made | 2 of 2 | 2 | the paste works |
| Z1 | PASS | `contains(near)` with radius = its distance + 0.5 m, then - 0.5 m | True, False | True, False | Z2 in game |
| Z2 | PASS | `holders(bot team)` with the near bot inside, alive | 1 | 1 | Z3 |
| Z2 | INFO | holders in the kill tick | 0 at once, 1 a tick later | 0 | when `All Living Players` drops the dead |
| Z2 | INFO | `contains(dead bot)` 0.5 s later | True if position only | True | Q-Z2 |
| Z3 | INFO | `nearest_enemy(host)` with the near bot dead | 2 per docs; 1 = the defect | 1 | Q-P1 in game through std (G6 measured the builtin) |
| Z4 | PASS | `living_enemies(host)` after the kill | enemies before - 1 | | P2 |
| Z5 | PASS (or "not decided" if other enemies) | `last_alive(far)`, then `team_wiped` | True, True | (not decided under `bots`) | P3 |
| Z6 | PASS | a box around the host; one beside it | True, False | True, False | Z6 |

Report code bits: Z0 1, Z1 2 and 4, Z2 8, Z4 16, Z5 32, Z6 64.

## Not on these sheets, and why

* The 32,768 s clock limit (timer.md): nine hours of play.
* Text and entity caps for `show`: derived from the measured caps (C1, C2)
  and checked in the simulator (`limit_s1_*`, `limit_s2_*`); a paste would
  repeat P1/E2 of lib-qual.
* `cond.sampled` (zone conditions start late): already contradicted in game
  (A20); the flagship plan measures its effect on a real mode.
* Free-for-all behaviour of `held_by_one` and `living_enemies` (Q-Z4, Q-P2):
  needs a free-for-all mode and an answer to the question first.
* A human player leaving (C31): needs a second human.
