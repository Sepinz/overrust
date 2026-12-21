# F1a variable pool: what the E04 readings decide

Status: read in game 2026-12-21 (see "Readings" below). A mapping sheet, not a paste: the readings come
from Session 2's hand-written
C:/OverRust-durable/evidence/phase3-sitting-next/pastes/e04-interleave.ow
(C1 and I1 to I14, as Session 2 numbers them; its sha256 is the one in
Session 2's spec/experiments.json, not repeated here because the paste may
still change). Session 1 writes no paste for this sitting:
its own probe outline (VP1 to VP5) is paused, and the labels VP1, ...
stay free for a later sitting. "F1a" in this file's name is the roadmap
item; the 2026-12-12 reading of that name is unrelated.

The pool is `--experimental var-pool`, code in
`crates/overrust-compiler/src/varpool/mod.rs`. It shares a slot between
variables that hold nothing where the rule may yield. What counts as a
yield is the question E04 reads:

* **Always a yield** (no reading changes this sheet's plans): `Wait`,
  `Wait Until`, `Call Subroutine`, `Start Rule`, `Loop`, `Loop If`, and
  every action on neither allow-list below. A new catalog action is a
  yield (`varpool::yields`, tested by
  `the_allow_lists_name_catalog_actions_and_nothing_else_is_trusted`).
* **`CONTROL`**: variable writes and control actions, never a yield.
* **`NO_YIELD`**: actions read with a rule already waiting to run
  (p7-entity-facts E of 2026-12-13, `sched.no-interleaving`, a rule
  waiting on `e_armed` throughout: `Kill`, `Set Status`, `Create HUD Text`
  with a `Text Count` trigger, a bot's creation and destruction; one
  trial, the next action only), and five actions nothing in a condition or event can read:
  `Big Message`, `Small Message`, `Play Effect` (creates no entity),
  `Set Objective Description`, `Log To Inspector`. Effects, beams, icons,
  in-world texts, progress bars and every destroy are yields until read.
* **`Damage` and `Heal` are yields** until E04 I7 and I8 read them. A1
  (verify/verify.ovr) watched only each action's own event, which arrives
  a tick late anyway, with no other rule waiting; p7 E's `Damage` and
  `Heal` had a null source and may have done nothing. Neither is cited.
* **p7 E (and A1 for a write that makes a condition true) read only the
  very next action.** Relying on them for a value live further along a
  stretch is an inference; E04's "after 30" column is what supports it.
* **Loops**: nothing named in a loop that does not wait in every pass is
  pooled (`TRUST_WAIT_FREE_LOOPS = false`).

## Readings (2026-12-21)

E04 was read in game on build 2.26.0.1 - 156318.1: three rounds, one host,
one bot, one build; every control held. Evidence (read-only):
C:/OverRust-durable/evidence/sitting-2026-12-21/shots/8-e04-stage99.png and
NOTES.md there; values checked by the coordinator.

| Row | Read | Outcome | Change in varpool (commit after e527e954) |
|---|---|---|---|
| C1 | held | instrument works | none |
| I1 global write | 0 0 1 | pass | none: the premise stands |
| I2 Call Subroutine | 0 0 1 | pass | none (calls stay yields in the pool); the default-output assumption stands |
| I3 a 300-turn wait-free loop | 0 0 1 | pass, for that loop only | none: `TRUST_WAIT_FREE_LOOPS` stays false |
| I4 100 actions in a row | 0 0 1 | pass | none |
| I5 another player's variable | 0 0 1 | pass | none |
| I14 the host's own variable | 0 0 1 | pass | none |
| I6 Teleport | 0 0 1 \| 0 0 1 | pass | `teleport` on `NO_YIELD` |
| I7 Damage (host source) | 0 0 1 \| 0 0 1 | pass | `damage` on `NO_YIELD` |
| I8 Heal (host source) | 0 0 1 \| 0 0 1 | pass | `heal` on `NO_YIELD` |
| I9 Kill | 0 0 1 \| 0 0 1 | pass | `kill` stays, now cites E04 I9 |
| I10 Respawn | 0 0 1 \| 0 0 1 | pass | `respawn` on `NO_YIELD` |
| I11 Move Player To Team | 0 0 0 \| 0 0 1 | inconclusive (the move probably did nothing) | stays a yield |
| I12, I13 Create Effect (Last Created Entity, Entity Count) | 0 0 1 \| 0 0 1 | pass | `create_effect` on `NO_YIELD`; beams, icons, other effects and every destroy stay yields |

`Set Status`, `Create HUD Text` and the dummy-bot actions keep p7 E as
their source (one trial, next action only). In-world texts and progress
bars were not read and stay yields. The limits of the reading (three
rounds, one host, one bot, one build, stretches of at most 100 actions
read) are stated in the code next to `E04`.

The table below is the plan as written before the sitting; the outcomes
above follow it.

## Rows

"In between" is the expected `0`; "later" is `1 or more`. A row "passes"
when it reads `0, then 1 or more`; it "fails" when the in-between count is
not 0 (the other rule ran between the two actions). A "later" of 0 means
the trigger did not fire, and the row says nothing (inconclusive).

| Row | What it reads | Decision in varpool it supports | On a pass | On a fail (in-between not 0) | Stays refused either way |
|---|---|---|---|---|---|
| C1 | control: a write, then `Wait 0.25`, is seen by the other rule (expected `1`) | none: the instrument works | read the I rows | the run is void; no I row counts | |
| I1 | a global write that makes a global rule's condition true | the premise of the whole pool: writes (`CONTROL`) are no yield | no change | **the pool is unsound and stops**: `var-pool` is withdrawn, and the default shared temporaries (A1) are escalated | |
| I2 | a write, then `Call Subroutine` | none in the pool: calls are yields already | no change | no change to the pool; a default-output assumption breaks (`alloc.rs` keeps a caller's temporaries live through a call of a subroutine that never waits): escalated as a default-output defect | a value live across any call |
| I3 | a write, then a loop of 300 turns with no wait | loops of at most 300 turns only; nothing bounds a loop's turns at compile time | `TRUST_WAIT_FREE_LOOPS` stays false; no change | no change to the pool; hoisting and the default temporaries in such loops are reviewed | everything named in a loop that does not wait in every pass |
| I4 | a write, then 100 actions in a row | stretches of at least 100 actions with a value live across them | no change; longer stretches rest on inference (open decision below) | **the pool is unsound and stops** | |
| I5 | a player-variable write that makes a player rule's condition true | player-variable writes are no yield | no change | **the pool is unsound and stops** | |
| I6 to I13 | one action each (`Teleport`, `Damage`, `Heal`, `Kill` by the host, `Respawn`, `Move Player To Team`, `Create Effect` read by `Last Created Entity` and by `Entity Count`, as Session 2 numbers them), in two groups: "own rule" (a rule on the action's own event or state) and "waiting flag" (a rule already waiting to run when the action happens: the real yield test) | each action by itself, nothing else | pass = both groups start `0 0` and the waiting group ends in `1`: the action goes on `NO_YIELD` with the row and date as its reason (`Kill` stays, now with two readings); the effect rows lift `create_effect` only, beams, icons and destroys stay yields | anything else: the action is a yield (`Kill` taken off `NO_YIELD`, and p7 E is reviewed); for the effect rows, every effect, beam and icon action stays a yield. A waiting group that never ends in `1` is inconclusive: no change | every other action without a row |
| I14 | two rules on the same player, each writing a player variable between waits | sharing a player slot between rules of one player | no change | **the pool is unsound and stops** | |

What each remaining yield group costs is in `stats --json`
(`merged_trusting_e04_inconclusive`: `Move Player To Team`;
`merged_trusting_effects`: beams, icons, effect and icon destroys;
`merged_trusting_texts`), and the corpus figures are in the F1a section of
`docs/design/f1-variable-sharing.md`.

A fail either withdraws the pool or makes it share less, never more; a
pass adds only the one action read to `NO_YIELD`, with the reading's id
and date as its reason. No row flips `TRUST_WAIT_FREE_LOOPS`.

## What no row changes

Whatever E04 reads, the pool never shares a variable that is:

* live across `Wait`, `Wait Until`, `Call Subroutine`, `Start Rule`,
  `Loop`, `Loop If` or an action on no allow-list;
* read before it is written in a rule or subroutine (another rule's
  value, a default 0, the state a rule starts in);
* read in a loop while live at the loop's head (a value the back-edge
  carries), or a `For` counter;
* read by a rule condition, `Wait Until`, a re-evaluating action (HUD,
  effect, in-world text, `Chase`, `Start ...`) or named bare;
* named in a `left` rule or what it calls, in disabled code, in a body
  with `Skip`/`Skip If`, or pinned (`#[index(n)]`, `globalvar x N`);
* a player variable on any player other than the event player, or in a
  rule that may run with no event player;
* in a test's, a stitched mode's or the debugger's build (the pool does
  not run there).

## Open for the owner

* **Stretch length (I4) and distance from the trigger.** A pass reads
  100 actions in a row, and p7 E reads only the next action after a
  trigger. The pool (like the default shared temporaries) has no bound on
  a stretch's length or on how far past an allowed action a value lives.
  Whether to add one is a decision for after the sitting.
* **Author variables.** The pool merges variables the source declares
  (`global`, `globalvar`) when they are pure temporaries. The author then
  loses, for those variables only: the Inspector's name (the slot shows as
  `_poolN`), the value left after the rule ends (another temporary may
  overwrite it; nothing in the program reads it, or the variable would have
  been refused), and an in-game watch by name. The debugger's builds and
  `overrust test` do not pool, so watches there are unchanged.
  `stats --json` reports what the pool saves with compiler temporaries
  only (`merged_temps_only`) next to the full count, so the owner can
  choose.
* **Session 1's own probes** (a re-evaluated reader of a reused slot as
  the positive control): paused for this sitting at the coordinator's
  request. The five actions on `NO_YIELD` without a reading rest on the
  argument given for each in the code, not on a probe.
