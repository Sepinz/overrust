# Contract: `std::zone` (Circle, Box)

Candidate: rc5-docs dec9ee20, `std/zone.ovr` (70 lines), docs
`docs/std.md#stdmod-zone`, friction log F3, F4, F7. Status words as in timer.md.

## What it promises

| Row | Promise | Status | Checked by |
|---|---|---|---|
| Z1 | `Circle`: "a circle on the ground: who stands within `radius` of `center`" | **docs and code differ**: the code takes the 3D distance (`Distance Between`), so the zone is a sphere; a player 6 m straight above the center of a 5 m circle is outside (sim). On sloped or stepped ground, height decides membership | props use the circle's own height only; `probe_z1_*` (does not hold); Q-Z1 |
| Z2 | `contains(p)`: within the radius, the radius included (`<=`) | code; "within" in the docs. Note the game's own `Players Within Radius` leaves out a player exactly at the radius (world.within-radius, measured G5): std differs from it on purpose or not (Q-Z3) | `limit_z2_*` (±1..3 cm, ±1..3 m); `probe_z2_*_exact` (included, sim); S2 Z1 |
| Z3 | `players(team)`, `holders(team)`: the **living** players of `team` inside | documented | `limit_z3_dead_not_holder`; props; S2 Z2 |
| Z3b | `contains(p)` of a dead player | **not documented**: true when the body is inside (sim), unlike `holders` | `probe_z3_*` (Q-Z2); S2 Z2 INFO |
| Z4 | `held_by_one()`: exactly one team has living players inside | documented; the code reads Team 1 and Team 2 only | `limit_z4_*` for 0/0, 1/0, 0/1, 1/1, 3/0, 2/3; Q-Z4 for free-for-all |
| Z5 | `Box::between(a, b)`: corners in any order | documented | `limit_z5_*`; props |
| Z6 | `Box::contains(p)`: inside, faces included (`>=`, `<=`) | code ("inside" in the docs) | `limit_z6_*` (±1..3 cm per axis), `probe_z6_*_exact` (included, sim); S2 Z6 |
| Z7 | Radius 0, negative radius | **not documented**: 0 contains a player exactly at the center, negative contains nobody (sim) | `probe_z7_*` |
| Z8 | `holders(Team::AllTeams)` counts both teams | code | `probe_z8_*` |
| Z9 | `Circle::show(color)`: a ring for everyone, following the circle's center and radius | documented; reevaluation is Visible To, Position and Radius (compiled output) | compiled output; interaction (ring) |
| S2 | `Circle::show` takes one entity slot per call, never freed, no handle; at the entity cap it makes nothing and reports nothing | std-costs.md; sim | `limit_s2_circle_show_*` at 125..128 |

## Limits

* **Conditions are sampled in game.** A rule whose condition reads
  `contains`/`holders` reads `Position Of`; the ledger row `cond.sampled` is
  **contradicted** (check A20: the game saw 0.24 of 330 rises in their tick).
  So a rule on `hill.contains(event_player())` can start ticks late in game
  while the simulator starts it at once. Every interaction test that relies on
  it says so (`rests_on: cond.sampled (contradicted)`). Not in the docs: Q-Z5.
* `held_by_one()` reads two filtered arrays of all living players each time:
  38 elements and two passes over the lobby (std-costs.md); in a condition it
  is re-checked every tick (positions are volatile).
* Two teams only (Z4).

## Resource use

`Circle`: 2 variables (center, radius) where declared, even when the radius is
a constant (friction F3). `Box`: 2 (lo, hi). `show`: 1 entity slot per call,
never freed by the library, no handle returned (friction F4); at the entity
cap it makes nothing and reports nothing (`limit_s2_*` at 125..128).
Elements per call: std-costs.md (Box::contains 56, it reads `p` six times).

## Failure behaviour

No call refuses an argument. A circle with a negative radius is empty; a
`Box::between` of equal corners is a point. `show` at the cap is silent.

## Questions for Session 1

Q-Z1, Q-Z2, Q-Z3, Q-Z4, Q-Z5, Q-Z6 (QUESTIONS.md).
