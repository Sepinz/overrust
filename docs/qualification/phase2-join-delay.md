# Qualification: players join a second after the first pass

_2026-12-07, branch `p2s/join-delay`, started on `phase2/main` `816ae18` and merged with it at `58badcc` (B2 part 2), `12a884a` (`p2/test-wait`) and `d9ca3d6` (`p2/timer-round`). A
correctness fix to the simulator, written by Session 2 and reviewed by
Session 1, as an exception to the simulator freeze. Applies the in-game
readings J and S of `evidence/join-tick-2026-12-07` (Overwatch, Invite
Only, Skirmish on Workshop Expanse and Team Deathmatch)._

## The measurement

* **J:** the host joined 49 to 84 ticks (0.8 to 1.4 s) after the global
  rules' first pass, in eight runs: fresh starts, Restart Match, with
  lobby AI and in Team Deathmatch. No global rule saw a player in its
  first four ticks. Lobby AI joined over the ticks after the host.
  Neither of the simulator's timings (the same tick, or the next) is what
  the game does.
* **S:** a dummy bot made in the first pass in a starting player's slot
  is gone once that player joins (`Entity Exists` false), and the player
  holds the slot. A bot in another slot stays. With bots in slots 0 to 5
  the host takes slot 0 and the five others stay.

## What changed

* `Schedule::join` is `Join::After(JOIN_DELAY_TICKS)` (60 ticks, 0.96 s)
  by default. The host joins first and each further player one tick
  after the one before. `Join::SameTick` and `Join::NextTick` stay as
  explicit options; the docs say neither matches the game.
  `sched.join-tick` is now **assumed**, because the delay varies in game
  and the simulator picks one value. `--fidelity strict` runs a test with
  players again at the measured extremes, the host joining 49 and 84 ticks
  after the first pass (`JOIN_DELAY_MEASURED`), and names the one that
  changed the verdict. Strict now costs about three times a plain run for
  a test with players.
* The join spread is **not modelled**: the simulator joins each further
  player one tick after the one before, where lobby AI joined over the
  21 to 26 ticks after the host (J6: the host at 56, the last AI at 77
  and 82).
* A bot in a joining player's slot leaves the match through `leave()`,
  and the player takes the slot. The first-free-slot guess is gone. Only
  the host's slot in Team 1 was measured, so the ledger splits it:
  * `sched.join-slot` (**measured**): the host, in Team 1, displaces the
    bot in its slot.
  * `sched.join-slot-other` (**unknown**): any other starting player's
    slot, a Team 2 slot included. The simulator does the same.
  * `sched.join-slot-left` (**unknown**): the `Player Left Match` the
    removed bot fires, recorded only where a rule of the program handles
    that event.
  Strict fails a test that passes only through the two unknown ones.
* While the players are joining, the oracle's player values name only
  those already seated (before, none until all had joined; with the
  default four players, ticks 60 to 62).
* Which callers get which join:
  * the measured join (`Scenario::config`): `overrust simulate`,
    `overrust test` and the debugger;
  * `Join::SameTick` (`Scenario::config_for_decisions`): the decision
    aids, which judge steady-state behaviour: profile-guided compile
    (`profile_all`), `overrust cost`, `overrust compare` and
    `overrust analyze --simulate`. Their output is unchanged (below).
    Moving them to the measured join is the later profile branch.

New tests:
* `players_join_a_second_after_the_first_global_pass_one_tick_apart`
  (J): players at tick 60+k, and no global rule sees one earlier.
* `a_bot_in_a_players_slot_gives_way_when_they_join` (S), under every
  join timing.
* `a_bot_in_another_players_slot_gives_way_unmeasured`: bots made in
  player 1's slot (Team 1 slot 1) and in Team 2 slot 0 are both gone once
  the players join, under every join timing; the run records
  `sched.join-slot-other` and not `sched.join-slot`, and
  `sched.join-slot-left` exactly when a `Player Left Match` rule exists
  (which then counts 2).
* `the_oracle_names_only_the_seated_players_while_they_join`: in the
  host's join rule an oracle list of players names the host and no one
  else, over 32 seeds.
* `overrust test --fidelity strict`:
  `strict_fails_a_test_that_needs_the_players_early` fails at 84 ticks
  and `strict_fails_a_test_that_needs_the_players_late` at 49, each
  naming that delay.
* End to end, in `tests/join_delay.rs`: a compiled program waiting for
  its players sees the host join at tick 60; a first-pass bot in the
  host's slot is gone, the host is in slot 0, and a bot in slot 5 stays.

## Compiled output

All 440 inputs (the a3-reentry manifest and this branch's own `.ovr`
files) were compiled with `phase2/main` `d9ca3d6`
(`overrust-p2main-d9ca3d6-jd.exe`, built from a clean detached checkout)
and with this branch after the review fixes and the merge
(`overrust-jd-360bfa6.exe`), by default, `--goal size`, `--goal speed`
and `--no-opt`. **0 differ in any mode**, in output, exit code or W06xx
findings (`evidence/join-delay-2026-12-07/compare-d9ca3d6.txt`; the same
result before the review against `12a884a` (440 inputs), `58badcc` (440)
and `816ae18` (435) is in `compare.txt`, `compare-58badcc.txt` and
`compare-816ae18.txt`).

## Decision aids

`overrust cost FILE` and `overrust analyze FILE --simulate` on all 440
inputs, and `overrust compare FILE FILE --no-opt` on every 8th (55), with
`d9ca3d6` and with this branch (`decisions.py`; only exit codes and
hashes of stdout and stderr are compared, nothing is saved):

| Command | Inputs | Differ | Differ without the reliance summary |
|---|---|---|---|
| `cost` | 440 | 71 | **0** |
| `analyze --simulate` | 440 | **0** | **0** |
| `compare --no-opt` | 55 | 4 | **0** |

Every figure, finding and verdict is byte-identical. The 75 differences
are all in the one line that summarises what the run rests on ("rests
on ... unknown (...); ... assumed (...)"): `sched.join-tick` is now
listed as assumed, not unknown, which is this branch's ledger change
(`koth.ovr`, a repository file, shows it:
`decisions-d9ca3d6-r2.txt`, first run `decisions-d9ca3d6.txt`).

Profile-guided choices are why the pin is needed. Before it
(`compare-unpinned.txt`, against `816ae18`), 24 of 435 inputs compiled
differently by default and 19 of 435 with `--goal speed`, all through `_hoist` choices that followed the
profile scenarios' new join. Exit codes and W06xx were unchanged. Moving
the profiles to the measured join is its own branch later, and it must
show the moved hoists are no worse in measured work.

## Simulate and measure outputs (changed, as intended)

### `overrust simulate`

`overrust simulate` (default world, 10 s) on the repository's 86 own
programs (`examples/`, the compiler's tests and `std`), compared with
`d9ca3d6`: 28 differ, all with exit code 0
(`evidence/join-delay-2026-12-07/sim_compare-d9ca3d6.txt`, both outputs
kept in `simulate-d9ca3d6/`). The branch's 28 outputs are byte-identical
to those before the review fixes (`simulate/`, against `12a884a`). In each, the actions on players start 0.96 s in, one tick
apart per player, and the figures and notices that follow from that move.
`FAIL` rows before and after:

| Program | FAIL before | FAIL after |
|---|---|---|
| `crates/overrust-compiler/tests/behaviour/checks.ovr` | 0 | 7 |
| `crates/overrust-compiler/tests/behaviour/control.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/behaviour/eval_order.ovr` | 0 | 2 |
| `crates/overrust-compiler/tests/behaviour/eval_order_args.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/behaviour/eval_order_v03.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/behaviour/init_joined.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/behaviour/match_exhaustive.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/behaviour/option.ovr` | 0 | 8 |
| `crates/overrust-compiler/tests/behaviour/option_match.ovr` | 0 | 10 |
| `crates/overrust-compiler/tests/behaviour/option_try.ovr` | 0 | 9 |
| `crates/overrust-compiler/tests/behaviour/places.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/behaviour/places_v03.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/behaviour/recursion_flow.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/behaviour/recursion_spill.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/behaviour/structs.ovr` | 0 | 1 |
| `crates/overrust-compiler/tests/behaviour/struct_arrays.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/behaviour/subroutines.ovr` | 0 | 3 |
| `crates/overrust-compiler/tests/cases/basics.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/cases/comments.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/cases/counters.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/cases/features.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/cases/modify.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/cases/outline.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/cases/sub_params.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/cases/tour.ovr` | 0 | 0 |
| `crates/overrust-compiler/tests/cases/value_if.ovr` | 0 | 0 |
| `examples/hello.ovr` | 0 | 0 |
| `examples/streaks.ovr` | 0 | 0 |

### Seven behaviour programs now report failures under plain `simulate`

`overrust simulate` of seven compiler-semantics programs in
`tests/behaviour` now prints FAIL rows. Each touches players in its first
second, before they have joined. **The new rows are the faithful
result:** the same programs fail the same way in the game, where the
players join about a second in. The `.ovr` files are left unedited; they
belong to the compiler's semantics tests.

Proof: each program was compiled and simulated in the default world
under the default join and under `Join::SameTick`. Under `SameTick` every
FAIL row disappears and each prints `DONE ok`
(`evidence/join-delay-2026-12-07/same-tick-proof.txt`). The early access
in each:

| Program | Rows | Early access |
|---|---|---|
| `checks.ovr` | 7 | `:260` `for p in all_players()` counts none; `:326` `World` reads `all_players()[1]` at 0.2 s (null), so damage, teleport, world re-read and heal fail; `:347-349` `Report` at 0.5 s runs before the each-player rule (0.1 s after each join) |
| `option.ovr` | 8 | `:70` `Setup` sets `who = all_players()[0]` at 0.016 s (null) |
| `eval_order.ovr` | 2 | `:282` `More` reads `all_players()[0]` at 0.5 s |
| `structs.ovr` | 1 | `:228-231` `Report` at 1 s reads `home`, which `Players` sets 0.1 s after joins at 0.96 to 1.008 s |
| `subroutines.ovr` | 3 | `:249-255` `Report` at 1 s, before `Players` (`:240-244`) has run |
| `option_match.ovr` | 10 | `:45` `Setup` sets `who = all_players()[0]` at 0.016 s (null) |
| `option_try.ovr` | 9 | `:122` `Setup` sets `who = all_players()[0]` at 0.016 s (null) |

### Harnesses pinned to the old join

These Rust harnesses run compiler-semantics programs. They now pin
`Join::SameTick`, each with the comment "Semantics test, not join timing;
players present from the first tick":

* `tests/simulate.rs` `run()`: the behaviour runner, including the
  structs and packed-struct runs.
* `tests/serverload_rewrites.rs` `scripted()`. This pins the first-message
  tick of `a_filtered_rule_starts_when_its_player_becomes_the_hero`. The
  test is about filtered rules matching their condition form, not about
  when players join, so the expectation (tick 0) stays.
* `tests/schedule_mode.rs` `rows()`. Row Q3 asks about Restart When True
  in a player-event rule, not about the join; under the delay its counts
  moved ("starts 4 (2 per player) finishes 4").
* `overrust-debug` `tests/engine.rs`
  `saved_struct_fields_and_player_stacks_show_in_outer_frames`. The
  debugger's `Target` has no schedule, so the run is 2 s instead of 1 s,
  long enough for the `Players` rule's wait after the join.

### Perf baseline

`BLESS=1 cargo test --release -p overrust-compiler --test perf_baseline`, first at `816ae18`: 162 work figures moved, none of the element counts (compiled output is unchanged). 141 went down and 21 up. By program: `checks` 30, `features` 18, `koth` 51, `tour` 15, `verify` 48. The default world now has no players for its first 0.96 s, so player rules, HUDs and effects for `all_players()` start later and do less in the same run; a few figures rise where work that waited for players now lands inside the measured window. A measured change of the default world, not a regression. The full table is the appendix below.

Re-blessed after the review (`9d0b5b2`, `perf-baseline-r2.diff`): the
oracle now names the seated players while the others join, so `verify`
alone moves, 15 figures. `values` rise (full 520.4 to 589.7, skirmish
261.6 to 268.8) and `actions` by 0.4; `custom_string` (126.8 to 122) and
`reevaluation` (1365.4 to 1303.1) fall. The same figures failed before
the merge with `d9ca3d6`, so they are not the timer change. No element
count moved.

## Not in this branch

* The `#[test]` start wait (Session 1, `p2/test-wait`, merged here at
  `12a884a`). Its guard `a_test_starts_after_its_players_join_rules`
  bites only under this branch's join: as merged it passes
  (`guard-as-merged.txt`); with `if players > 0` in `wait_for_players`
  forced false it fails (`guard-wait-disabled.txt`).
* The std timer fix (Session 1, `p2/timer-round`, merged here at
  `d9ca3d6`). Before it, `std/tests/timer.ovr` `a_countdown_runs_out`
  failed under this branch's join (`seconds_left() == 1`, got 2). On the
  merged branch all five timer tests pass, `a_countdown_runs_out`
  included (3.17 s).
* Moving profile-guided choices to the measured join: its own branch
  later. It must show that the moved hoists are no worse in measured work
  under the new join.

## Regressions

None found. On the branch merged with `d9ca3d6`, at `9d0b5b2`:
`cargo fmt --check` and `cargo clippy --workspace --all-targets -D
warnings` pass, and `cargo test --workspace` passes every test binary,
`std_library` (with `std/tests/timer.ovr` `a_countdown_runs_out`) and
`perf_baseline` against the re-blessed baseline included
(`evidence/join-delay-2026-12-07/workspace-r3.log`). Before the merge,
on `12a884a`, the one failure was that timer test
(`workspace.log`).

## Appendix: perf baseline, before and after

The first bless at `816ae18`. The 15 `verify` figures that moved again
in `9d0b5b2` are in `perf-baseline-r2.diff` and the paragraph above.

| Figure | Before (816ae18) | After |
|---|---|---|
| `checks balanced full.actions` | 118.2 | 115.2 |
| `checks balanced full.array_element` | 8.4 | 6 |
| `checks balanced full.condition_checks` | 1562.5 | 1405.6 |
| `checks balanced full.custom_string` | 3 | 3.6 |
| `checks balanced full.values` | 415.9 | 395.6 |
| `checks balanced skirmish.actions` | 107.8 | 110.4 |
| `checks balanced skirmish.array_element` | 6.8 | 6 |
| `checks balanced skirmish.condition_checks` | 1062.5 | 1013.4 |
| `checks balanced skirmish.custom_string` | 2.2 | 3.6 |
| `checks balanced skirmish.values` | 377.2 | 381.2 |
| `checks size full.actions` | 118.2 | 115.2 |
| `checks size full.array_element` | 8.4 | 6 |
| `checks size full.condition_checks` | 1562.5 | 1405.6 |
| `checks size full.custom_string` | 3 | 3.6 |
| `checks size full.values` | 415.9 | 395.6 |
| `checks size skirmish.actions` | 107.8 | 110.4 |
| `checks size skirmish.array_element` | 6.8 | 6 |
| `checks size skirmish.condition_checks` | 1062.5 | 1013.4 |
| `checks size skirmish.custom_string` | 2.2 | 3.6 |
| `checks size skirmish.values` | 377.2 | 381.2 |
| `checks speed full.actions` | 114.2 | 111.2 |
| `checks speed full.array_element` | 8.4 | 6 |
| `checks speed full.condition_checks` | 1562.5 | 1405.6 |
| `checks speed full.custom_string` | 3.6 | 4.2 |
| `checks speed full.values` | 409.5 | 389.2 |
| `checks speed skirmish.actions` | 103.8 | 106.4 |
| `checks speed skirmish.array_element` | 6.8 | 6 |
| `checks speed skirmish.condition_checks` | 1062.5 | 1013.4 |
| `checks speed skirmish.custom_string` | 2.8 | 4.2 |
| `checks speed skirmish.values` | 369.6 | 374.8 |
| `features balanced full.actions` | 17.4 | 15.4 |
| `features balanced full.call_subroutine` | 1.2 | 1 |
| `features balanced full.condition_checks` | 128.6 | 128.4 |
| `features balanced full.custom_string` | 1.2 | 1 |
| `features balanced full.on_change.condition_checks` | 4 | 3.8 |
| `features balanced full.values` | 52.1 | 45.1 |
| `features size full.actions` | 17.4 | 15.4 |
| `features size full.call_subroutine` | 1.2 | 1 |
| `features size full.condition_checks` | 128.6 | 128.4 |
| `features size full.custom_string` | 1.2 | 1 |
| `features size full.on_change.condition_checks` | 4 | 3.8 |
| `features size full.values` | 52.1 | 45.1 |
| `features speed full.actions` | 16.2 | 14.4 |
| `features speed full.call_subroutine` | 1.2 | 1 |
| `features speed full.condition_checks` | 128.6 | 128.4 |
| `features speed full.custom_string` | 1.2 | 1 |
| `features speed full.on_change.condition_checks` | 4 | 3.8 |
| `features speed full.values` | 50.9 | 44.1 |
| `koth balanced full.actions` | 30.8 | 27.2 |
| `koth balanced full.call_subroutine` | 1.4 | 1.2 |
| `koth balanced full.condition_checks` | 4439.5 | 3654.2 |
| `koth balanced full.condition_values` | 17829.1 | 14787.9 |
| `koth balanced full.custom_string` | 1812.7 | 1498.8 |
| `koth balanced full.on_change.condition_checks` | 1655.4 | 1349 |
| `koth balanced full.on_change.condition_values` | 7453.3 | 6022.6 |
| `koth balanced full.reevaluation` | 15201.3 | 12847 |
| `koth balanced full.values` | 153 | 143.2 |
| `koth balanced skirmish.actions` | 38.3 | 33.5 |
| `koth balanced skirmish.condition_checks` | 1943.3 | 1696.7 |
| `koth balanced skirmish.condition_values` | 8282.7 | 7345.4 |
| `koth balanced skirmish.custom_string` | 813.7 | 715.1 |
| `koth balanced skirmish.on_change.condition_checks` | 638 | 539.9 |
| `koth balanced skirmish.on_change.condition_values` | 2815.7 | 2375.6 |
| `koth balanced skirmish.reevaluation` | 7725.2 | 6988.4 |
| `koth balanced skirmish.values` | 149.6 | 133.6 |
| `koth size full.actions` | 30.8 | 27.2 |
| `koth size full.call_subroutine` | 1.4 | 1.2 |
| `koth size full.condition_checks` | 4439.5 | 3654.2 |
| `koth size full.condition_values` | 17829.1 | 14787.9 |
| `koth size full.custom_string` | 1812.7 | 1498.8 |
| `koth size full.on_change.condition_checks` | 1655.4 | 1349 |
| `koth size full.on_change.condition_values` | 7453.3 | 6022.6 |
| `koth size full.reevaluation` | 15201.3 | 12847 |
| `koth size full.values` | 153 | 143.2 |
| `koth size skirmish.actions` | 38.3 | 33.5 |
| `koth size skirmish.condition_checks` | 1943.3 | 1696.7 |
| `koth size skirmish.condition_values` | 8282.7 | 7345.4 |
| `koth size skirmish.custom_string` | 813.7 | 715.1 |
| `koth size skirmish.on_change.condition_checks` | 638 | 539.9 |
| `koth size skirmish.on_change.condition_values` | 2815.7 | 2375.6 |
| `koth size skirmish.reevaluation` | 7725.2 | 6988.4 |
| `koth size skirmish.values` | 149.6 | 133.6 |
| `koth speed full.actions` | 30.4 | 27 |
| `koth speed full.call_subroutine` | 1.4 | 1.2 |
| `koth speed full.condition_checks` | 4439.5 | 3654.2 |
| `koth speed full.condition_values` | 17829.1 | 14787.9 |
| `koth speed full.custom_string` | 1812.7 | 1498.8 |
| `koth speed full.on_change.condition_checks` | 1655.4 | 1349 |
| `koth speed full.on_change.condition_values` | 7453.3 | 6022.6 |
| `koth speed full.reevaluation` | 15201.3 | 12847 |
| `koth speed full.values` | 153.4 | 143.4 |
| `koth speed skirmish.actions` | 35.5 | 31.2 |
| `koth speed skirmish.condition_checks` | 1943.3 | 1696.7 |
| `koth speed skirmish.condition_values` | 8282.7 | 7345.4 |
| `koth speed skirmish.custom_string` | 813.7 | 715.1 |
| `koth speed skirmish.on_change.condition_checks` | 638 | 539.9 |
| `koth speed skirmish.on_change.condition_values` | 2815.7 | 2375.6 |
| `koth speed skirmish.reevaluation` | 7725.2 | 6988.4 |
| `koth speed skirmish.values` | 154.2 | 137 |
| `tour balanced full.condition_checks` | 187.5 | 161.1 |
| `tour balanced skirmish.condition_checks` | 64.3 | 63.7 |
| `tour balanced skirmish.condition_values` | 9 | 6 |
| `tour balanced skirmish.on_change.condition_checks` | 2 | 1.4 |
| `tour balanced skirmish.on_change.condition_values` | 9 | 6 |
| `tour size full.condition_checks` | 187.5 | 161.1 |
| `tour size skirmish.condition_checks` | 64.3 | 63.7 |
| `tour size skirmish.condition_values` | 9 | 6 |
| `tour size skirmish.on_change.condition_checks` | 2 | 1.4 |
| `tour size skirmish.on_change.condition_values` | 9 | 6 |
| `tour speed full.condition_checks` | 187.5 | 161.1 |
| `tour speed skirmish.condition_checks` | 64.3 | 63.7 |
| `tour speed skirmish.condition_values` | 9 | 6 |
| `tour speed skirmish.on_change.condition_checks` | 2 | 1.4 |
| `tour speed skirmish.on_change.condition_values` | 9 | 6 |
| `verify balanced full.actions` | 302.5 | 252.4 |
| `verify balanced full.call_subroutine` | 31.2 | 24 |
| `verify balanced full.condition_checks` | 1720.2 | 1399.4 |
| `verify balanced full.condition_values` | 6250 | 4994.4 |
| `verify balanced full.custom_string` | 128.6 | 126.8 |
| `verify balanced full.on_change.condition_checks` | 71.9 | 81.7 |
| `verify balanced full.on_change.condition_values` | 155 | 222 |
| `verify balanced full.reevaluation` | 1388.8 | 1365.4 |
| `verify balanced full.values` | 1096 | 520.4 |
| `verify balanced skirmish.actions` | 127.8 | 109 |
| `verify balanced skirmish.call_subroutine` | 12.4 | 9.6 |
| `verify balanced skirmish.condition_checks` | 699.7 | 598.6 |
| `verify balanced skirmish.condition_values` | 2250 | 1857 |
| `verify balanced skirmish.on_change.condition_checks` | 17.8 | 17.4 |
| `verify balanced skirmish.on_change.condition_values` | 20.8 | 30.4 |
| `verify balanced skirmish.values` | 491.2 | 261.6 |
| `verify size full.actions` | 302.5 | 252.4 |
| `verify size full.call_subroutine` | 31.2 | 24 |
| `verify size full.condition_checks` | 1720.2 | 1399.4 |
| `verify size full.condition_values` | 6250 | 4994.4 |
| `verify size full.custom_string` | 128.6 | 126.8 |
| `verify size full.on_change.condition_checks` | 71.9 | 81.7 |
| `verify size full.on_change.condition_values` | 155 | 222 |
| `verify size full.reevaluation` | 1388.8 | 1365.4 |
| `verify size full.values` | 1096 | 520.4 |
| `verify size skirmish.actions` | 127.8 | 109 |
| `verify size skirmish.call_subroutine` | 12.4 | 9.6 |
| `verify size skirmish.condition_checks` | 699.7 | 598.6 |
| `verify size skirmish.condition_values` | 2250 | 1857 |
| `verify size skirmish.on_change.condition_checks` | 17.8 | 17.4 |
| `verify size skirmish.on_change.condition_values` | 20.8 | 30.4 |
| `verify size skirmish.values` | 491.2 | 261.6 |
| `verify speed full.actions` | 302.3 | 252.2 |
| `verify speed full.call_subroutine` | 31.2 | 24 |
| `verify speed full.condition_checks` | 1720.2 | 1399.4 |
| `verify speed full.condition_values` | 6250 | 4994.4 |
| `verify speed full.custom_string` | 128.8 | 127 |
| `verify speed full.on_change.condition_checks` | 71.9 | 81.7 |
| `verify speed full.on_change.condition_values` | 155 | 222 |
| `verify speed full.reevaluation` | 1388.8 | 1365.4 |
| `verify speed full.values` | 1096.6 | 521 |
| `verify speed skirmish.actions` | 127.6 | 108.8 |
| `verify speed skirmish.call_subroutine` | 12.4 | 9.6 |
| `verify speed skirmish.condition_checks` | 699.7 | 598.6 |
| `verify speed skirmish.condition_values` | 2250 | 1857 |
| `verify speed skirmish.on_change.condition_checks` | 17.8 | 17.4 |
| `verify speed skirmish.on_change.condition_values` | 20.8 | 30.4 |
| `verify speed skirmish.values` | 491.8 | 262.2 |
