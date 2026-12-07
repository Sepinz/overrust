# Qualification: the first global pass runs with no player present

_2026-12-07, branch `p2s/first-global-pass` (`b0a569e`, `86574ad`,
`5085349`) on
`phase2/main` `a3630d4`. A correctness fix, approved by the user as an
exception to the simulator freeze. Applies Session 1's in-game reading
`s1-init-order` (Overwatch 2.25.1.155284, host alone, Invite Only)._

## The measurement

| Reading | Shown | Meaning |
|---|---|---|
| O1 | `HOST HP 10` | the host's join rule saw what the global rules' first pass set |
| O2 | `GLOBAL SAW 0 -1` | that first pass saw no player: count 0, no host |
| O3 | `HOST N 1` | one player was present when the host's join rule ran |
| O4 | `BOT 10 2` | a bot made later joined with two players present |

Not measured: whether the players join in the same tick as that pass or
in the next.

## What changed (intended)

The simulator had every player present from the first rule. Now:

* In tick 0 the global rules run first with no player present
  (`all_players()` empty, `host_player()` null, count 0). The players are
  then seated: by default in the same tick, right after that pass
  (`Schedule::join_next_tick` seats them in tick 1, before its rules run).
  Then the player rules run. In the scripted world each starting
  player's `Player Joined Match` fires at seating.
* A dummy bot is present as soon as it is made. A player not yet seated
  holds no slot, so a bot made in the first pass may take theirs; that
  player then joins in the first free slot of their team. This is new
  Unknown entry `sched.join-slot`. Before `86574ad` the unseated player
  kept the slot while being invisible to `Players In Slot`, so a rule
  that fills empty slots with bots could never succeed.
* Nothing in the world reaches a player before they join (`5085349`):
  the world's own deaths skip unseated players, and with
  `join_next_tick` the players are seated after tick 1's world steps,
  so in both timings the world acts on them from the tick after they
  join. Scripted events and chases cannot reach them either, since
  none is queued or started before tick 0.
* `sched.join-tick` (Unknown) replaces `sched.first-tick-order`. It is
  recorded when a player rule in the join tick and a global rule in
  tick 1 use one variable, one of them writing it. `--fidelity strict`
  re-runs such a test with the players joining in the next tick.
* A `#[test]` rule begins with `Wait(0.016, Ignore Condition)`, so it
  acts on a match the players have joined under either timing; the wait
  maps to the test's name in the debugger. Test times reported by
  `overrust test` grow by one tick (0.02 s to 0.03 s for a one-line
  test).
* `verify/schedule.ovr` Q1 now predicts the measured order: both global
  rules, then the player rule (`1, 2, 100…`). `schedule.ow` is
  regenerated.

### Expectations moved by the change (not regressions)

Each of these assumed players at tick 0, which the game does not have:

* 34 simulator unit tests set up their world from a global rule at tick
  0. They now start one tick in or expect the measured result;
  `arithmetic_arrays_and_strings` now expects `1: Small Message(...)`.
* The CLI tests: `simulate` of a rule with no wait now shows
  `Small Message({}, hello)`, and the test report and JSON times and
  `first_tick` moved one tick.
* `tests/behaviour/option.ovr` read `all_players()[0]` in a global rule
  at tick 0; its setup now waits one tick.
* The debugger's `kinds` sessions gained one stop (the test's wait).
* Perf baseline: only the koth rows moved, all lower (for example
  `full.array_element` 7.2 to 0 and `full.values` 181.7 to 153, all
  goals). koth's setup rule creates its HUDs and effects at tick 0 for
  `all_players()`, now nobody; they re-evaluate their viewers later, as
  in the game.

## Regressions

None found. The workspace suite passes (92 test binaries), as do
`cargo fmt --check` and `cargo clippy -D warnings`.

## Profile-guided compiler output

Compiling 435 inputs with `a3630d4` and with `86574ad`:

| Goal | Outputs that differ | W06xx that differ |
|---|---|---|
| default | 6: the island-party family (`61.m.ovr`, `77.m.ovr`, `61.ow`, `77.ow` and two `z_islandparty.opy` inputs) | 0 |
| `--goal speed` | 7: the same six and `verify/heroes.ovr` | 0 |

The 13 new outputs are byte-identical to `b0a569e`'s. Each differs only in
hoists dropped by the profile (island party: `_hoist80` and `_hoist81` by
default, `_hoist6` under speed; heroes: `_hoist6`). Each pair, compared
with `overrust compare` in skirmish, duel, full, brawl and bots, shows the
same behaviour (26 of 26).

Why the profiles moved:

* `heroes.ovr`: its rule waits until `host_player() != null`, which now
  holds one tick later, so its 10-second profile shifts.
* The island-party family: its default profiles now stop at tick 0 on
  the provisional tick budget in all four default worlds. A rule fills
  empty slots with dummy bots; the default worlds ignore `Create Dummy
  Bot` (`ignored:create_dummy_bot`), and in the first pass every slot is
  empty, so the rule never ends. In the bots world, where the bots are
  made, it runs the full 10 s without a stop. This is a limit of the
  default worlds that the measured order exposes, not a fault of the
  change. The profile-guided choices for these inputs now come from
  stopped runs: their output is still the same behaviour, but the
  choices are not well informed. Changing how profiles treat stopped
  runs is compiler work (frozen), and it is raised with Session 1.

On-change impact (`tests/onchange_impact.rs`, 238 programs, 4 worlds):

* 8 programs' condition-order decisions changed: 61, 62, 77 and 78, as
  `.m.ovr` and `.ow`.
* Runs the tick budget stopped went from 6 to 22: the 16 new stops are
  61 and 77 at tick 0.
* The on-change share of condition checks went from 48.6% to 49.2%.

## Which programs depend on the join tick

`tests/join_tick_impact.rs` (ignored; run by hand) runs every program in
the four worlds for 10 s with the players joining in the first tick and
then in the second:

* Of 952 runs, 418 are the same, 74 are only shifted in time, and 460
  differ.
* 118 programs differ in some world. 5 of them are ours: `streaks.ovr`
  (full), `hud-std.ovr`, `promo-o6.ovr`, `render.ovr` (all worlds) and
  `koth.ovr` (full). The other 58 of our 63 programs are the same or
  shifted only.
* `sched.join-tick` was recorded in 107 runs, all of which differ, so
  it is never a false alarm. It misses most of the dependence, though:
  374 differing runs did not record it. It detects only a variable
  shared by a join-tick player rule and a tick-1 global rule. Most
  differences come instead from player actions moving one tick against
  the global rules' own timers and against the default world's event
  schedule.

So a program's outcome may depend on the join tick without the reliance
saying so. The per-program list (`join-tick.tsv`) is the flag the user
asked for. Measuring the join tick in game would settle all of them at
once.

## Review

Session 1 reviewed `b0a569e`, `86574ad` and `e6bb915`: OK to merge once
qualification passes, nothing blocking.

* Its question: with `join_next_tick`, could a death, event or chase
  reach a player who is not seated yet? A synthetic death could, in
  tick 0 under either timing, in a world with a death period. Fixed in
  `5085349`, with the test `nothing_reaches_a_player_before_they_join`.
  The profiling worlds set no death period: the impact and join-tick
  results and the compiled outputs did not change.
* LOW, fixed in `5085349`: the test wait's catalog lookups now `expect()`
  instead of silently emitting nothing.
* LOW, kept: `sched.join-tick`'s coverage, documented above.
* Session 1's own follow-ups: profiles that stop on the budget in their
  first tick, the A23 texts, and the CHANGELOG init-joined entry.

## Open

* The join tick: same or next (Session 1 may add it to a sitting).
* `sched.join-slot`: where the game seats a starting player whose slot a
  first-pass bot took.
* Starting players with several humans: all are seated together; the
  count a join rule sees with several humans is not measured.
* The island-party profiles (above).

## Evidence

`C:\OverRust-durable\evidence\first-global-pass-2026-12-07`:

* `compare-5085349.py` and `compare-5085349.txt`;
* `outputs-5085349/`, `outputs-compare-5085349.txt` (and the same for
  `86574ad` and `b0a569e`);
* `impact-base.*`, `impact-new.*` and `impact-r2.*`;
* `join-tick.*` and `join-tick-r2.*`;
* `workspace-final.log` and `workspace-r2.log`;
* the `qual_s2` run of the merged candidate, in
  `C:\OverRust-durable\qual\first-global-pass-<commit>`. The run started
  on `e6bb915` was stopped when review fixes followed.

Binaries in `C:\OverRust-durable\bin`:

* `overrust-p2main-a3630d4-s1.exe` (base);
* `overrust-fgp-b0a569e.exe`;
* `overrust-fgp-86574ad.exe` (sha256 `594154c3…db53a`);
* `overrust-fgp-5085349.exe` (sha256 `954d4fc6…14b68`).
