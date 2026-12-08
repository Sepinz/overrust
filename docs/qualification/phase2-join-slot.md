# Qualification: a bot giving way in any slot, and a player who left

_2026-12-08, branch `p2/join-slot-measured` on `phase2/main` `658bd95`.
Follows [phase2-join-delay.md](phase2-join-delay.md)._

## What was measured

Session 2's sitting of 2026-12-08
(`evidence/join-tick-2026-12-07`, section O, runs o1 to o6, each
repeated) put first-pass dummy bots in Team 1 slots 0 and 1 and Team 2
slot 0, with the host alone or with two lobby AIs:

* A bot in any starting player's slot, on either team, is removed when
  that player joins. With the host alone, the bots in the other slots
  stay.
* `Player Left Match` fires once for each removed bot.
* There, `Event Player` is already a missing entity: `Is Dummy Bot`
  False, `Hero Of` 0, `Team Of` All Teams, `Slot Of` 0. The same
  readings hold for those bots seconds later.
* The bot leaves 1 tick (the host, 16 ms) to 2 ticks (lobby AI, 31 ms)
  after the player joins.

## The change

* `sched.join-slot-other` and `sched.join-slot-left` move from unknown to
  measured.
* New, assumed: `sched.join-slot-tick`. The simulator still removes the
  bot in the join's own tick. Modelling the delay would mean deciding
  what the game shows while the bot and the player are both present,
  which is not measured. It is recorded wherever a bot gives way.
* A correction: for a player who has left, the simulator gave the
  player's last `Hero Of`, `Team Of` and `Slot Of`. They now read as
  measured: 0 (Null), All Teams, 0 (Null). Null compares equal to 0 and
  prints as 0.

Not changed, because not measured: `Health`, `Is Alive` and the other
values of a player who left keep their last state; a player not yet
seated keeps its configured values; a `Player Left Match` rule with a
team or hero filter is matched against the player as they were.

`a_bot_in_another_players_slot_gives_way` records the values at each of
the two events. On the base it reads `0|Ana Team 1 1|Ana Team 2 0`; with
the change, `0|0 All Teams 0|0 All Teams 0`.

## Review

A rust-reviewer agent read each round.

| Round | Commit | Found | Outcome |
|---|---|---|---|
| 1 | `6694a6e` | BLOCK: the missing-entity reading also covered `Health`, `Is Alive` and `Is Dead`, which are not measured, and players not yet seated | `7e63039`: only `Hero Of`, `Slot Of` and `Team Of`, only for a player who left; the test records each event and compares with 0 and All Teams |
| 2 | `7e63039` | LOW: `Is Dummy Bot` no longer asserted; docs wording | this commit: asserted again; docs say the readings are measured for a bot that gave way |

LOW, left: the optimiser's rewrite of `Hero Of(Event Player) == Hero(X)`
into a rule filter is not equivalent on a `Player Left Match` rule in
the simulator, which matches filters against the player as they were.
What the game does with a filtered leave rule is not measured.

Qualification `p2-join-slot-2026-12-08` is void (`VOID.txt`): it was
stopped on the round 1 review.

## Evidence

C:\OverRust-durable\qual\p2-join-slot-2026-12-08b (SHA256SUMS).

* Base: `bin/overrust-p2main-658bd95-s1.exe`.
* New: `bin/overrust-p2jsm-7e63039-s1.exe`.

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 93 suites, 1029 tests, all ok |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| Compiled output, four modes, 440 inputs | 0 differ |
| Decompile, 109 inputs | 0 differ |
| OverPy corpus, 121 programs, compile and migrate, with and without scripts | 0 differ |
| `overrust simulate` and cost, 440 inputs and the corpus | 0 differ |
| Behaviour and measure | 0 changed outputs |
| `overrust test`, the 8 files with tests, default and `--fidelity strict` | 16 of 16 the same |

No input exercises a bot giving way or a player who left, so no output
moves. The two strict failures (`std/tests/players.ovr`,
`examples/streaks.ovr`) are the same on base and new.
