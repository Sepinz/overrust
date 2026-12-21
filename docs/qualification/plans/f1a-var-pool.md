# F1a variable pool: what the E04 readings decide

Status: plan, not run. A mapping sheet, not a paste: the readings come
from Session 2's hand-written `e04-interleave.ow`
(C:/OverRust-durable/evidence/phase3-sitting-next/pastes/; its 14 cases,
C1 and I1 to I14, as Session 2 lists them; the sha256 is Session 2's to
give, the earlier 12-row file was
`1ba716e52c11826e670ee4b859f846e9db9f4d119bc07d4094c29db9703c314f`).
Session 1 writes no paste for this sitting:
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
* **`NO_YIELD`**: actions with a reading (A1 of 2026-11-28:
  `Damage`, `Heal`, `Kill`, a write that makes a condition true;
  p7-entity-facts E of 2026-12-13, `sched.no-interleaving`: `Set Status`,
  `Create HUD Text` with a `Text Count` trigger, `Kill`, a bot's join and
  leave), and five actions nothing in a condition or event can read:
  `Big Message`, `Small Message`, `Play Effect` (creates no entity),
  `Set Objective Description`, `Log To Inspector`. Effects, beams, icons,
  in-world texts, progress bars and every destroy are yields until read.
* **A1 and p7 E read only the very next action.** Relying on them for a
  value live further along a stretch is an inference; E04's "after 30"
  column is what supports it.
* **Loops**: nothing named in a loop that does not wait in every pass is
  pooled (`TRUST_WAIT_FREE_LOOPS = false`).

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
| I6 to I13 | one action each (`Teleport`, `Damage`, `Heal`, `Kill` by the host, `Respawn`, `Move Player To Team`, `Create Effect` read by `Last Created Entity` and by `Entity Count`, as Session 2 numbers them) | each action by itself, nothing else | the action goes on `NO_YIELD` with the row and date as its reason (for `Damage`, `Heal`, `Kill`: stays); the effect rows lift `create_effect` and, only if the row reads them, beams, icons and destroys | the action is a yield (for `Damage`, `Heal`, `Kill`: taken off `NO_YIELD`); for the effect rows, every effect, beam and icon action stays a yield | every other action without a row |
| I14 | two rules on the same player, each writing a player variable between waits | sharing a player slot between rules of one player | no change | **the pool is unsound and stops** | |

What each yield group costs is in `stats --json` (`merged_trusting_e04_actions`,
`merged_trusting_e04_effects`, `merged_trusting_texts`), and the corpus
figures are in the F1a section of `docs/design/f1-variable-sharing.md`.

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
  100 actions in a row, and A1 and p7 E read only the next action after a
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
