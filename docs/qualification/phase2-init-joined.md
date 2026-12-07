# Qualification: player variables set on Player Joined Match (row 2j D4)

_2026-12-07, branch `p2/init-joined` on `phase2/main` `aa8d687`. Applies a
finding of the in-game sitting of 2026-12-06 (evidence:
C:\OverRust-durable\evidence\sitting-2026-12-05)._

## What changed

The rule `OverRust: initialize player variables` was on `Ongoing - Each
Player`. In game it ran after the program's own `Player Joined Match` rules
and wiped what they set: the localisation probe's `joined` rule wrote
`5 7 7 6` and the HUD read `0 0 0 0` (row 2j D4). The rule is now on `Player
Joined Match`, listed right after `OverRust: initialize globals` (when there
is one) and before every rule of the program. With it the same probe read
`5 7 7 6`, and a dummy bot made later was initialised too (row 2j D4 and D9,
`requests\s1-init-joined.ow`).

It still runs once per player: for every player present at the start and
for each player who joins later. The old rule had no conditions, so it
never ran again on a team or hero change; nothing relied on that. The
server-load estimate no longer counts a per-tick check for it: in
`tests/perf/baseline.txt` only the `features` rows change, condition checks
falling (full 876.2 to 128.6, skirmish 375.2 to 126).

Its order at the start against the first pass of `Ongoing - Global` rules
was not measured when this branch merged, and the docs said so. The game
was then asked (`requests\s1-init-order.ow`, run 2026-12-07,
`observed\s1-init-order.txt`): a no-wait global rule counted 0 players at
its first pass, the host's `hp`, initialised from a global as `base * 2`,
read 10, the host's player count at its join 1 and the bot's 2. So global
rules make their first pass before any player is in the match, and a
player initialiser reads the globals' initialised values; the docs now say
so (`p2/init-order-docs`). OverPy input keeps OverPy's own rule, on
`Ongoing - Each Player`.

Tests: `tests/init_joined.rs` holds the rule's event and place under every
goal, unoptimised, every experimental pass and portable, and fails on the
previous lowering. `tests/behaviour/init_joined.ovr` runs in the simulator
in every mode: with the previous lowering all four checks fail there, now
that the simulator runs a player's join rules first (Session 2's `eb7630e`,
merged in `aa8d687`).

## Review

A rust-reviewer agent read `3acb856` and found nothing critical or high.

* MEDIUM, fixed in `b3ffa87`: the comment and docs said the rule runs
  "before every rule", but only the order against the player's own rules
  is measured. They now say what is not measured, and a probe is requested.
* MEDIUM, fixed in `b3ffa87`: the test checked the rule only against the
  `joined` rule, and only under the three goals.
* LOW, fixed: a dangling path in the behaviour program's header; no
  CHANGELOG entry; no note on OverPy input.
* LOW, kept: the behaviour test covers the start-of-match join in one world
  (D9 measured a later join in game).

A second read, of `b3ffa87`, found nothing critical or high. MEDIUM, fixed
after the run (docs only): the CHANGELOG entry lacked the not-measured
caveat. LOW, kept: "exactly second" in the test holds for its program (it
has a global initialiser and no rule the Inspector pass would add ahead);
its loop checks only that the program's rules exist, which exactly-second
already implies are later.

## Evidence

Base: `bin/overrust-p2main-aa8d687-s1.exe`. Runs in
C:\OverRust-durable\qual\, each with SHA256SUMS:

* `p2-init-joined-2026-12-07` (`92bcb7b`, on `980d815`): void
  (VOID.txt). The simulator did not run a player's join rules first, so the
  behaviour test passed either way.
* `p2-init-joined-2026-12-07b` (`3acb856`): void, stopped during its tests
  for the first review's findings (VOID.txt).
* `p2-init-joined-2026-12-07c` (`b3ffa87`), qualifying: fmt, clippy, MSRV
  0; 1007 tests in 91 suites pass; compare, simulate and behaviour 0. Five
  changed outputs per mode, each the rule's event line. Decompile and OverPy
  are unchanged. One program behaves differently, as intended:
  `verify/language-detect.ovr` D4 reads `0 0 0 0` with the base and
  `5 7 7 6` with the branch, as the game did with the fix. measure exits 1
  for that program alone; elements +0 and work +0.0/s throughout.
