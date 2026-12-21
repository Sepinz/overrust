# F1a variable pool: what the E04 readings decide

Status: plan, not run. A mapping sheet, not a paste: the readings come
from Session 2's hand-written `e04-interleave.ow` (sha256
`1ba716e52c11826e670ee4b859f846e9db9f4d119bc07d4094c29db9703c314f`,
C:/OverRust-durable/evidence/phase3-sitting-next/pastes/), plus the two
rows Session 2 is adding (`Last Created Entity` after `Create Effect`,
two rules on the same player). Session 1 writes no paste for this sitting:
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
  `Create HUD Text`, `Kill`, a bot's join and leave), and display-only
  actions (messages, texts, effects, icons, `Log To Inspector`).
* **Loops**: nothing named in a loop that does not wait in every pass is
  pooled (`TRUST_WAIT_FREE_LOOPS = false`).

## Rows

"In between" is the expected `0`; "later" is `1 or more`. A row "passes"
when it reads `0, then 1 or more`; it "fails" when the in-between count is
not 0 (the other rule ran between the two actions). A "later" of 0 means
the trigger did not fire, and the row says nothing (inconclusive).

| Row | What it reads | Decision in varpool it supports | On a pass | On a fail | Stays refused either way |
|---|---|---|---|---|---|
| C1 | control: a write, then `Wait 0.25`, is seen by the other rule (expected `1`) | none: the instrument works | read the I rows | the run is void; no I row counts | |
| I1 | a global write that makes a global rule's condition true | `set_global_var` and the other writes in `CONTROL` are no yield; the premise of the whole pool and of the default shared temporaries (A1) | no change (A1 read again) | every write is a yield: the pool pools nothing that a write separates from its read, so in effect nothing; and the default `_tmp` pool's premise (A1) is contradicted: escalate, it is not F1a's alone | reads by the condition itself (conditions are re-evaluated) |
| I2 | a write, then `Call Subroutine` | calls stay a yield now; a pass would allow a later change: a call of a subroutine that never waits inside the caller's stretch (what `alloc.rs` already does for locals; the size goal loses most hoist temporaries to outlined calls without it) | no change now; the change is a separate proposal with its own tests | calls stay a yield, and `alloc.rs`'s call offsets (default) are reviewed | a value read after a call that writes or reads it |
| I3 | a write, then a loop of 300 turns with no wait | none: `TRUST_WAIT_FREE_LOOPS` stays false whatever this reads, since a pass covers loops of at most 300 turns and nothing bounds a loop's turns at compile time | no change | no change to the pool; the default `_tmp` pool and hoisting (which move values within such loops) are reviewed | everything named in a loop that does not wait in every pass |
| I4 | a write, then 100 actions in a row | the pool lets a value live across any number of actions with no yield between; this reads 100 | no change; stretches longer than 100 actions stay unread (not bounded by the code today: an open decision for the owner, see below) | a stretch length bound becomes a yield (every N actions), and the default `_tmp` pool is reviewed | |
| I5 | a player-variable write that makes a player rule's condition true | `set_player_var` in `CONTROL`; pooling player variables of rules that run on the same player | no change | player-variable writes become yields: in effect no player variable is pooled (the global pool stays if I1 passes) | player variables read on another player than the event player, in rules with no event player, and in `left` rules |
| I6 | `Teleport`, a rule on the position | `teleport` is a yield today (not on `NO_YIELD`) | add `("teleport", "E04 I6, <date>")` to `NO_YIELD` | stays a yield | |
| I7 | `Damage` by the host | `damage` on `NO_YIELD` (A1) | no change | remove `damage` from `NO_YIELD` | |
| I8 | `Heal` by the host | `heal` on `NO_YIELD` (A1) | no change | remove `heal` from `NO_YIELD` | |
| I9 | `Kill` by the host | `kill` on `NO_YIELD` (A1, p7 E) | no change | remove `kill` from `NO_YIELD` | |
| I10 | `Respawn`, a rule on being alive | `respawn` is a yield today | add `respawn` to `NO_YIELD` | stays a yield | `resurrect` stays a yield: not read |
| I11 | `Move Player To Team`, a rule on the team | `move_player_to_team` is a yield today | add it to `NO_YIELD` | stays a yield | |
| planned | `Last Created Entity` read by a rule's condition after `Create Effect` | the display-only entries of `NO_YIELD` (effects, icons, texts, messages) | no change | remove every creating display action (`create_effect`, `create_beam_effect`, `create_icon`, `create_in_world_text`, `create_progress_bar_*`, `play_effect`) from `NO_YIELD`; destroys and messages follow unless a row clears them | |
| planned | two rules on the same player, each writing a player variable between waits | pooling a player slot across rules of one player | no change | player variables are pooled only within one rule: a player slot's members must come from one rule and the subroutines only it runs | |

Each change on a fail makes the pool share less, never more; a pass adds
only the one action read to `NO_YIELD`, with the reading's id and date as
its reason. No row flips `TRUST_WAIT_FREE_LOOPS`.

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

* **Stretch length (I4).** A pass reads 100 actions in a row. The pool
  (like the default shared temporaries) has no bound on a stretch's length.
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
* **Session 1's own probes** (re-evaluated reader of a reused slot as the
  positive control; actions on `NO_YIELD` with no reading, such as
  `Log To Inspector`): paused for this sitting at the coordinator's
  request. Until read, the display-only entries rest on the planned E04
  row above.
