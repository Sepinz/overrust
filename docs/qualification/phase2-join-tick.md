# Qualification: strict always tries the other join tick

_2026-12-07, branch `p2s/join-tick` (`e9c110c`) on `phase2/main`
`d3b1305`. A correctness change to uncertainty detection, approved by the
user as part of the join-tick work (the simulator freeze stays in effect
for everything else)._

## What changed

* `overrust test --fidelity strict` re-runs every passing test that has
  players in its world under `Schedule::join_next_tick`, whether or not it
  recorded `sched.join-tick`. The detector sees a variable shared across
  the join window only. `tests/join_tick_impact.rs` found 460 runs that
  differ with the join tick, and the detector missed 374 of them: join
  rules stamping a time, player timers against global rules' timers.
  A verdict that changes fails the test, with the alternative named.
  Strict now takes about twice as long for a test with players.
* `bench/backup.py` keeps off the GitHub mirror whatever `LOCAL-ONLY.txt`
  at the top of the store lists (`docs/backups.md`). Evidence folders
  holding programs compiled from the licensed corpus outside `qual/` had
  no rule that could tell them by name.

New tests: `strict_fails_a_test_that_needs_the_players_in_the_first_tick`
(a join rule stamps the time, the test asserts it a second later: the
detector is silent, strict fails it) and
`strict_passes_a_test_that_holds_at_either_join_tick`.

## Effect on the repository's tests

`overrust test --fidelity strict` on all 8 `.ovr` files with tests, with
`overrust-fgp-5085349` and `overrust-jt-e9c110c`: byte-identical output.
The three strict failures there were already present and rest on other
unknowns (`players.ovr`: `world.hero-health`; `streaks.ovr`:
`event.kill-death`). Evidence:
`C:\OverRust-durable\evidence\join-tick-2026-12-07\strict`.

## Qualification

`C:\OverRust-durable\qual\join-tick-e9c110c` (sealed): fmt, clippy,
workspace (release), build, generators at 2000, fuzz at 200,000, MSRV,
fold_exact, fold_exact experimental, debugger, numerics mode, recursion
spill: all 12 rc=0. Compiler output is unchanged: no compiler code is
touched.

## Review

Session 1 reviewed `e9c110c`: no defects. The forced alternative can only
settle reliances the run recorded, so it hides nothing else. LOW, done: the
doubled strict cost is stated in `docs/testing.md`.

## Open

* The join tick itself, and where a starting player goes when a
  first-pass bot takes their slot: probes `jt-tick`, `jt-slot` and
  `jt-slot-fill` in `C:\OverRust-durable\evidence\join-tick-2026-12-07`,
  waiting for the in-game sitting.
* The mirror already holds corpus-derived files pushed before this change
  (`evidence/s6-action-events/s-1-*.ow`, and 78 files of
  `evidence/first-global-pass-2026-12-07/outputs*` from backup `ae9e738`).
  Whether to purge them from its history is the user's decision.
