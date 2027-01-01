# The order of rules in a tick: what changed and why (2027-01-01)

The simulator has one order now. In each tick every rule takes at most one
turn: the player rules, each player by player, then the global rules, each
kind in list order. A wait that ends, a condition that became true and a rule
begun by Start Rule take their turn at their rule's place. In the first tick
the global rules run before any player is there, as before. The alternative
orders (`Order`) and their `--fidelity strict` runs are gone.

## What it rests on

| Reading | Trials | What it showed |
|---|---|---|
| e35.ow | 144 of 144 | waits of a global and a player rule ending in one tick: the player rule first, whichever is listed or began first |
| e36.ow | 80 of 80 | waits that ended, conditions that became true and started rules ran in one pass in list order among the global rules; a rule started by one listed after it, and a player rule woken by a global write, ran one tick later |
| e38.ow | 64 of 64 | a global condition rule listed before the rule that wrote ran one tick later, after the player rule |
| e22.ow R0, R1 | 2 runs | fits |
| e37.ow | 2 runs | a position beside a number counts as 0 (`num.distance-from-number`, `num.towards-number`, `num.teleport-to-number`) |

Each paste ran twice with the host and two dummy bots; e22 with one player.

**Void:** schedule.ow Q2 and Q3 (2026-12-09). Repeated unaltered on 2027-01-01
with the Inspector's history, no player had joined when their rules ran, so
they say nothing of the order, nor of Restart When True in an event rule. The
observed rows are kept as they were.

## Not read: assumptions, not findings

- **The order of players among themselves.** e35, e36 and e38 ran the enemy
  bot, the host's bot and then the host; the simulator goes by player number.
  The cause is open, so nothing was changed.
- **Restart When True in a player event's rule** (`sched.restart-event-rule`,
  unknown). The simulator does not restart it, as before.
- A rule started by a player rule (`sched.start-rule-player`, assumed).
- Several player rules among themselves, player rules with other events, two
  rules starting one subroutine in a tick, more than three players, a bot's
  first tick.

## Every test expectation that changed

| Test | Before | Now | Why |
|---|---|---|---|
| `sim::tests::player_rules_run_before_global_rules` (was `the_alternative_rule_order_runs_player_rules_first`) | `b` 0, and 5 under the alternative | 5 | e35: the player rule's wait ends first. The case is the experiment's |
| `sim::tests::a_write_after_a_wait_starts_global_rules_before_player_rules` | `1, 2, 100…` | removed | its only source was Q2, now void. `sitting_0101_tests.rs` holds the e36 and e38 listings instead |
| `sim::tests::subroutines_share_the_event_player` | each player's called and started run together | every called run, then every started one | the started rule is listed after the rule that starts it, so it runs at its own place (e36; for player rules assumed) |
| `sim::tests::players_join_after_the_first_global_pass_in_that_tick_or_later` | joining in tick 1: the global rule's second pass misses it (`b` 0) | it sees it (1.02); joining in tick 2 it misses it (0) | player rules run before global rules in tick 1 (e35). The case `b` 0 is kept, one tick later |
| `sim::work_tests`, "mine" | t + 3 checks; t + 2 in list order | t + 2 | a global rule writes after the player rules' checks (e36), so the last write is seen by no check |
| `sitting_1231_world_tests::a_started_rule_runs_right_after_the_turn_that_started_it` | `1 2 6 4 3` in both listings | replaced | e22 could not tell three places apart; e36 and e38 did. `sitting_0101_tests.rs` has their listings |
| `sitting_1231_world_tests::a_started_rule_begun_again_costs_no_waiting_one_its_turn` | `6 5 2 8 6 3 4` | `6 5 2`, then `8 3 4`, then `6` | moved. The rule begun again is listed before the one that began it: next tick (e36); the global rule after it sees the write in the same tick (e36) |
| `schedule_mode` | players present from the first tick | they join at the latest measured delay | the history of 2027-01-01. The three rows' answers are unchanged and still those the game showed |
| `koth_port` | a message at tick 6048 | 6049 | a player rule shows it after a global rule's write: one tick later (e36) |
| `testing::tests`, `b` after a global and a player rule start together | 0, strict fails it | 5, strict passes it | e36, e38: the player rule runs first, and there is no other order to try |
| `testing::tests::a_plain_run_says_that_strict_may_fail_only_what_it_can_settle` | with the rule order | with a condition on time | rule order is not doubtful any more; the message is tested with an entry that still is |
| `reliance_tests`, a number where a vector is expected | unknown for the second argument of Distance Between | derived, as for the first; Vector Towards has an entry of its own | e37 read both |
| `refused_constants::a_constant_used_twice_is_assigned_once` | a number 0: 0 + 10 | a number 3: 3 + 3 | e37: (3, 4, 0) beside 7 is 7 from it, so the vector counts as 0 as the second argument too. 3 in place of 0, since a sum of 0 would also be what a missing write leaves |
| `perf_baseline` | | 6 of 465 figures, all of `verify.ovr`: values a second in actions -0.45% (skirmish) and +0.30% (full), each goal | the text is byte for byte the same; the simulator counts it otherwise. No element count moved |

No other expectation changed. Work figures measured before are in
[errata-rule-order-work.md](errata-rule-order-work.md).

## Output, speed and memory against `e7ec74de`

Both compilers' outputs were run in the corrected simulator.

**In the repository** (238 programs, four settings: default, speed, size,
`--no-opt`): every output is byte for byte the same.

**The protected programs** (65, of which 48 compile; counts only, through their
runner):

| | default | speed | size |
|---|---|---|---|
| outputs changed | 7 | 11 | 0 |
| elements | 576,490 to 576,493 (+3) | 577,224 to 577,259 (+35) | 553,276, the same |
| global variables | 2,216 to 2,217 | 2,213 to 2,215 | 2,214, the same |
| player variables, subroutines, rules | the same | the same | the same |
| changed programs that do more work (skirmish, full, brawl at 5, 60 and 300 s) | 0 | 0 | |
| that do less | 1 at 5 s | 2 in full, 1 in brawl | |

One pass makes all 18 differences: `hoist`, which weighs a simulated run.
Without it in both compilers every output is the same. One of the changed
programs is cut short by the simulator at 60 and 300 s at each goal and is
not counted there. In the default world at 60 s one program does 3 units more
of 352 million. The work saved is as small: the moves cost a few elements and
save at most 20 units in 86 million. Nothing was tuned for this.

Compiling the 48, the CPU time summed (medians): default 3.39 to 3.33 s (5
runs), speed 4.20 to 4.06 s and size 5.56 to 5.70 s (3 runs); single runs
spread by more than these differences. Peak memory 28.6 MiB before and after.

Simulator (release build, 15 runs each in random order, the medians): King of
the Hill 1500 s 157 to 151 ms, full 300 s 75 to 69, `verify.ovr` 600 s 83 to
80, `streaks.ovr` 1500 s 43 to 41. Compiling King of the Hill, `verify.ovr`
and the flagship: -1.5% to +0.4%. Peak memory is within 0.5 MiB in every case.
