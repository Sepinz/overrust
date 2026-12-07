# Qualification: a test waits for its players

_2026-12-07, branch `p2/test-wait` on `phase2/main` `58badcc`. Part A of
the join-delay work. Part B, the simulator's join, is S2's
`p2s/join-delay`, which merges after this branch._

## What was wrong

A `#[test]` became a rule that waited one tick, then ran the test. The
sitting of 2026-12-07 measured two things:

* the global rules' first pass runs before any player is present
  (`s1-init-order`);
* the players join about a second later, over several ticks (row J).

So in the game, a test written for 4 players could start with none
present.

## The fix

The test rule now starts with:

```text
Wait Until(Number Of Players(All Teams) >= N, 5);
Wait(0.016, Ignore Condition);
```

* `N` is the test's `players:` setting, or 4 when it gives none. The
  default moved into the compiler (`lower::DEFAULT_TEST_PLAYERS`), and
  `overrust-debug` now uses the compiler's value, so the two cannot
  disagree.
* The tick after the wait lets the players' own join rules run.
* The wait gives up after 5 seconds. A build pasted into a lobby with
  fewer players therefore still runs its test, as it did before.
* `players: 0` keeps the single tick.

Normal builds are unchanged: the wait is only in a test build.

In the simulator as it is on `phase2/main`, the players are seated right
after the first pass. A test now starts two ticks in instead of one.
Reports move by one tick: `0.02 s` becomes `0.03 s`, and an assumption's
`first_tick` 1 becomes 2. The expectations and the examples in
docs/testing.md are updated to match, using output from a real run.

## Review

A rust-reviewer agent read `8f67a06` and found nothing above LOW.

* LOW, fixed in `e84457a`:
  * the docs and a comment said the simulator joins players over
    several ticks;
  * a comment did not say why the join test passes on this base.
* LOW, checked and left:
  * The reviewer thought the example timings in docs/testing.md were
    edited by hand. They are output from a real run.
  * A very short `seconds:` budget loses one more tick.
  * `test_info` is read twice per test. The second read has no
    diagnostics sink, so it cannot give an error twice, and it reads
    the same `players:` as `overrust-debug`.

The behavioural guard has a limit. `a_test_starts_after_its_players_join_rules`
asserts that every join rule has run when the test starts. It passes on
this base even with the wait removed (checked by disabling it), because
the simulator seats the players within the first tick. It bites once
`p2s/join-delay` joins them later. S2 will run it both ways on that
branch: as merged, and with the wait disabled. On this base the change
is pinned by `a_test_waits_for_its_players_to_join`, which checks the
emitted text for the default count, `players: 2` and `players: 0`.

## Evidence

C:\OverRust-durable\qual\p2-test-wait-2026-12-07 (SHA256SUMS).

* Base: `bin/overrust-p2main-58badcc-s1.exe`.
* New: `bin/overrust-p2tw-e84457a-s1.exe`.

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 92 suites, 1019 tests, all ok |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| Compiled output, four modes, 440 inputs | 0 differ |
| Decompile, 109 inputs | 0 differ |
| OverPy corpus, 121 programs, compile and migrate, with and without scripts | 0 differ |
| `overrust simulate` and cost, 440 inputs and the corpus | 0 differ |
| Behaviour and measure | 0 changed outputs |
| `overrust test`, the 8 files with tests, default and `--fidelity strict` (`tests-verdicts.txt`) | 16 of 16 verdicts the same |

Two strict failures are the same on base and new:
`std/tests/players.ovr` and `examples/streaks.ovr`. They rest on
`world.hero-health` and `event.kill-death`, not on the join.
