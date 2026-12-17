# Contract: `std::math`, `std::vec`, `std::array`

Candidate: rc5-docs dec9ee20, `std/math.ovr`, `std/vec.ovr`, `std/array.ovr`,
docs `docs/std.md`. All functions are inlined; math's "fold to a number when
the arguments are constants" is a promise checked against the simulator's
run-time result. Status words as in timer.md. Reference values: `refs.py`,
written from these rows.

## std::math

| Row | Promise | Status | Checked by |
|---|---|---|---|
| M1 | `clamp(x, lo, hi)`: `x` kept between `lo` and `hi` | documented for `lo <= hi`; `lo > hi` gives `hi` (sim, code `min(max(x, lo), hi)`) | props; `probe_m1_*` (Q-M1) |
| M2 | `lerp(a, b, t)` | documented | props (t in -1..2) |
| M3 | `inverse_lerp(a, b, x)`: 0 at `a`, 1 at `b` | documented for `a != b`; `a == b` divides by 0: sim 0, game unknown | props; `probe_m3_*`; S1 K5 (Q-M3) |
| M4 | `remap(x, a, b, c, d)` | as M3 | props; `probe_m4_*` |
| M5 | `approach(x, target, amount)`: towards `target` by at most `amount`, never past it | documented for `amount >= 0`; a negative amount moves **away** (sim: `approach(0, 10, -1)` is -1) | props; `probe_m5_*` (Q-M2) |
| M6 | `wrap(x, n)`: into `0..n`, also for negative `x` | documented for `n > 0`; `n < 0` gives `(n, 0]`, `n = 0` gives 0 (sim; `x % 0` not in the ledger) | props; `probe_m6_*`; S1 K5 (Q-M3) |
| M7 | `sign(x)`: -1, 0 or 1 | documented; for `|x|` up to about 1e-5 it reads 0, because `<` and `>` use the `==` band (`num.order-tolerance`, derived; band `num.eq-tolerance`, unknown) | props (`|x| > 0.01`); `probe_m7_*` (1e-6, 1e-5: 0; 2e-5: 1); S1 K7 (Q-M5) |
| M8 | `snap(x, amount)`: nearest multiple | documented; halves round away from zero (sim, `Round To Integer`), `amount = 0` gives 0 | props (no ties); `probe_m8_*` (Q-M4) |
| M9 | `percent(part, whole)`: whole-number percentage; 0 when `whole` is 0 | documented | props; `limit_m9_*` |
| M10 | `between(x, lo, hi)`: both ends included | documented | props |
| M11 | A call with constant arguments folds to the value the run-time call gives | documented ("folds to a number"); folding stops above 1e8 (N4) | props (every case twice: literal and variable); `limit_m11_*` at 1e8 ± 1..3 32-bit steps |

## std::vec

| Row | Promise | Status | Checked by |
|---|---|---|---|
| V1 | `flat(v)`: height 0 | documented | props |
| V2 | `flat_distance(a, b)` | documented | props |
| V3 | `flat_direction(a, b)`: direction along the ground | documented; for points on one vertical line it is (0, 0, 0) (sim) | props; `probe_v3_*` (Q-V1) |
| V4 | `midpoint(a, b)` | documented | props |
| V5 | `within(p, c, r)`: within `r`, `r` included | code `<=` | props; `limit_v5_*` ±1..3 cm, `probe_v5_*_exact` |
| V6 | `in_box(p, lo, hi)`: `lo` the smaller on every axis, faces included | documented | props |
| V7 | `rotate_y(v, degrees)`: turned around the vertical axis | documented without a direction; height and ground length are kept, the turn is `|degrees|` (props). **Its direction is opposite to `on_circle`'s**: `rotate_y((1,0,0), 90)` is (0,0,-1), `on_circle(0, 1, 90)` is (0,0,1) | props (convention-free); `probe_v7_*` (does not hold, Q-V2) |
| V8 | `on_circle(c, r, degrees)`: on the circle at that angle | documented; same height as `c`, distance `|r|` | props |

## std::array

| Row | Promise | Status | Checked by |
|---|---|---|---|
| A1 | `count_where`, `any_where`, `all_where` (true for empty), `sum_by` (0 for empty) | documented | props (lengths 0..30); `limit_a1_*` (0..3) |
| A2 | Arrays longer than the game's 1000 | **not documented**: an array never holds more than 1000 (`sim.array-len`), so `sum_by` of 1001 ones is 1000 | `probe_a2_*` 997..1003 (Q-A1) |

`sum_by` is a loop: 3 variables and 21 elements per call, and it cannot sit
in a rule condition; the others are single values (std-costs.md).

## Failure behaviour

Nothing is refused. Division by zero (M3, M4, M6, M8, timer C4) gives 0 in the
simulator; in game it is not in the ledger (S1 K5, K6).

## Questions for Session 1

Q-M1 to Q-M5, Q-V1, Q-V2, Q-A1 (QUESTIONS.md).
