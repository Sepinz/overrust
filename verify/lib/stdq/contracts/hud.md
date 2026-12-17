# Contract: `std::hud`

Candidate: rc5-docs dec9ee20, `std/hud.ovr` (44 lines), docs
`docs/std.md#stdmod-hud`. Status words as in timer.md.

## What it promises

| Row | Promise | Status | Checked by |
|---|---|---|---|
| H1 | `team_scores()`: the two teams' scores, top, for everyone (`3 - 1`) | documented; reads the game's `Team Score`, not a mode's own scores (friction F5) | interaction I1 (one text) |
| H2 | `players_alive()`: living players per team, top (`4 v 2`) | documented | (compiled output only) |
| H3 | `match_time()`: "the match clock, in whole seconds" | **docs and code differ**: it shows `Total Time Elapsed` rounded down, not the game's `Match Time` (which counts down, `world.match-time`) | Q-H1 |
| S1 | Each call creates one HUD text, re-evaluated, never freed, no handle | std-costs.md; compiled | `limit_s1_hud_*` at 125..128 texts |

## Limits, resources, failure

One text slot per call, for the rest of the match; at the text cap nothing is
made and nothing reported (`limit_s1_*`). 9-15 elements per call. Calling one
from a rule that runs more than once piles texts up (W0605 says so). Two teams
only.

## Questions for Session 1

Q-H1, Q-T1 (the shared "no handle" question) (QUESTIONS.md).
