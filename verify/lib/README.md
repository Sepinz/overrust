# verify/lib: independent checks for the `entity` and `ui` libraries

This is the verification infrastructure from
`C:\OverRust-durable\evidence\phase3-sim\lib-verify-design.md`, sections 2 to 5.
It is stdlib-only Python and stands apart from the simulator and the compiler.
It was written from the contract (design section 2), not from their code.

| Path | What it is |
|---|---|
| `refmodel/` | The reference model. `contract.py` holds rows C1–C35, T8 and X1–X3 with their status. `params.py` makes every non-measured fact a parameter. `pools.py` holds the game-layer state machine. `libspec.py` expands the RFC library operations. `obs.py` holds observations, the UNKNOWN sentinel and the comparison. |
| `gen/` | `lib_mutants.py` builds mutated copies of std/entity.ovr in a scratch checkout. `generate.py` is the seeded generator: phases warmup, fill, churn, lifecycle, probe, audit, final. `oracles.py` holds the 14 oracle checks O1–O14. `mutants.py` holds the library mutants and model mutants (3.6). `shrink.py` is the shrinker. `ops.py` is the canonical JSON form (schema 1, sha256). |
| `diff/` | `emit.py` lowers a sequence to an OverRust program that records observations. `sim.py` runs `overrust simulate --json` and decodes it. `run.py` is the differential runner and classifier. `libemit.py` and `librun.py` are library mode: the same sequences calling the real std::entity (lib-entity 435897f and its fix round 0fb6ad6) or std::ui (lib-ui 2344486 and lib-ui-3 067ce5c). |
| `pastes/` | The in-game pastes P1–P7. `gen.py` writes them (P5 `p5.py`, P6 `p6.py`, P7 `p7.py`); `EXPECTED.tsv` gives the expected reading for each parameter value, and `MANIFEST.tsv` the sha256 of each paste. |
| `test_*.py` | The tests. |

A reading that is inconclusive leaves its parameter unknown; it never becomes a fact. An unknown field is skipped and counted, never compared. A state-changing unknown taints every later observation.

## Running

```sh
# the binary is never guessed: name the build (a stale build gave a false C19 finding)
export OVERRUST=/path/to/phase3-main/target/release/overrust.exe

# all tests (test_diff's end-to-end tests are skipped without $OVERRUST)
for t in verify/lib/test_*.py; do python -I "$t"; done

# the differential run; the report records the binary's path, sha256 and git describe
python -I verify/lib/diff/run.py --n 60 --seed 1000 --mutants --out r.json --save findings/

# the pastes: write, compile, simulate, hash (P7 needs a lib-entity 435897f build, P5 and P5-ui a lib-ui-3 067ce5c one)
python -I verify/lib/pastes/gen.py --overrust <main build> --entity-overrust <435897f build> --entity-fix-overrust <lib-ui-3 067ce5c build> --ui-overrust <lib-ui-3 067ce5c build>

# library mode: the real std::entity against the model and the hand-lowered control
python -I verify/lib/gen/lib_mutants.py [--lib entity|entity@0fb6ad6|ui|ui@067ce5c] --checkout <scratch checkout> --out mutbin --pristine <its build>
python -I verify/lib/diff/librun.py [--lib ...] --n 60 --seed 1000 --overrust <its build> --mutant-bins mutbin --lib-checkout <checkout>
```

`run.py` runs N sequences from seed S. It cycles through game/lib × regression/probe and lowers each sequence through `libspec`. It runs the sequence through `overrust simulate --json --scenario bots` and compares the result with the model under every hypothesis for the unknowns the sequence touched (at most 256), keeping the best one. Each remaining difference falls in one class:

* **measured / derived / assumed**: the simulator differs from a fact of that status. The rows are listed.
* **unknown**: the field depends on a parameterised unknown. The parameters are listed.
* **unexplained / runner**: a model or runner bug, to be fixed here.

`--mutants` also scores the model mutants. A model mutant is killed when it agrees with the simulator less well than the true model does.

## Parameters

The defaults are those of the design. `unknown` means a sequence that consults the parameter is a probe. The parameter is not a fact until an in-game reading decides it (see `pastes/EXPECTED.tsv`).

| Parameter | Row | Status | Default | Values | Paste |
|---|---|---|---|---|---|
| `entity_cap` | C1 | measured | 128 | | P2 I3 |
| `text_cap` | C2 | measured | 128 | | P1 T1 |
| `bars_share_text_cap` | C3 | measured | yes | yes, no | P1 T4 |
| `text_slot_same_tick` | C9 | measured for HUD texts (C9b assumed for the others) | yes | yes, no | P1 T5 |
| `entity_refused_lce` | C10 | measured | null | null, keep | P1 T0 |
| `text_refused_lti` | C11 | measured | keep | keep, null | P1 T1–T3 |
| `id_reuse` | C13 | unknown | | never, possible | P2 |
| `lce_after_wait` | C16 | measured | global_last | global_last, own_last | P6 A1 |
| `exists_after_destroy.effect` | C17 | measured | yes | | P3 D0 |
| `exists_after_destroy.{icon,beam}` | C18 | measured | no, yes | yes, no | P3 D4 |
| `exists_after_leave.icon` | C19 | measured | no | | P4 V2 |
| `exists_after_leave.{effect,beam}` | C19b | unknown | | yes, no | |
| `destroy_null`, `destroy_dead` | C20 | measured | noop | noop, fault | P3 D1, D2; P6 W4 |
| `destroy_wrong_kind` | C21 | measured for three pairs (C21b assumed for the others) | noop | noop, destroys | P3 D3 |
| `destroy_effect_removes_beam` | C22 | measured for Destroy Effect (C22b, Destroy All Effects, assumed) | yes | yes, no | P3 D4 |
| `burst_limit` | C23 | assumed | none (generator stays at ≤20 a tick, ≤8 in game) | | |
| `leave_removes_own.hud` | C26 | measured | yes | | |
| `leave_removes_own.{effect,icon}` | C28 | measured | yes | yes, no | P4 V1, V2 |
| `leave_removes_own.{beam,world,hud_bar}` | C30 | measured | yes | yes, no | P4 V3, V4; P6 W5 |
| `leave_removes_own.world_bar` | C30b | unknown | | yes, no | |
| `leave_removes_viewer_only.{effect,icon}` | C29 | measured | no | yes, no | P4 V5 |
| `leave_removes_viewer_only.hud` | C27 | measured | no | | P6 W1 (a count repeat of L6) |
| `leave_removes_viewer_only.{beam,world,bars}` | C27b | unknown | | yes, no | |
| `left_event_on_bot_leave` | T8 | measured | yes | | P4 V6 |
| `left_rule_reads_leaver` | C32 | measured | no | yes, no | P4 V6 |
| `leaver_exists_in_left_tick`, `leaver_equals_stored` | C33 | measured | no, yes | yes, no | P4 V6 |

The measured rows of 2026-12-13 come from one sitting (game 2.26.0.0-155905.1, one host and dummy bots). Every leaver was a dummy bot destroyed by Destroy Dummy Bot; a human leaving (C31) was not checked. `id_reuse` stays unknown: no reuse was seen in P2's cycles, which is bounded evidence.

Rows the model takes as given: X1 (assumed: a leave removes nothing it does not concern), X2 (assumed: Create Dummy Bot sets Last Created Entity to the bot), X3 (assumed: a live entity's Entity Exists is True) and C34. C23, C31 and C35 are out of the model.

Some rows were measured on some kinds only, so the other kinds rest on assumed rows. The runner classes a difference resting on one of these as *assumed*, never as a discrepancy:

| Measured | Assumed |
|---|---|
| C7: counts update in the destroy's tick, effects only (pools E3a) | C7b: icons, beams, texts |
| C9: a freed HUD text slot is usable by a HUD text in the same tick (P1 T5) | C9b: the other text kinds, and across kinds |
| C21: Destroy Effect (icon), Destroy Icon (effect), Destroy HUD Text (in-world text) do nothing (P3 D3) | C21b: any other wrong pair |
| C22: Destroy Effect removes a beam (P3 D4) | C22b: Destroy All Effects |
| C14: an id is never Null or 0, effect and text ids only (U3–U4) | C14b: icon and beam ids |

C8 (a freed slot is usable in the same tick) was measured on effects (E3a) and, as C8b, on icons and beams (P7 B).

## Pastes

| Paste | Rows | Control rows | sha256 (.ow) |
|---|---|---|---|
| `p1-textcap` | C3, C9, C11 | T0, T1, T4 | see MANIFEST.tsv |
| `p2-ids` | C13 | I0, I3 | |
| `p3-destroys` | C17, C18, C20–C22 | D0, D1 ×2, D4 made | |
| `p4-leave` | C28–C30, C32, C33 | V0 ×3, V1–V6 made ×3 | |
| `p6-leave-texts` | C27, X1, C20, C16, C26, RFC 0002 q12, q13 | W0, W1–W3 made, W4 made, W4 a live destroy, A1 the other rule created, W5 three texts made, W6 made, W7 three texts made (and ALWAYS/NEVER read by eye), I three bots and a text per player | |
| `p5-entity` | std::entity E1–E4 (the fix round's library, the glue as of 067ce5c: E3's own flag) in a small mode: auras in a pool, `Hud::create`; C28/Q3/Q5 (E2's sweep of the leaver's own aura), Q8 | S1–S7 accounted, S6 budgets and `Hud::create`, S7 reset | lib-ui-3 067ce5c build |
| `p7-entity-facts` | (a) C33/C34 leaver at +0/+1/+2 ticks, (b) C8b/C13 same-tick reuse at 128, (c) Q8 load over 60 s, (d) C11 text cap through `Pool<Hud>`, (e) interleaving | A, B, D, E all rules fired, C 60 samples | lib-entity 435897f build (D reads `Hud::adopt`, gone in 0fb6ad6) |
| `p5-ui` | std::ui U1 verbatim and U2 (its body naming the paste's handles); every function at the text cap; C27 | S1–S6 | lib-ui-3 067ce5c build (the first round, 2344486, is `p5ui.source_2344486`, an oracle only) |

Each paste shows a top line `N passed N failed`, a report code (one bit per control row) and `stage 99` when it has finished. Every header is a fixed label of at most 40 characters; readings and verdicts are in the subheader. INFO rows name the hypothesis each reading matches. A reading about an entity counts only if a control row shows the entity was made; otherwise its INFO row says "not decided". V6 says "rule did not run" when the left rule never fired.

`pastes/gen.py` compiles the pastes with the pinned build: origin/phase3/main 67964c6 built in this worktree, sha256 `9c736e64674eee1f8efbf27331a169a89da287a1d453e8baabda310a9a0302c8`. `MANIFEST.tsv` names it by that worktree's describe at generation time (now `v1.0.0-rc.4-128-g4d553cd8`; the sha256 is what identifies it); the commits after 67964c6 touch `verify/lib` only. P7 is compiled with lib-entity 435897f, P5 and P5-ui with lib-ui-3 067ce5c (its std/entity.ovr is the fix round's, 0fb6ad6), named on MANIFEST's second to fourth lines; each of their EXPECTED cells names its build. The P1-P4 .ow bytes are the same as on 979dbfe, d5d1361 and fd84d7e; P6 has rows W5-W7 and I since lib-qual; W7 and I end with texts read by eye at the top of the screen, which the simulator cannot show. The script also runs each paste through that build's simulator and refuses to write anything if a control row fails there. P3 was rewritten on 2026-12-13 with that same build (`gen.py --only p3-destroys`): the game refuses a literal `Null` in the four text destroys at import, so they take a variable set to Null. `EXPECTED.tsv` keeps the reading for each hypothesis, a column with what that simulator showed, and a last column with what the game showed (`game.py`). Predictions are never rewritten. On this build, P4 V6 shows the left rule running: tag 42, Exists 0, equals the stored reference, and Destroy Effect of the leaver's handle gives -1. On P6 the simulator shows all three texts staying (W1-W3 0), the removed icon's destroy harmless (W4 0), and Last Created Entity and Last Text ID taking the other rule's ids after the wait (A1 2). That column is a smoke test, not evidence.

**Run in game on 2026-12-13** (notes: `C:\OverRust-durable\evidence\sitting-2026-12-13\NOTES.md`, runs 1 to 9). All eight pastes finished at stage 99 and every control passed but one: P7 E, whose heal had no healer, so no Player Received Healing rule ran and its heal row is inconclusive (P9, run 25, showed the cause). Its Damage had no damager either, and such a Damage raised no event on 2026-11-28 (`verify/verify.ovr`, A1), so the damage rule that did run may have been set off by something else (the burning status, the kill): that row is doubtful. The simulator still passes this control under `--scenario bots`, because the stand-in world's own random damage and healing run the two rules. P3 was run as `variants/p3-destroys-vars.ow`, whose actions are the rewritten paste's with another variable order; the rewritten P3 itself has not been imported. The game differed from the simulator column in two places: a destroyed icon no longer exists (P3 D4), and a left rule reads 0 for the leaver's variables, so a destroy through one does nothing (P4 V6). The simulator now models both.

No paste may hold the word the game's profanity filter reads in `F4` followed by `g`: in a rule title it refuses the whole import. `test_pastes.py` checks this and the literal Null.

## Coverage of the RFCs' in-game questions

Every in-game question of `docs/rfcs/0001-entity.md` (E) and `docs/rfcs/0002-ui.md` (U), the row that answers it, and what the game showed on 2026-12-13. "Not on this sheet" gives the reason.

| Question | Row | Game, 2026-12-13 |
|---|---|---|
| E1, U1: a `left` rule reads the leaver's player variables (question 8) | P4 V6 (C32) | No: they read 0, through Event Player and through a stored reference, and writes are lost (runs 7, 21, 25) |
| E2: the leaver in its own `left` tick (exists, equals a stored reference) | P4 V6 (C33) | Exists False, equal True |
| E3, U9: id reuse for effects, icons and texts, below and at the cap | P2 I1–I4 (C13) | No reuse seen (bounded: 300 effect and 300 HUD text cycles, 40 at the cap). For icons and beams one same-tick reuse of a slot each was read (P7 B): a new id |
| E4: E5d, which two entities a leaving bot takes, by counts | P4 V1, V2, V5 (C28, C29) | The bot's own effect and icon; one only it sees stays |
| E4, U3: the same with a human player | not on this sheet: one player cannot make a human leave and read the count afterwards; it needs a second human (C31) | Not checked |
| E5: destroy of Null, of a destroyed id, of the wrong kind | P3 D1, D2, D3 (C20, C21) | Nothing happens. The four text destroys refuse a literal Null at import |
| E5: Destroy Icon of an icon the game removed on leave | P6 W4 (C20) | Nothing happens |
| E6, U7: adopt across a wait (Last Created Entity, Last Text ID) | P6 A1 (C16) | Both name the other rule's creation |
| E7: vector ± number | not on this sheet: it is a numerics fact, on the bench sheet (`bench/ingame/SHEET-next.md` row 2, `facts2/num-a.ow`, and the F1j repeat in row 9) | A number, the vector counting as 0 (run 11, `num-a`) |
| E8: throttle thresholds | not on this sheet: no paste (below) | Open. P7 C: mostly 4 to 10 in an empty Skirmish with the host and few bots |
| E9: Entity Exists after Destroy Icon and after a beam destroy | P3 D4 (C18) | Icon False, beam True |
| E10, U2: L1 on 2.26, Last Text ID at the text cap | P1 T1–T3 (C11) | Kept: destroying Last Text ID after a refusal removes another text |
| U3: which of the leaving bot's texts go: visible only to it, positioned on it, made last | P6 W1, W2, W3 (C27, X1) | None of the three: all stay |
| U4: a `local_player()` text against N per-player texts, server load | bench load block V5 (`bench/ingame/load/validate/`, phase3/bench fc130e2), pre-registered in its `PREDICTIONS.md` section 4 (c) | See the load runs (bench report) |
| U5: progress bars refused at 128 with the other texts | P1 T2, T4 (C3) | Yes, they share the 128 |
| U6: Destroy HUD Text, In-World Text and Progress Bar (both) of Null and of a destroyed id | P3 D1, D2: both rows run all six destroy actions, the three text kinds included | Nothing happens, with a null variable; the literal Null is refused at import |
| U8: the header font's widths | not on this sheet: it is a per-glyph width table read from screenshots, not a count or a value a paste can print | Open |
| ui review (f): Destroy HUD / In-World / Progress Bar Text of texts the game removed when their owner bot left, made in the bot's own rule; id reuse, a live text touched | P6 W5 (C26, C20, C13) | All three went; destroying them did nothing; no id reused |
| ui review (g): Text Count of a re-evaluated text visible to a player array as a bot joins and leaves | P6 W6 (C2, C27) | Unchanged at both |
| RFC 0002 q12 (h): a re-evaluated text visible to a filtered array the host enters after the text was made: does it appear? | P6 W7, with (g): LATE, against ALWAYS and NEVER (read by eye) | Shown: `visible_to` is re-evaluated |
| RFC 0002 q13 (i): one re-evaluated text per player from a global loop with `evaluate_once(p)`: does each keep its player? | P6 I: host and three bots (read by eye) | Host and bots kept their own; the three bots share a name, so bot against bot was not told apart |
| RFC 0002 q11 | P6 W1 | Stays |
| entity review (a)-(e): the leaver at +0/+1/+2 ticks, same-tick reuse at 128, load over 60 s, the text cap through `Pool<Hud>`, rules inside a sequence with no wait | P7 A, B, C, D, E | 0/0/0 and equal; new id, count 128; load under 70, then mostly 4 to 10; `Hud::adopt` names the previous text; no rule ran inside (heal inconclusive, damage doubtful) |
| RFC 0002 q10, per-viewer Local Player values (what each viewer's `local_player()` text shows) | not on this sheet: it needs two human clients, each reading its own screen | Not checked |

**E8, throttle thresholds.** The load sittings already read `Server Load Average`: harness v2 (`verify/load/harness.py`) samples it every 2 s, with `Server Load Peak`, and its guard stops an experiment above 180. Those sittings run an empty Workshop Expanse with the host and at most 3 bots, so they give prices, not a busy lobby's level. A threshold needs, from a full lobby (12 humans, a real mode, a whole match), `Server Load Average` once a second: its median, its 95th percentile and its maximum, with the lobby (players, mode, map) and the times at which the game stuttered or showed its server-load warning, if it did. The lower threshold is the 95th percentile of a healthy busy lobby; the upper one is the lowest level at which a stutter was seen. Until then, 180 and 240 in the examples are placeholders.

## Differential run: N = 60, seed 1000

`python -I verify/lib/diff/run.py --n 60 --seed 1000 --mutants --overrust <build>`. The run was made on 2026-12-13 with the build of phase3/sim-sitting-1213 at 044c3728, after the model and the simulator took the sitting's readings (sha256 `ac4b615116c1c71924c2fa23acb26b31dd96448dbf33785eb774aa92b00f54fd`).

**Totals**

* There were 60 sequences: 15 each of game/lib × regression/probe, target `sim`.
* 34,404 fields were compared and 3,461 skipped as unknown.
* **All 60 sequences agree exactly** with the model under their best hypothesis.

**Findings**

There are none: no difference of any class (measured, derived, assumed, unknown, runner or unexplained). `test_diff.py` pins this state. It fails on any measured finding. It also checks Player Left Match (T8) on every checkpoint after a leave, so it fails if T8 comes back. That check fails against d5d1361 and passes against fd84d7e and 979dbfe. Against phase3/sim-died (e012566d) it now fails on a destroyed icon's Entity Exists and on the left rule's reads, as the sitting showed.

The two earlier findings came from older builds:

| Row | Build | What the simulator did | Fixed by |
|---|---|---|---|
| C19 | a 2026-12-12 build of `C:/Projects/OverRust-p3` | A left owner's icon read Entity Exists True (143 findings) | d5d1361 (`entity.exists-icon-left`). That is also why `diff/sim.py` has no default binary. |
| T8 | d5d1361 (sha256 `78d2fbe5…`) | In `simulate --scenario bots`, `destroy_dummy_bot` fired no Player Left Match: sim/script.rs fired it only when `script.on` (361 findings in 38 sequences) | sim-ledger, merged at 019ace8 |

**What the simulator's hypotheses settle**

These are the simulator's own answers, not facts about the game:

| Hypothesis | Sequences |
|---|---|
| `id_reuse = never` | 59 |
| `exists_after_leave.effect = yes` | 13 |
| `exists_after_leave.beam = yes` | 11 |

The other hypotheses of the earlier run are measured now and are part of the model.

**Model mutants (3.6)**

A model mutant is killed on a seed when it has more differences from the simulator than the model has.

| Mutant | Seeds that kill it |
|---|---|
| `entity_cap_127` | 35 |
| `text_cap_127` | 36 |
| `text_refused_lti_null` | 36 |
| `entity_refused_lce_keep` | 34 |
| `exists_after_destroy_effect_no` | 34 |
| `exists_after_leave_icon_yes` | 6 |
| `leave_keeps_own_hud` | 14 |
| `leave_removes_viewer_only_hud` | 8 |
| `exists_after_destroy_icon_yes` | 29 |
| `exists_after_destroy_beam_no` | 32 |
| `leave_keeps_own_beam` | 11 |
| `lce_after_wait_own_last` | 23 |
| `no_left_event_on_bot_leave` | 41 |
| `left_rule_reads_leaver_yes`, `leaver_exists_yes` | 0 |

The last two survive the generated sequences: only `game` sequences arm the left rule's readings. A directed sequence in `test_diff.py` (`test_the_left_rule_reads_as_in_game`) kills both. On d5d1361, `no_left_event_on_bot_leave` survived because of T8.

**Library mutants**

All six library mutants are killed in the model alone (`test_mutants.py`):

| Mutant | Killed by |
|---|---|
| `keep_stores_none` | O10 |
| `release_gone_no_destroy` | O12 |
| `recycle_oldest_takes_newest` | O12 |
| `texts_free_uses_127` | O13 |
| `destroy_does_not_reset` | O12 |
| `ui_adopts_lce` | O12 |

The correct RFC library itself violates O14 and O9 at the text cap under C11 = keep. This is design finding 1: a refused `ui` line hands back another text's id.

## Library mode: the real std::entity and std::ui

`diff/librun.py` runs each `lib` sequence twice on the same build: once as a program that calls the library (`diff/libemit.py`), once as the control, the RFC's reading emitted as game operations (`diff/emit.py`). Both are classified against the model. A difference only the library program shows is the library's. The glue rules are the docs' blocks verbatim (E1-E3 from docs/std/entity.md; with `--lib ui`, U1 from docs/std/ui.md for the pools of HUD texts), and E1/E2 fire on the game's own events (`adapt`). With `--lib ui`, every ui line is std::ui's: create only below the cap, adopt only when Text Count rose by one (`libspec.UiLineGuarded`). `--lib ui@067ce5c` is lib-ui-3: std::ui on the fix round's `checked_text`, with E1-E3 for the other pools, U1 (E2 for the HUD pools) and the reset rule U2, all verbatim from the pages at 067ce5c; a reset raises both flags (`entity_reset`, `ui_reset`), and the program declares the example's handles that U2 names. `--lib entity@0fb6ad6` is std::entity's fix round: its E1-E3 verbatim (auras in a pool, E2 waits a second, so each leave waits half a second more), and every text made with `<Type>::create(|| ...)`, the same guarded reading.

`gen/lib_mutants.py` builds mutated copies of std/entity.ovr (or, with `--lib ui`, std/ui.ovr: `gen/ui_mutants.py`) in a scratch checkout, one release binary each, and refuses a binary equal to the pristine build or an earlier mutant. `librun.py --mutant-bins` scores them with the differential and the oracles: the library's own tests, the example probe of its CLI test, `diff/throttle_bounds.ovr` and the compiled example's `Server Load Average` (entity), `diff/checked_text.ovr` (the fix round), and the control rows of P5/P7 (entity; the first round's P5 is kept in `p5.source_435897f`) or P5-ui (ui). `--glue-mutant` runs a mutated glue rule instead (U1 sweeping nothing, U2 clearing nothing, a HUD text not kept). With `--lib ui@067ce5c`, `diff/ui_text.ovr` checks every creating function's compiled action against `diff/ui_text.expected.ow`, and `--example-mutants` scores mutants of the ui example's own rules (a panel not kept, U1 or U2 doing nothing) by its probe.

The results (N = 60, seed 1000; lib-entity 435897f and 0fb6ad6, lib-ui 2344486, lib-ui-2 728dcff and lib-ui-3 067ce5c) are in `C:\OverRust-durable\evidence\phase3-lib\entity-qual.md` and `ui-qual.md`.

## Departures from the design

* The tests are `verify/lib/test_*.py`, not under `tests/`, and the pastes are in `verify/lib/pastes/`, not in OverRust-bench. Both follow the task's file layout.
* **Rows added.** T8 (measured: a destroyed bot fires Player Left Match), X1, X2 and X3. The model needed X2: the simulator sets Last Created Entity on Create Dummy Bot, and code -2 means "a value no creation gave".
* **Parameters added.** `destroy_effect_removes_beam` (C22), `left_event_on_bot_leave` (T8) and `leaver_equals_stored` (C33).
* **Library sequences are lowered through `libspec.expand`** (the RFC's reading), and the model's library mutants are alternative expansions. The real libraries are checked in library mode (below); P5 is `p5-entity` and P5-ui is `p5-ui`.
* **The library mutants run under `destroy_null = noop`.** `keep` of a none handle destroys Null (design finding 6), so without that hypothesis no regression sequence reaches the none path.
* **A regression sequence means "no state unknown is consulted".** Reading unknowns (C13 id codes, Entity Exists, C16 LCE across rules, left-rule reads) are allowed and skipped per field. In regression sequences a bot's own creations use only kinds whose leave rule is known.
* **O10 and O12 are extended.** O10 also requires pool entries to be non-Null. O12 compares handles and pools with the reference.
* **The runner uses `overrust simulate --scenario bots`, not `overrust test`**, because observations cannot be read out of a test.
  * The scenario's own players hold slots 0 and 1, so at most 4 bots are used, in Team 2 slots 2–5.
  * Observations are banked 8 checkpoints per array, because a Workshop array holds at most 1000 elements.
* **Bytecode in history.** Commits 95784f5 to 31d5aed tracked 13 `__pycache__/*.pyc` files under `verify/lib`. Commit 9b536c8 untracked them, and `verify/lib/.gitignore` now ignores them. The history was left as it is.
