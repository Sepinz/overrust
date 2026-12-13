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
| `bars_share_text_cap` | C3 | derived | yes | yes, no | P1 T4 |
| `text_slot_same_tick` | C9 | assumed | yes | yes, no | P1 T5 |
| `entity_refused_lce` | C10 | measured | null | null, keep | P1 T0 |
| `text_refused_lti` | C11 | measured | keep | keep, null | P1 T1–T3 |
| `id_reuse` | C13 | unknown | | never, possible | P2 |
| `lce_after_wait` | C16 | unknown | | global_last, own_last | P6 A1 |
| `exists_after_destroy.effect` | C17 | measured | yes | | P3 D0 |
| `exists_after_destroy.{icon,beam}` | C18 | unknown | | yes, no | P3 D4 |
| `exists_after_leave.icon` | C19 | measured | no | | P4 V2 |
| `exists_after_leave.{effect,beam}` | C19 | unknown | | yes, no | |
| `destroy_null`, `destroy_dead` | C20 | unknown | | noop, fault | P3 D1, D2; P6 W4 |
| `destroy_wrong_kind` | C21 | unknown | | noop, destroys | P3 D3 |
| `destroy_effect_removes_beam` | C22 | assumed | yes | yes, no | P3 D4 |
| `burst_limit` | C23 | assumed | none (generator stays at ≤20 a tick, ≤8 in game) | | |
| `leave_removes_own.hud` | C26 | measured | yes | | |
| `leave_removes_own.{effect,icon}` | C28 | derived | yes | yes, no | P4 V1, V2 |
| `leave_removes_own.{beam,world,hud_bar,world_bar}` | C30 | unknown | | yes, no | P4 V3, V4 |
| `leave_removes_viewer_only.effect` | C29 | derived | no | yes, no | P4 V5 |
| `leave_removes_viewer_only.hud` | C27 | measured | no | | P6 W1 (a count repeat of L6) |
| `leave_removes_viewer_only.{icon,beam,world,bars}` | C29 | unknown | | yes, no | P4 V5 |
| `left_event_on_bot_leave` | T8 | measured | yes | | P4 V6 |
| `left_rule_reads_leaver` | C32 | unknown | | yes, no | P4 V6 |
| `leaver_exists_in_left_tick`, `leaver_equals_stored` | C33 | unknown | | yes, no | P4 V6 |

Rows the model takes as given: X1 (assumed: a leave removes nothing it does not concern), X2 (assumed: Create Dummy Bot sets Last Created Entity to the bot), X3 (assumed: a live entity's Entity Exists is True) and C34. C23, C31 and C35 are out of the model.

Three rows were measured on one kind only, so the other kinds rest on assumed rows. The runner classes a difference resting on one of these as *assumed*, never as a discrepancy:

| Measured | Assumed |
|---|---|
| C7: counts update in the destroy's tick, effects only (pools E3a) | C7b: icons, beams, texts |
| C8: a freed slot is usable in the same tick, effects only (E3a) | C8b: icons, beams |
| C14: an id is never Null or 0, effect and text ids only (U3–U4) | C14b: icon and beam ids |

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

`pastes/gen.py` compiles the pastes with the pinned build: origin/phase3/main 67964c6 built in this worktree, sha256 `9c736e64674eee1f8efbf27331a169a89da287a1d453e8baabda310a9a0302c8`. `MANIFEST.tsv` names it by that worktree's describe at generation time (now `v1.0.0-rc.4-128-g4d553cd8`; the sha256 is what identifies it); the commits after 67964c6 touch `verify/lib` only. P7 is compiled with lib-entity 435897f, P5 and P5-ui with lib-ui-3 067ce5c (its std/entity.ovr is the fix round's, 0fb6ad6), named on MANIFEST's second to fourth lines; each of their EXPECTED cells names its build. The P1-P4 .ow bytes are the same as on 979dbfe, d5d1361 and fd84d7e; P6 has rows W5-W7 and I since lib-qual; W7 and I end with texts read by eye at the top of the screen, which the simulator cannot show. The script also runs each paste through that build's simulator and refuses to write anything if a control row fails there. `EXPECTED.tsv` keeps the reading for each hypothesis and adds a last column with what that simulator shows. On this build, P4 V6 shows the left rule running: tag 42, Exists 0, equals the stored reference, and Destroy Effect of the leaver's handle gives -1. On P6 the simulator shows all three texts staying (W1-W3 0), the removed icon's destroy harmless (W4 0), and Last Created Entity and Last Text ID taking the other rule's ids after the wait (A1 2). That column is a smoke test, not evidence. The pastes have not been run in Overwatch.

## Coverage of the RFCs' in-game questions

Every in-game question of `docs/rfcs/0001-entity.md` (E) and `docs/rfcs/0002-ui.md` (U), and the row that answers it. "Not on this sheet" gives the reason.

| Question | Row |
|---|---|
| E1, U1: a `left` rule reads the leaver's player variables (question 8) | P4 V6 (C32) |
| E2: the leaver in its own `left` tick (exists, equals a stored reference) | P4 V6 (C33) |
| E3, U9: id reuse for effects, icons and texts, below and at the cap | P2 I1–I4 (C13) |
| E4: E5d, which two entities a leaving bot takes, by counts | P4 V1, V2, V5 (C28, C29) |
| E4, U3: the same with a human player | not on this sheet: one player cannot make a human leave and read the count afterwards; it needs a second human (C31) |
| E5: destroy of Null, of a destroyed id, of the wrong kind | P3 D1, D2, D3 (C20, C21) |
| E5: Destroy Icon of an icon the game removed on leave | P6 W4 (C20) |
| E6, U7: adopt across a wait (Last Created Entity, Last Text ID) | P6 A1 (C16) |
| E7: vector ± number | not on this sheet: it is a numerics fact, on the bench sheet (`bench/ingame/SHEET-next.md` row 2, `facts2/num-a.ow`, and the F1j repeat in row 9) |
| E8: throttle thresholds | not on this sheet: no paste (below) |
| E9: Entity Exists after Destroy Icon and after a beam destroy | P3 D4 (C18) |
| E10, U2: L1 on 2.26, Last Text ID at the text cap | P1 T1–T3 (C11) |
| U3: which of the leaving bot's texts go: visible only to it, positioned on it, made last | P6 W1, W2, W3 (C27, X1) |
| U4: a `local_player()` text against N per-player texts, server load | bench load block V5 (`bench/ingame/load/validate/`, phase3/bench fc130e2), pre-registered in its `PREDICTIONS.md` section 4 (c) |
| U5: progress bars refused at 128 with the other texts | P1 T2, T4 (C3) |
| U6: Destroy HUD Text, In-World Text and Progress Bar (both) of Null and of a destroyed id | P3 D1, D2: both rows run all six destroy actions, the three text kinds included |
| U8: the header font's widths | not on this sheet: it is a per-glyph width table read from screenshots, not a count or a value a paste can print |
| ui review (f): Destroy HUD / In-World / Progress Bar Text of texts the game removed when their owner bot left, made in the bot's own rule; id reuse, a live text touched | P6 W5 (C26, C20, C13) |
| ui review (g): Text Count of a re-evaluated text visible to a player array as a bot joins and leaves | P6 W6 (C2, C27) |
| RFC 0002 q12 (h): a re-evaluated text visible to a filtered array the host enters after the text was made: does it appear? | P6 W7, with (g): LATE, against ALWAYS and NEVER (read by eye) |
| RFC 0002 q13 (i): one re-evaluated text per player from a global loop with `evaluate_once(p)`: does each keep its player? | P6 I: host and three bots (read by eye) |
| RFC 0002 q11 | P6 W1 |
| entity review (a)-(e): the leaver at +0/+1/+2 ticks, same-tick reuse at 128, load over 60 s, the text cap through `Pool<Hud>`, rules inside a sequence with no wait | P7 A, B, C, D, E |
| RFC 0002 q10, per-viewer Local Player values (what each viewer's `local_player()` text shows) | not on this sheet: it needs two human clients, each reading its own screen |

**E8, throttle thresholds.** The load sittings already read `Server Load Average`: harness v2 (`verify/load/harness.py`) samples it every 2 s, with `Server Load Peak`, and its guard stops an experiment above 180. Those sittings run an empty Workshop Expanse with the host and at most 3 bots, so they give prices, not a busy lobby's level. A threshold needs, from a full lobby (12 humans, a real mode, a whole match), `Server Load Average` once a second: its median, its 95th percentile and its maximum, with the lobby (players, mode, map) and the times at which the game stuttered or showed its server-load warning, if it did. The lower threshold is the 95th percentile of a healthy busy lobby; the upper one is the lowest level at which a stutter was seen. Until then, 180 and 240 in the examples are placeholders.

## Differential run: N = 60, seed 1000

`python -I verify/lib/diff/run.py --n 60 --seed 1000 --mutants --overrust <build>`. The run was made on 2026-12-13 against this branch rebased on phase3/main 979dbfe, which includes sim-ledger (019ace8) and sim-perf. The binary is `v1.0.0-rc.4-123-gd73dded`, built from a clean tree, sha256 `84a09eb8054798334e4eb6e3444309dc3d982eada606e4c444a583fa8dd5cade`. An earlier run on fd84d7e (sha256 `0d2e9254…`) gave the same result.

**Totals**

* There were 60 sequences: 15 each of game/lib × regression/probe, target `sim`.
* 34,470 fields were compared and 3,501 skipped as unknown.
* **All 60 sequences agree exactly** with the model under their best hypothesis.

**Findings**

There are none: no difference of any class (measured, derived, assumed, unknown, runner or unexplained). `test_diff.py` pins this state. It fails on any measured finding. It also checks Player Left Match (T8) on every checkpoint after a leave, so it fails if T8 comes back. That check fails against d5d1361 and passes against fd84d7e and 979dbfe.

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
| `lce_after_wait = global_last` | 60 |
| `destroy_dead = noop` | 24 |
| `destroy_null = noop`, `destroy_wrong_kind = noop` | 6 each |
| `exists_after_destroy.beam = yes`, `.icon = yes` | 32 and 27 |
| `exists_after_leave.effect = yes` | 17 |

**Model mutants (3.6)**

A model mutant is killed on a seed when it has more differences from the simulator than the model has.

| Mutant | Seeds that kill it |
|---|---|
| `entity_cap_127` | 23 |
| `text_cap_127` | 36 |
| `text_refused_lti_null` | 36 |
| `entity_refused_lce_keep` | 35 |
| `exists_after_destroy_effect_no` | 33 |
| `exists_after_leave_icon_yes` | 11 |
| `leave_keeps_own_hud` | 17 |
| `leave_removes_viewer_only_hud` | 7 |
| `no_left_event_on_bot_leave` | 38 |

Every model mutant is killed. On d5d1361, `no_left_event_on_bot_leave` survived because of T8.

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
