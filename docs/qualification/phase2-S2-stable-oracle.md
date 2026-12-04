# Qualification: Phase II S2, stable oracle values and oracle lists

_2026-12-04, branch `p2s/stable-oracle`, rebased onto phase2/main
9af5471 (E3 inlined rules; its compiled output is unchanged and it
changes nothing under `sim/`; the simulator base measured against is
98fdc80). Fourth round, after the review of ca98e36 (H1, M2 to M6 and
the low findings, answered under "Reviews"). S2's "stable oracle
values" and "oracle lists keep their length" of
[docs/design/simulator-fidelity.md](../design/simulator-fidelity.md)._

Round 2 fixed findings one at a time; round 3 replaced that design.
Every held value is audited against every action that can change it,
and the state it depends on is kept explicitly, scoped to the value,
the player, the variant and the entity (`sim/held.rs`, with the audit
in `sim/held_audit.rs` and the derivations in `sim/held_derive.rs`).
Round 4 makes the audit exhaustive (every catalog action is either in
it or in a reviewed group with a reason, and a test fails on any
other) and tests it through the simulator's own action path in three
worlds, not through the held state alone.

## Classes: how long a draw holds

A value the simulator does not compute gets a stand-in drawn from a hash
of the value, its arguments and the seed (`Sim::oracle_typed`). Before,
the tick and the event player were hashed too, so every stand-in changed
every tick: `Current Map` was another map each tick. Now each of the 107
oracle values has a class (`sim/oracle.rs`, listed in
[docs/fidelity.md](../fidelity.md)):

| Class | Values | Holds | On-change |
|---|---|---|---|
| static | 16: map, mode, slot counts, hero lists, icons, the angle values of a direction, `Nearest Walkable Position`, `Spawn Points`; no action changes them | the run | stable (volatile with a vector parameter) |
| per player | 3: `Max Health Of Type`, `Max Ammo`, `Allowed Heroes` | for each player and the hero played, until the held state changes | volatile |
| not while the game is in progress | 5: setup, assembling heroes, waiting for players, between rounds, match complete | false throughout | event |
| the match | 12: the round, objectives, sides, flags, control mode, sudden death | the run, until an action draws it again | volatile |
| slow | 11: statistics and counts, statuses, `Weapon`, duplication, `Is Portrait On Fire`, `Entity Exists` | 312 ticks (about 5 s), each value at its own tick, unless the held state sets, settles or derives it | volatile |
| per tick | 60: positions, facing, movement, input, health, ammo, charge, time, load | one tick, as before | volatile |

`Is Hero Being Played` and `Assist Count` are no longer stand-ins: the
first is read from the heroes the players play, the second counts the
assists started and not stopped (`entities.rs`).

The phases are false because the simulator's `Is Game In Progress` is
always true and the documentation's match phases exclude one another;
that is read from the documentation, not measured.

## The held state (`sim/held.rs`)

Each of the 26 per-player, match and slow values has a spec:

* **What it is kept for**: each player it names, each entity, or the
  match; and each variant (a status, a clip, a health type).
* **The numbers a draw takes**: whole numbers for counts, `Max Ammo`,
  `Weapon`, `Match Round` and `Objective Index` (the bounds are
  arbitrary unless the definition gives them).
* **Whether it is kept per hero.**
* **Where it comes from**: drawn; derived from modelled state; or drawn
  together with the values it must agree with.

The audit (`CHANGES`, printed in `docs/fidelity.md`) lists every action
that changes a held value in game and what the simulator does:

| Change | Meaning | Actions |
|---|---|---|
| sets | the value the action gives, for the players and the variant it names, for as long as the action says | `Set Max Ammo` and `Set Weapon` (until the hero changes), `Set Player Allowed Heroes`, `Reset Player Hero Availability`, `Set Status` (true for its seconds, then false), `Clear Status` (false until set again) |
| drawn again | the result is not known; that value, for the players named or the match, gets a new draw | the declare actions, `Go To Assemble Heroes`, `Restart Match`, `Start Game Mode`, `Return To Lobby` (the round, objectives, sides, flags); `Move Player To Team` (the flag: who carries it, whether it is at base) |
| follows modelled state | the value is derived from state the action changes | `Set Max Health`, forcing a hero in the scripted world, creating and destroying dummy bots where bots exist; `Damage`, `Heal` and `Kill` (the counts and statistics, through the world's damage, healing and deaths) |
| not followed | recorded as `ignored:<action>` in the ledger, with the reason | the health-pool actions, damage and healing over time, `Stop Forcing Player To Be Hero`, `Remove Player`, the counts on restart, the phases on every declare and restart action, `Set Player Allowed Heroes` leaving out the hero played |

The world's damage and healing (in the scripted world) and its deaths
reach the statistics of the players involved, and nothing else.

Every other catalog action is in one of twelve reviewed groups, each
with the reason it changes no held value (`REVIEWED`, printed in
`docs/fidelity.md`): control flow; variables; texts, effects and the
inspector; projectiles; health and life; damage modifiers and
environment credit; assists; movement; buttons and abilities; bot
names, preloading and respawning; what players see and hear; and the
mode's scoring, the match time and scores. Three of the reasons say
"not modelled": health and life, assists, and the mode's scoring and
match time. These are not the audit's "not followed" class. The
health-and-life and assist actions are run by the world and not
recorded as `ignored:`, since that would say the simulator skipped
state it keeps. In the scoring group, the four score actions are run
by the scripted world and recorded as ignored in the default and bot
worlds (`SCRIPTED_ONLY` in the fidelity table, which the sweep
checks); the match-time actions and the two scoring toggles are
neither run nor recorded. What is not modelled in every case is the
effect on a held value: a held value read after one is still
`oracle:<value>` in the ledger, and the match values hold until an
action in the audit draws them again.

Derived, and drawn together (each an assumption where marked):

* `Entity Exists`: a tracked entity exists until destroyed; a player
  while in the match; null never. An entity the simulator does not
  track gets one draw, held for the run.
* `Max Health of Type`: the world's `Max Health` split between health,
  armour and shields by a draw; the three add up to it (assumed: at
  least half is health).
* The counts: drawn at the start (none for a player who joins during
  the run), final blows no more than eliminations, plus the world's
  deaths (assumed: the credited player gets one elimination and one
  final blow). They never go down.
* `Player Stat` and `Player Hero Stat`: the counts for the count
  statistics; percentages 0 to 100; any other a whole number that only
  grows, by a drawn step, as the world's events involve the player
  (assumed). A hero's count is the player's count times a drawn share,
  rounded down; the shares of all heroes add up to one and are the same
  for each count, so a hero's final blows never exceed its
  eliminations and the heroes' counts add up to no more than the
  player's. The other statistics are independent draws: no relation
  between them (damage and healing, say) is claimed or enforced.
* Sides: one draw for the match; Team 2 has the other side of Team 1,
  or neither has one. `All Teams` is read as Team 1 (assumed).
* A flag: at base, carried, or neither; a carrier is a player of
  another team in the match, ranked by the draw with players present at
  the start first, so joining or leaving does not move the flag.
* Duplicating: only Echo duplicates, and never duplicates Echo.

Every counting mode applies the same actions, damage, healing and
deaths to the held state, so the modes draw the same.

## Tests

`sim/oracle_tests.rs`, `sim/held_audit.rs` and the unit tests of
`held.rs`:

* **The classification is exhaustive.** Every action of the catalog is
  in the audit or in exactly one reviewed group (each group carries
  its reason); a test fails on an action in neither, in both, or in two
  groups, and on a name that is not a catalog action.
* **Required invalidation and no cross-invalidation, through the
  simulator's path.** Each catalog action runs through
  `Sim::world_effects`, the code `exec` runs for a world action (the
  world, the held state, the ledger, the scripted world, the entities),
  in three worlds: the default players, the scripted world and a world
  with bots. The state is not fresh: before each action every player
  has a value set for each settable value (two `Max Ammo` clips, a
  weapon, a status set and one cleared, allowed heroes), two players
  have changed hero, one death is counted and a bot has joined. The
  action's player arguments name players 1, 2 and 3 in turn, so
  player 0 is never named and must be untouched. Each value is probed
  in two variants. Before and after, every held value is read for
  every player, each team and the `Entity Exists` of each player, and
  the whole held state (set values, draw counts per variant, counts,
  hero changes, joined bots) is compared. An action that sets must
  give the value it sets in its own variant and leave the others; one
  that draws again must draw exactly once, for the whole value, never
  for one variant; one that follows modelled state may move only the
  values of the players it names or the match, by bounded steps (a
  death counts once, for the victim; an elimination and a final blow
  once each, for the killer), and in the scripted world must move one;
  every other value of every player must keep its draw, with nothing
  drawn again. Where the ledger records the
  action as ignored, the audit must say "not followed" or the action
  must be one the fidelity table ignores; and every "not followed"
  action must be recorded as ignored.
* **Scoping:** setting one clip or status leaves the others; damage
  leaves `Max Ammo` and the counts and draws only the two players'
  statistics; a death counts for the victim and the killer only;
  removing one player's health pools leaves another's.
* **Lifecycle:** destroyed entities no longer exist; an untracked
  entity does not flip; a value set for a hero ends when the hero
  changes, even back to the same hero; a status ends with its duration
  and is then false; a cleared status stays clear past every slow
  draw; the match values hold for the run until an action draws them.
* **Consistency over 64 seeds and four slow draws:** no team on offense
  and defense at once, a carried flag has a carrier of another team,
  final blows never exceed eliminations, only Echo duplicates; a bot
  joining leaves the carrier; statistics agree with the counts and only
  grow; a bot that joins starts with none. Over 48 seeds, moving a
  player to a team draws the flag again and its carrier is still of
  another team. A hero's counts keep final blows within eliminations,
  and the heroes' counts add up to no more than the player's.
* **Uncertainty is recorded:** declaring a result, allowed heroes
  without the hero played, stopping a forced hero.
* **Modes:** a program that sets, kills, declares and watches a
  condition on held values ends alike under every counting mode.

The tests were checked by planting faults and seeing them fail. In
rounds 3 and 4 that was done by hand and not kept. From round 5 the
planted faults are a script in the evidence (`plant/plant.py`): each
fault is a one-line change to the simulator, and the table it writes
(`plant/faults.tsv`, reproduced in the round-5 section below) gives
the line and the tests that fail on it.

## Decisions

* **One spec per value, not families.** Round 2 grouped values in nine
  families with shared counters; a setter for one value of a family
  redrew the others. Now each value, variant and player has its own
  state.
* **Set, redraw, derive or record.** An action whose result is given
  sets it; one whose result is not known redraws it, which is itself a
  stand-in recorded as `oracle:<value>`; one the simulator cannot
  follow is recorded as ignored rather than given an invented
  transition.
* **Phases follow `Is Game In Progress`**, as in round 2.
* **The match holds.** Its values change in game through actions the
  audit draws again and through play the simulator does not model, so
  they hold for the run rather than move every 312 ticks (round 4).
* **A status cleared or lapsed is false**, not drawn again: whether
  play gives it back is not established, and a value that came back by
  itself would contradict the action the program just ran (round 4).
* **No in-game row.** Every derivation above rests on the documentation
  or is marked assumed.

## Reviews, and what changed

Review of bc42eac:

| Finding | Round 3 |
|---|---|
| R1: one setter counter per player leaked across values | each value has its own state per player and variant; tested for every audited action against every held value of every player |
| R2: `Remove Health Pool From Player` redrew every player | the health-pool actions no longer redraw: `Max Health of Type` is derived from the world's `Max Health`, which ignores pools; recorded as ignored. `Remove All Health Pools From Player` removes only the named players' pools (tested) |
| R3: slow values ignored the actions that set them | statuses, `Max Ammo`, allowed heroes are set; `Weapon` and the match values are drawn again; counts and statistics follow the world's deaths, damage and healing (tested) |
| R4: declare actions not followed | the match values are drawn again; the phases are not followed and recorded as ignored |
| R5: run counts for programs 0 and 1 | in the base both overran in brawl at tick 281 (work limit); now all four brawl runs end. `Max Health Of Type` is derived from the world's maximum, and the rule's own pool actions no longer draw it again. How each run leaves the loop was not traced further |
| R6: do the counting modes agree? | the held state is changed only where every mode runs; a test runs a watched condition under all three modes; on the corpus, both modes end alike in each of the 396 worlds run under both, the 14 changed ones included |

Two independent reviews of this round's code before submission
(00bda56 and 245ae7c, now fbe22d1 and 396188b) found, and round 3 fixes: counts drawn again at
each slow draw; bots not counted; damage and healing not reaching
statistics; every player's pools removed at once; a set maximum
surviving a hero change and back; over-invalidation across variants;
values drawn together disagreeing (offense and defense, a flag carrier
on the same team, non-Echo duplicating, final blows above
eliminations, two teams both on offense); a carrier moved by unrelated
joins; `Stop Forcing Player To Be Hero` claimed but not modelled;
dummy bots and projectiles flipping existence at slow draws;
`Player Stat` disagreeing with the counts and going down; a bot joining
with drawn counts; hash collisions between redraw counts; name lookups
on the hot path.

Review of ca98e36 (round 3):

| Finding | Round 4 |
|---|---|
| H1: the audit tests called only the held state, so they checked the table against itself | every catalog action is classified, in the audit or in one reviewed group with its reason (a test fails on any other); the cross-invalidation test runs each action through `Sim::world_effects`, the path `exec` takes, in three worlds, and reads every held value of every player, each team and each player's existence before and after |
| M2: `Move Player To Team` missing (a carrier moved to the flag's team kept the flag); scoring actions unlisted | `Move Player To Team` draws the flag again, and the carrier is of another team (tested over 48 seeds); the scoring, match time and score actions are a reviewed group (not modelled; see round 5 for what is recorded as ignored) |
| M3: match values changed every 312 ticks | a class of their own: held for the run until an action in the audit draws them again (tested) |
| M4: `Clear Status` held only until the next slow draw; a lapsed `Set Status` was drawn again | `Clear Status` holds until set again; a status that ran its seconds is false (both tested past several slow draws) |
| M5: trace every changed ending; "6 runs" in round 2 and "4 brawl runs" in round 3 | each ending is traced below, measured with a scratch observer (kept in the evidence). Round 2 counted three worlds of programs 0 and 1 (0 brawl, 1 brawl, 0 full; 6 runs); in round 3 program 0 full ended as in the base again, leaving two worlds (4 runs) |
| M6: a hero's final blows above its eliminations, the heroes' sum above the player's | a hero's count is the player's count times a share; the shares add up to one and are the same for each count (tested). The other statistics are independent draws, and the note no longer claims a relation between them |
| Low: `Set Weapon` drew again | it sets the weapon given, until the hero changes |
| Low: a list allocated on every read | the players a held value names go in a buffer the simulator keeps, taken only for held values; other reads touch nothing |
| Low: the flag group costs a pass over the players per read | kept: the pass is over the world's players, which the configuration bounds at 255 (a bot takes a slot only up to 12 per team, 24 in all), and the speed A/B below includes the pass. (Round 4 said "at most 12 players"; that was wrong, see round 5) |
| Low: the entity table grows | documented in `entities.rs`: one flag or handle per object made, bounded by the action and work limits |

Review of 6cfa5a3 (round 4):

| Finding | Round 5 |
|---|---|
| 1: the sweep starts from a fresh state | before each action every player has a value set for each settable value (two `Max Ammo` clips, a weapon, a status set and one cleared, allowed heroes), two players have changed hero, a death is counted and a bot has joined; the whole held state is compared before and after |
| 2: every player argument is player 1 | player arguments name players 1, 2 and 3 in turn; player 0 is never named, so it must be untouched, and a value set for one named player must not reach another |
| 3: derived rows need only move something | each change of the held state must be allowed by a row and bounded: a death counts once, for the victim; an elimination and a final blow once each, for the killer; a hero change once, for the player named; a joined bot only for a player past the configured ones; counts never go down |
| 4: `redrawn` read only at the whole value | every value is probed in two variants, and every draw count (per value, scope and variant) is compared: a draw again must be +1 for the whole value, never a variant |
| 5: the "not modelled" groups are not recorded as ignored | reworded, not recorded: the world runs the health-and-life and assist actions, so `ignored:` would say the simulator skipped state it keeps. Of the scoring group, the score actions are run by the scripted world and recorded as ignored in the other two (`SCRIPTED_ONLY`); the match-time actions and scoring toggles are neither run nor recorded (round 5's first wording said the scripted world kept them all; corrected after review). Each reason says that a held value read after one is still `oracle:<value>` |
| 6: "at most 12 players" | wrong: the configuration allows 255 players; bots take slots only up to 12 per team. Corrected above |
| 6: the planted-fault claim has no artifact | the faults are a script with its table in the evidence (below) |
| 6: program 27's "random stream consumed by different paths" | read, not measured: a held read takes no random draw, so the divergence is control flow before the draw; the first differing branch was not traced. Reworded here and in the design section |
| 7: `Max Health Of Type` with a fractional maximum can miss `==` | the sum may differ by a rounding step, far inside the band of `==`; tested for fractional maximums |
| 7: the held keys grow with numeric variant arguments | recorded under limitations: one entry per value, player and variant, bounded by the action and work limits |

Review of 6fc2da4 (round 5, first commit):

| Finding | Round 5 |
|---|---|
| HIGH: the sweep no longer required a draw again (the old `redrawn == 1` was dropped; the snapshot rule only allowed one) | each probe of a value a row draws again must find it drawn again exactly once more, for the whole value; the planted fault "a redraw is skipped" fails it |
| MEDIUM: the scoring group's reason was wrong for two worlds | the score actions are recorded as ignored in the default and bot worlds (`SCRIPTED_ONLY`); the match-time actions and scoring toggles are neither run nor recorded. The reason, `docs/fidelity.md` and this note say so |
| LOW: no row reaches the per-player branch of a draw again | removed; a test requires every row that draws again to be of a match value. The planted fault on that branch (the one fault that passed) went with it |
| LOW: final blows moved without a derived row | a kill must have derived rows for eliminations and final blows |
| LOW: the order the fractional test adds the parts | the simulator never adds them; a program may in any order, so all six orders are checked |

Planted faults (`plant/plant.py` in the evidence; `plant/faults.tsv` has
each changed line in full). Each is one line changed in the simulator;
the held tests are run and the failing ones recorded:

| Fault | File | Tests that fail |
|---|---|---|
| force hero changes every player | `script.rs` | `every_action_moves_only_what_the_audit_says_in_every_world` |
| set max ammo clobbers the next player | `held.rs` | `every_action_moves_only_what_the_audit_says_in_every_world`, `set_values_are_exact_for_the_player_and_variant` |
| a death counted twice | `world.rs` | `a_bots_death_is_counted`, `counts_follow_the_worlds_deaths_and_stay_whole`, `every_action_moves_only_what_the_audit_says_in_every_world` |
| a set draws another variant again | `held.rs` | `every_action_moves_only_what_the_audit_says_in_every_world` |
| a redraw is skipped | `held.rs` | `a_team_move_draws_the_flags_again_and_carriers_stay_apart`, `every_action_moves_only_what_the_audit_says_in_every_world`, `the_match_holds_until_an_action_changes_it` |
| a match redraw also draws a variant again | `held.rs` | `every_action_moves_only_what_the_audit_says_in_every_world` |
| damage draws a third players statistics | `script.rs` | `damage_draws_statistics_and_nothing_else`, `every_action_moves_only_what_the_audit_says_in_every_world` |
| a kill credits another player | `held.rs` | `a_dead_or_new_player_is_counted`, `a_death_counts_for_the_victim_and_the_killer_only`, `counts_follow_the_worlds_deaths_and_stay_whole`, `every_action_moves_only_what_the_audit_says_in_every_world` |
| no audit row for damage | `held_audit.rs` | `every_catalog_action_is_audited_or_reviewed_once`, `every_action_moves_only_what_the_audit_says_in_every_world` |
| no audit row for a team move | `held_audit.rs` | `a_team_move_draws_the_flags_again_and_carriers_stay_apart`, `every_action_moves_only_what_the_audit_says_in_every_world` |
| a hero change does not end a set value | `held.rs` | `a_maximum_set_for_one_hero_does_not_carry_to_another`, `forcing_a_hero_ends_what_was_set_for_the_old_one` |
| a lapsed status is drawn again | `held.rs` | `a_status_ends_with_its_duration` |

## Limitations (behaviour not established)

Recorded here rather than modelled:

* A status cleared, or set and lapsed, stays false until set again;
  play can apply statuses in game.
* The match values are drawn again after a declare action, so `Match
  Round` may go down; what a round victory does to the round is not
  measured.
* `Kill`, `Respawn` and `Resurrect` do not clear statuses, `Max Ammo`
  or duplication.
* The scoring, match time and score actions do not move the round, the
  objectives or the sides; `Go To Assemble Heroes` and `Restart Match`
  do not reset allowed heroes or heroes; `Set Weapon` does not touch
  ammunition.
* `Is Portrait On Fire` is drawn, though deaths and eliminations drive it
  in game.
* `Set Environment Credit Player` and the damage and healing modifiers
  change no statistic (a statistic grows by a drawn step whatever the
  amount); assists do not reach the assist statistics.
* `Player Hero Stat` gives every hero a share, not only heroes played;
  the statistics other than the counts are independent draws;
  `Max Health of Type` adds up exactly for whole maximums; for a
  fractional one the sum may differ from the maximum by a rounding
  step, far inside the band of `==` (tested).
* `Entity Exists(Null)` is taken to be false.
* Pool owners are kept until the pool goes; the entity table keeps a
  flag for every handle made (memory grows with entities created,
  bounded by the action and work limits).
* The held state keeps one entry per value, player and variant set or
  drawn again. A variant comes from the action's arguments after the
  player (a clip number, a status), so a program that sets `Max Ammo`
  for many different clip numbers grows it by one entry each; like the
  entity table it is bounded by the action and work limits.

## Simulator outcomes

`bench/out/so-fix6.tsv` against `so-base.tsv` (98fdc80), the
benchmark of S8 run over the corpus (793 runs: 100 programs, their
scenarios, two counting modes; 5 repetitions each). The two counting
modes end alike in each of the 396 worlds run under both.

| | Base | Round 3 | Round 4 | Change (round 4) |
|---|---|---|---|---|
| actions | 18,604,630 | 12,994,532 | 13,546,210 | -27.19% |
| values | 1,039,878,140 | 1,088,940,198 | 1,095,519,812 | +5.35% |
| reevaluations | 610,695,116 | 603,579,938 | 604,464,844 | -1.02% |
| array elements | 66,020,886 | 81,048,178 | 81,281,388 | +23.11% |
| condition values | 920,980,706 | 956,390,168 | 962,128,758 | +4.47% |
| work | 1,058,482,770 | 1,101,934,730 | 1,109,066,022 | +4.78% |

588 runs in 74 programs end with another fingerprint; 486 runs in 61
programs change what runs.

30 runs (15 worlds) in 6 programs end differently. A scratch observer
(`zz_trace.rs`, not committed, kept in the evidence with its output)
printed, for each changed run, every read of a held or static value
whose result changed, and the actions of the rules involved with their
arguments and the players' health. "Measured" below is what it
printed; "read" is from the program's text; the base's runs were not
observed, so what the base did is read from its stand-ins.

| Program | Scenario | Base | Round 4 | Cause |
|---|---|---|---|---|
| 0, 1 | brawl | work limit, tick 281 | runs to the end | "Decay best defense shields" (Doomfist) loops while `Max Health - Max Health Of Type(Health) > 0`. Measured: at tick 63 players 10 and 11 have a `Max Health` of 0 (the program set it), `Max Health Of Type(Health)` is derived from it as 0, the loop's condition is false at tick 64 and the rule ends. Read: the base drew the type's maximum between -100 and 100, independent of `Max Health`, so the target went negative and the inner `While` could not end |
| 11, 15 | all four | action limit, tick 0 to 4 | runs to the end | "Game: Clean Up HUD Text" loops `Wait Until(Is Game In Progress)` and `Wait Until(Is Between Rounds)` without another wait. Measured: `Is Between Rounds` is false at tick 0, so the loop waits. Read: the base drew it per tick, true at times, and the loop spun |
| 27 | skirmish | action limit, tick 356 | action limit, tick 321 | "too late" starts at tick 0 to 3 (`Match Time <= 1`, a per-tick draw in both). At tick 302 to 305 it sets `Global.i` to `Random Real(0, 100)`; below the chance it takes the `kick` loop, which waits, otherwise `While(Global.toolate < 7)` at line 1096, which does not. Measured: `Global.i` is 46.74 (skirmish) and 60.56 (brawl): the no-wait loop, action limit 19 ticks later; 29.96 (duel) and 13.85 (full): the waiting loop, the run ends normally. Read, not measured: a held read takes no random draw, so the draw differs from the base's because the run took a different path before it (other branches, other `Random` calls, other waits; the program reads `Has Status` and static values). The first branch that differs was not traced |
| 27 | duel | action limit, tick 324 | runs to the end | as above |
| 27 | full | action limit, tick 322 | runs to the end | as above |
| 27 | brawl | runs to the end | action limit, tick 322 | as above |
| 93 | full | runs to the end | work limit, tick 611 | Measured: the run reads no per-player, slow or match value, only static ones (the angle values of a direction, input binding and icon strings, the mode). Player 8 enters "Forward / Backward CPs in Menus" at tick 611 with `Z Component Of(Throttle Of)` = 1 (a per-tick draw, fixed within the tick) and `Diverge` = -1, so `NextCP` aborts at once (an `Abort` in a subroutine returns to the caller, check Q3) and `Loop If Condition Is True` repeats within the tick until the work limit. The path differs from the base's through the static values, held for the run since round 1 instead of drawn per tick; which one first moved it was not singled out |

Program 27 skirmish stopped at tick 352 in round 3 (line 762 as
printed then) and stops at tick 321, line 1096, now. These are outcomes of stand-ins, not
findings about the programs.

## Compiled output

The compiler profiles with the simulator to place hoists, so the
stand-ins move some hoists. Against `overrust-p2main-98fdc80.exe` (the
compiled-output base; E4 found 773cb0d's output identical to it):

| Mode | Inputs | Output differs | W06xx differs |
|---|---|---|---|
| default | 427 | 45 | 0 |
| goal speed | 427 | 66 | 0 |
| verbose syntax | 427 | 45 | 0 |
| portable | 427 | 45 | 0 |
| decompile | 108 | 0 | |
| OverPy compile | 121 | 15 (95 succeed before and after) | |
| OverPy compile, scripts and hooks | 121 | 15 (99 and 99) | |
| OverPy migrate, both | 121 | 0 | |

Round 4's figures are those of round 3, mode by mode. Round 2 changed 30 (default) and 63 (goal speed). Every difference is where a hoist goes
(for example program 29's `Global._hoist3 = Event Player.fallDamage /
7` on another line). The behaviour check ran each changed output
against its base output in the simulator: 201 changed outputs, 0
behave differently.

## Checks

Round 5 changes tests, test-only helpers (`Held::snapshot`), the
reasons of three reviewed groups, and removes from `Held::action` a
branch no audit row reaches (a per-player draw again); no other
simulator path. On 6fc2da4 (`qual5` in the evidence) and on the final
code (`qual5b`): `cargo fmt --check` and clippy clean; `cargo test
--workspace --release` 87 suites ok (974 tests, then 975); the Python
checks ok (73 and 5 tests, `gen.py --check`); `docs/fidelity.md`
blessed (only the three reasons change); the planted faults as in the
table above; corpus fingerprints against the round-4 head (`so-fix9`,
`so-fix10` against `so-fix8`): identical in all 793 runs. The removed
branch was never taken, so there is no new speed A/B (one corpus pass:
20.66 s, 18.63 ns a value, against 20.75 s for 6fc2da4; single passes,
not a comparison).

Round 4: on f40783f (`qual-f40783f` in the evidence), on the speed fix and on
the rebased head (`qual-rebased`):

| Check | Result |
|---|---|
| `cargo fmt --check` | clean |
| `cargo clippy --workspace --all-targets -D warnings` | clean |
| `cargo test --workspace --release` | 87 suites ok (968 tests on f40783f, 973 on the rebased code, 9659eff) |
| `python -m unittest discover -s verify/load` | ok |
| `python bench/test_simbench_report.py` | ok (5 tests) |
| `python verify/load/gen.py --check` | ok |
| `docs/fidelity.md` | blessed, no diff |
| corpus fingerprints: f40783f against its first build, the speed fix against f40783f, the rebased head against both | identical in all 793 runs |
| compiled output and behaviour (f40783f against 98fdc80) | as above |

**Speed** (S8: preserve simulator performance). The base (98fdc80)
and the branch ran the corpus alternately on the same machine, three
passes each, taking the faster time of each run (`perf/` in the
evidence):

* in all: 20.48 s for the base, 20.65 s for round 4 (x1.008), for 4.8%
  more work, so the time per value is lower (about 18.7 against 19.4
  ns);
* the 302 runs that do the same work (equal values, actions and array
  elements) take 2.5% longer (round 3's note gave 4.4%).

The first round-4 build was 5.6% slower than round 3 on the five
heaviest of those runs (programs 42, 46, 66, 82, 89; round 3 there was
level with the base). Taking the buffer of named players only for held
reads, keeping it at the end of the simulator's state, and inlining the
world-action path recovered about half; the other 2 to 2.5% against
round 3 on those five has no single cause found (none of them reads a
held value; the hot-path code differs from round 3's only as above).

## Evidence

Round 5: `C:\OverRust-durable\evidence\s2-held-sweep` (with
`SHA256SUMS`): the planted-fault script and its tables (`plant/`:
`faults1.tsv` and `faults2.tsv` are the runs on 6fc2da4, before and
after the fault on the match branch was added, with `plant-r5a.py`,
the script as it was; `faults.tsv` is the run on the final code), the
qualification logs (`qual5/` for 6fc2da4, `qual5b/` for the final
code), the corpus tables and this note.

Round 4: `C:\OverRust-durable\evidence\s2-stable-oracle-r4` (with
`SHA256SUMS`): the corpus tables (`so-base`, `so-fix5`, `so-fix6`,
`so-fix7`), the compare, behaviour and qualification logs of f40783f,
the scripts that made them, the speed A/B tables and scripts, the
scratch observer (`zz_trace.rs` and the tracing patch) with its output,
and this note. Binaries: `C:\OverRust-durable\bin\overrust-p2main-98fdc80.exe`
and `overrust-s2so-f40783f.exe`. Round 3's evidence is in
`s2-stable-oracle-r3`.
