# Qualification: Phase II S2, stable oracle values and oracle lists

_2026-12-04, branch `p2s/stable-oracle`, rebased onto phase2/main
773cb0d (E3 `--explain` and the E4 compile-speed changes; the simulator
is as at 98fdc80, the base measured against, and E4's qualification
found its compiled output identical to the base's on every input). Third round, after the
review of bc42eac (R1 to R6). S2's "stable oracle values" and "oracle
lists keep their length" of
[docs/design/simulator-fidelity.md](../design/simulator-fidelity.md)._

Round 2 fixed findings one at a time; round 3 replaces that design.
Every held value is audited against every action that can change it,
and the state it depends on is kept explicitly, scoped to the value,
the player, the variant and the entity (`sim/held.rs`).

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
| slow | 23: statistics, the round, objectives, sides, flags, statuses, `Weapon`, `Entity Exists` | 312 ticks (about 5 s), each value at its own tick, unless the held state settles or derives it | volatile |
| per tick | 60: positions, facing, movement, input, health, ammo, charge, time, load | one tick, as before | volatile |

`Is Hero Being Played` and `Assist Count` are no longer stand-ins: the
first is read from the heroes the players play, the second counts the
assists started and not stopped (`entities.rs`).

The phases are false because the simulator's `Is Game In Progress` is
always true and the documentation's match phases exclude one another;
that is read from the documentation, not measured.

## The held state (`sim/held.rs`)

Each of the 26 per-player and slow values has a spec:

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
| sets | the value the action gives, for the players and the variant it names, for as long as the action says | `Set Max Ammo` (until the hero changes), `Set Player Allowed Heroes`, `Reset Player Hero Availability`, `Set Status` (its seconds), `Clear Status` (until the next slow draw) |
| drawn again | the result is not known; that value, for the players named or the match, gets a new draw | `Set Weapon`; the declare actions, `Go To Assemble Heroes`, `Restart Match`, `Start Game Mode`, `Return To Lobby` (the round, objectives, sides, flags) |
| follows modelled state | the value is derived from state the action changes | `Set Max Health`, forcing a hero in the scripted world, creating and destroying dummy bots where bots exist |
| not followed | recorded as `ignored:<action>` in the ledger, with the reason | the health-pool actions, damage and healing over time, `Stop Forcing Player To Be Hero`, `Remove Player`, the counts on restart, the phases on every declare and restart action, `Set Player Allowed Heroes` leaving out the hero played |

The world's damage and healing (in the scripted world) and its deaths
reach the statistics of the players involved, and nothing else.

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
  (assumed). A hero's count is a drawn share of the player's.
* Sides: one draw for the match; Team 2 has the other side of Team 1,
  or neither has one. `All Teams` is read as Team 1 (assumed).
* A flag: at base, carried, or neither; a carrier is a player of
  another team in the match, ranked by the draw with players present at
  the start first, so joining or leaving does not move the flag.
* Duplicating: only Echo duplicates, and never duplicates Echo.

Every counting mode applies the same actions, damage, healing and
deaths to the held state, so the modes draw the same.

## Tests

`sim/oracle_tests.rs` (and the unit tests of `held.rs`):

* **Required invalidation and no cross-invalidation.** Every audited
  action, given player 1, changes exactly the values its rows name, for
  player 1 or the match; every other held value of every player keeps
  its draw. Every catalog action outside the audit changes nothing.
* **Scoping:** setting one clip or status leaves the others; damage
  leaves `Max Ammo` and the counts and draws only the two players'
  statistics; a death counts for the victim and the killer only;
  removing one player's health pools leaves another's.
* **Lifecycle:** destroyed entities no longer exist; an untracked
  entity does not flip; a value set for a hero ends when the hero
  changes, even back to the same hero; a status ends with its duration.
* **Consistency over 64 seeds and four slow draws:** no team on offense
  and defense at once, a carried flag has a carrier of another team,
  final blows never exceed eliminations, only Echo duplicates; a bot
  joining leaves the carrier; statistics agree with the counts and only
  grow; a bot that joins starts with none.
* **Uncertainty is recorded:** declaring a result, allowed heroes
  without the hero played, stopping a forced hero.
* **Modes:** a program that sets, kills, declares and watches a
  condition on held values ends alike under every counting mode.

Each fix was also checked by planting the fault it fixes and seeing its
test fail (pool scoping, hero change, untracked entities, the flag
carrier).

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

## Limitations (behaviour not established)

Recorded here rather than modelled:

* `Clear Status` holds until the next slow draw; then the status is
  drawn again and may come back (play can apply statuses).
* The redraws after a declare action may move `Match Round` down; what
  a round victory does to the round is not measured.
* `Kill`, `Respawn` and `Resurrect` do not clear statuses, `Max Ammo`
  or duplication.
* `Set Team Score` and `Modify Team Score` do not move the round, the
  objectives or the sides; `Go To Assemble Heroes` and `Restart Match`
  do not reset allowed heroes or heroes; `Set Weapon` does not touch
  ammunition.
* `Is Portrait On Fire` is drawn, though deaths and eliminations drive it
  in game.
* Not in the audit: `Set Environment Credit Player` (who is credited for
  environmental kills), `Set Damage Dealt`, `Set Healing Dealt` and the
  other modifiers (how much a statistic grows), assists (the assist
  statistics), `Move Player To Team` (who may carry a flag: the carrier
  is re-ranked).
* `Player Hero Stat` grows for every hero, not only the hero played;
  `Max Health of Type` adds up exactly for whole maximums.
* `Entity Exists(Null)` is taken to be false.
* Pool owners are kept until the pool goes; the entity table keeps a
  flag for every handle made (memory grows with entities created, as
  before).

## Simulator outcomes

`bench/out/so-fix4.tsv` against `so-base.tsv` (98fdc80), the
benchmark of S8 run over the corpus (793 runs: 100 programs, their
scenarios, two counting modes; 5 repetitions each). The two counting
modes end alike in each of the 396 worlds run under both.

| | Base | Round 3 | Change |
|---|---|---|---|
| actions | 18,604,630 | 12,994,532 | -30.15% |
| values | 1,039,878,140 | 1,088,940,198 | +4.72% |
| reevaluations | 610,695,116 | 603,579,938 | -1.17% |
| array elements | 66,020,886 | 81,048,178 | +22.76% |
| condition values | 920,980,706 | 956,390,168 | +3.84% |
| work | 1,058,482,770 | 1,101,934,730 | +4.11% |

588 runs in 74 programs end with another fingerprint; 486 runs in 61
programs change what runs.

28 runs (14 worlds) in 6 programs end differently. A scratch test
(`zz_stop.rs`, removed after use, kept in the evidence) printed the
line where each run that now stops stops:

| Program | Scenario | Base | Round 3 | Where |
|---|---|---|---|---|
| 0, 1 | brawl | work limit, tick 281 | runs to the end | R5 above |
| 11, 15 | all four | action limit, tick 0 to 4 | runs to the end | a no-wait loop on the phases, which are now false |
| 27 | skirmish | action limit, tick 356 | action limit, tick 352 | line 762, `While(Global.toolate < 9)`, a game-over loop without a wait |
| 27 | duel | action limit, tick 324 | runs to the end | |
| 27 | brawl | runs to the end | action limit, tick 322 | line 1096, `While(Global.toolate < 7)`, the same kind of loop |
| 93 | full | runs to the end | work limit, tick 611 | line 3479, `Call Subroutine(Z)` in "Forward / Backward CPs in Menus", a `Loop If Condition Is True` without a wait on `Throttle Of`; as in round 2. Which held value led there was not traced |

Programs 57 and 73, changed in round 2, end as in the base again.
These are outcomes of stand-ins, not findings about the programs.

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

Round 2 changed 30 (default) and 63 (goal speed). Every difference is where a hoist goes
(for example program 29's `Global._hoist3 = Event Player.fallDamage /
7` on another line). The behaviour check ran each changed output
against its base output in the simulator: 201 changed outputs, 0
behave differently.

## Checks

On 9d2bbfe (`compile-r3/qual.txt` in the evidence):

| Check | Result |
|---|---|
| `cargo fmt --check` | clean |
| `cargo clippy --workspace --all-targets -D warnings` | clean |
| `cargo test --workspace --release` | 87 suites ok |
| `python -m unittest discover -s verify/load` | ok |
| `python bench/test_simbench_report.py` | ok (5 tests) |
| `python verify/load/gen.py --check` | ok |
| `docs/fidelity.md` | blessed, no diff |
| corpus fingerprints of 9d2bbfe against 7d7fb12 (bedb438 before the rebase, without the speed commit) | identical in all 793 runs |
| compiled output and behaviour | above |

**Speed** (S8: preserve simulator performance). The base (98fdc80)
and the branch ran the corpus alternately on the same machine, two
passes each, taking the faster time of each run (`perf/` in the evidence, code as in
9d2bbfe; the rebase changes no simulator code):

* in all: 20.56 s for the base, 21.06 s for round 3 (x1.024), for 4.1%
  more work, so the time per value is lower (about 19.3 against 19.8
  ns);
* the 302 runs that do the same work (equal values, actions and array
  elements) take 4.4% longer. A narrower A/B on five programs puts that
  at about 3.5%, against about 2% of noise between passes. Two more
  passes on 9d2bbfe after the rebase, with another build running on
  the machine for part of them, gave x0.979 in all and +0.5% on the same
  302 runs; the note keeps the slower figures.

The held bookkeeping costs that much. The first round-3 build cost
11% to 24% on runs with unchanged work; the speed commit removed its
causes:
* a set of every handle filled on each create (now filled only when an
  untracked handle is read);
* a list of players allocated on every read of a held value;
* a fractional-part test in the hash key.

## Evidence

`C:\OverRust-durable\evidence\s2-stable-oracle-r3` (with
`SHA256SUMS`): the corpus tables (`so-base`, `so-fix3`, `so-fix4`), the
compare, behaviour and qualification logs of 9d2bbfe and of 7d7fb12 (bedb438 before the rebase), the
scripts that made them, the speed A/B tables and scripts, the scratch
stop test and its output, and this note. Binaries:
`C:\OverRust-durable\bin\overrust-p2main-98fdc80.exe` and
`overrust-s2so-9d2bbfe.exe`.
