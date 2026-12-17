# Contract: `std::players`

Candidate: rc5-docs dec9ee20, `std/players.ovr` (51 lines), docs
`docs/std.md#stdmod-players`. Status words as in timer.md.

## What it promises

| Row | Promise | Status | Checked by |
|---|---|---|---|
| P1 | `nearest_enemy(p)`: "the living enemy nearest to `p`, or `null` when there is none" | **DEFECT**: the body is `Closest Player To`, which counts dead players (ledger `world.nearest-player`, geometry G6, **measured**). The simulator agrees with the game: with the nearer enemy dead, it returns the dead one; with every enemy dead it returns a dead one, not null | `limit_p1_*` (fail); `repros/nearest_enemy_dead.ovr`; S2 Z3 repeats it in game through std |
| P2 | `living_enemies(p)`, `living_allies(p)` (`p` left out) | documented | `limit_p2_*`; interaction I5; S2 Z4 |
| P3 | `last_alive(p)`; `team_wiped(team)`: every player dead, and the team has players | documented | `limit_p3_*` (2, 1, 0 living; empty team) |
| P4 | `enemies_near(p, r)`, `allies_near(p, r)`: living, within `r`, `r` included | documented ("within"); `<=` in the code | `limit_p4_*` (±1..3 cm), `probe_p4_*_exact` |
| P5 | `random_living(team)`: a random living player, or null | documented | `limit_p5_*`, `limit_p3_empty_team_not_wiped` |
| P6 | `health_percent(p)`: whole-number percentage | documented; rounding to nearest (code), halves not documented | `probe_p6_*` (Q-P3) |

## Limits

* "Enemy" is "the other team" (`Opposite Team Of(Team Of(p))`): in a
  free-for-all mode it is not defined by the docs (Q-P2).
* Distances are 3D (`Distance Between`), like `std::zone` (Q-Z1).

## Resource use

No variables, no texts, no entities; 4-18 elements per call, and an argument
expression is evaluated as often as the table says (std-costs.md: `allies_near`
reads `p` three times).

## Failure behaviour

Nothing is refused. `nearest_enemy` can return a dead player (P1).

## Questions for Session 1

Q-P1 (the defect: fix the body or the docs), Q-P2, Q-P3 (QUESTIONS.md).
