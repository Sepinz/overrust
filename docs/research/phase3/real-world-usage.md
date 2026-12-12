# Phase III survey: what real Workshop modes do

_2026-12-12. Statistical, black-box analysis of licensed projects: counts of
identifiers and patterns only, no code reproduced. OverPy's own repository
(feature tests and compiler source) is excluded._

## Corpus

- **OverPy public corpus**: 18 measured projects of the 19 in
  `bench/opy_corpus.tsv` (pinned commits, licences Apache-2.0, BSD-2-Clause,
  GPL-3.0, MIT, Unlicense, CC0-1.0, licence-file hashes; verified with
  `bench/opy_corpus.py --verify`). About 183k non-comment `.opy` lines after
  removing duplicate files; 75 programs by main file.
- `Bluscream/ow-rules` (Unlicense): the only raw `.ow` source (4 files).
- OverRust's own files are not evidence.

About 14 independent lineages: five projects share one hero-rework template.

## Method

Per project, unique `.opy` files (SHA-1 de-duplicated), comments and strings
stripped. Identifiers are mapped to catalog elements through
`catalog/overpy.tsv`; `.ow` through `catalog/actions.def`/`values.def`.
OverPy syntax (HUD aliases, comprehensions, `sorted`, `.format`, `l"..."`,
`#!define`) is counted by regex. Patterns are keyword + API co-occurrence;
sizes are upper bounds from matching rule/def blocks. Pain signals: comment
grep, normalised near-duplicate rule hashing, variable counts. The one-off
scripts should become `bench/corpus_usage.py` (after Session 2's baseline
work in `bench/` is done).

## Most-used elements (projects using, of 18–19)

| Domain | Elements |
|---|---|
| Player state / geometry | event_player 19, vector 17, position_of 16, eye_position 15, direction_towards 15, distance_between 14, facing_direction_of 14, is_alive 13, is_on_ground 12, team_of 11, health 11, nearest_walkable_position 11, players_within_radius 10, is_in_line_of_sight 10 |
| HUD / text | `.format()` 18, HUD text 17 (1,310 calls), small_message 16, create_in_world_text 15, custom_color 14, big_message 13, last_text_id 13, destroy_hud_text 12, progress bars 11 |
| Effects / entities | play_effect 15, create_effect 15, last_created_entity 15, destroy_effect 14, beams 10, icons 8 |
| Damage / heal | set_status 13, kill 12, set_damage_dealt/received 11, heal 11, add_health_pool 11, set_max_health 11, resurrect 11, damage 10, set_knockback_received 10 |
| Hero kit / input | is_button_held 17, `Button.*` 18 (7,499 uses), set_ability_cooldown 13, set_ultimate_charge 13, disallow/allow_button 12, press_button 12, set_ability_1/2_enabled 11/12, set_player_allowed_heroes 10 |
| Movement | apply_impulse 13, teleport 13, set_move_speed 11, set_gravity 10, start_facing 10, start_scaling_player 10, set_slow_motion 10 |
| Match flow | set_match_time 15, has_spawned 15, disable_inspector_recording 13, disable_built_in_completion 12, disable_game_mode_hud 11 |
| Flow / data | wait 18, abort 15, wait_until 14, async 14, count_of 15, filter/map comprehensions 15, random 14, `sorted` 11 |
| Bots / server | create_dummy_bot 13, server_load 11 |
| Localisation | `l"..."` 7, translations 3 |

## Hand-built patterns (candidate libraries)

| Library | Projects (of 18) | Typical size (upper bound) | std today |
|---|---|---|---|
| entity (effect/text/icon handles, pools, cleanup) | 15 keep handles, 11 in arrays | 250–550 lines | none |
| modifiers (stacking damage/heal/knockback multipliers, statuses) | 14 | ~630 | none |
| kit (abilities, cooldowns, ult charge, button locks, hero switch, role lock) | 14 (mostly rework mods) | ~1,300 | `Cooldown` partly |
| ui (screen-space text, aligned HUD columns, bars, stat lines) | 14 / 17 / 11 | 120–200 per program | 3 fixed HUDs, `show_bar` |
| health (custom pools, rescaling, packs) | 11 native, 10 custom | 31–96-line modules in 5 | none |
| motion (dashes, knockback, gravity, scaling) | 15 | ~500 | `vec` geometry only |
| load (server-load guard, slow-motion fallback, throttled spawns) | 11 | ~60; shared 17-line guard in 5 | none |
| bot (dummies, AI forcing, respawn) | 13 / 12 | 25 median, up to 1,500 | none |
| stats / leaderboard | 13 / 11 | ~700 | `array` only |
| shop / currency | 13 (noisy keyword) | ~470 | none |
| spawn | 13 | ~200 | none |
| timer | 14 / 11 / 11 | — | mostly covered |
| projectile | 12 (7 native) | ~120 | none |
| menu | 7 | ~690 | none |
| zone / objective | 8 | ~160 | covered |
| round | 5 | ~80 | covered |
| i18n | 7 / 3 | — | `tr!` |
| pack (encoded data) | 6 | ~900 | `compressed` |
| path (navigation) | 3 | ~1,700 | none |

## Pain signals

- **Variable pressure**: one project 127 globals plus 174 `#!define` slot
  aliases; others declare 138/195, 266/294, 124/174 (unions across a
  project's programs). Points to a compiler feature (overlay/packing).
- **Server load**: read in 11 projects; a slow-motion guard shared by 5.
- **Element budget**: `#!debugElementCount` in 2; manual expression caching.
- **Workarounds**: 73 comments (spectator-slot bug, native UI workaround).
- **Macros instead of functions**: 6,584 `#!define`s, 319 with parameters,
  in 11–13 projects: the strongest signal for reusable typed helpers.
- **Duplicated rules are rare** (2.5% of 3,973 blocks); **huge rules** exist
  (64 blocks ≥100 lines, the largest 1,200–1,700).

## Caveats

Template lineage inflates kit, health and modifiers; 6 of 18 are balance or
rework mods. Only OSI-licensed OverPy projects on GitHub: large, team-built
and PvE modes are over-represented; nothing from workshop.codes, OSTW or
small casual modes. Keyword heuristics over- and under-count; sizes are upper
bounds.

**Ranking by projects using, then lineages:** entity, ui, modifiers, health,
load lead (11–15 projects each, nothing in std). Kit is as broad but mostly
from rework mods. timer, zone and round exist and need examples. Variable
pressure and macro use point to compiler features rather than libraries.
