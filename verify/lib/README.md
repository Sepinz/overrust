# verify/lib: independent checks for the `entity` and `ui` libraries

This is the verification infrastructure from
`C:\OverRust-durable\evidence\phase3-sim\lib-verify-design.md`, sections 2 to 5.
It is stdlib-only Python and stands apart from the simulator and the compiler.
It was written from the contract (design section 2), not from their code.

| Path | What it is |
|---|---|
| `refmodel/` | The reference model. `contract.py` holds rows C1–C35, T8 and X1–X3 with their status. `params.py` makes every non-measured fact a parameter. `pools.py` holds the game-layer state machine. `libspec.py` expands the RFC library operations. `obs.py` holds observations, the UNKNOWN sentinel and the comparison. |
| `gen/` | `generate.py` is the seeded generator: phases warmup, fill, churn, lifecycle, probe, audit, final. `oracles.py` holds the 14 oracle checks O1–O14. `mutants.py` holds the library mutants and model mutants (3.6). `shrink.py` is the shrinker. `ops.py` is the canonical JSON form (schema 1, sha256). |
| `diff/` | `emit.py` lowers a sequence to an OverRust program that records observations. `sim.py` runs `overrust simulate --json` and decodes it. `run.py` is the differential runner and classifier. |
| `pastes/` | The in-game pastes P1–P4. `gen.py` writes them; `EXPECTED.tsv` gives the expected reading for each parameter value, and `MANIFEST.tsv` the sha256 of each paste. |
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

# the pastes: write, compile, simulate, hash
python -I verify/lib/pastes/gen.py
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
| `lce_after_wait` | C16 | unknown | | global_last, own_last | |
| `exists_after_destroy.effect` | C17 | measured | yes | | P3 D0 |
| `exists_after_destroy.{icon,beam}` | C18 | unknown | | yes, no | P3 D4 |
| `exists_after_leave.icon` | C19 | measured | no | | P4 V2 |
| `exists_after_leave.{effect,beam}` | C19 | unknown | | yes, no | |
| `destroy_null`, `destroy_dead` | C20 | unknown | | noop, fault | P3 D1, D2 |
| `destroy_wrong_kind` | C21 | unknown | | noop, destroys | P3 D3 |
| `destroy_effect_removes_beam` | C22 | assumed | yes | yes, no | P3 D4 |
| `burst_limit` | C23 | assumed | none (generator stays at ≤20 a tick, ≤8 in game) | | |
| `leave_removes_own.hud` | C26 | measured | yes | | |
| `leave_removes_own.{effect,icon}` | C28 | derived | yes | yes, no | P4 V1, V2 |
| `leave_removes_own.{beam,world,hud_bar,world_bar}` | C30 | unknown | | yes, no | P4 V3, V4 |
| `leave_removes_viewer_only.{effect,hud}` | C29 | derived | no | yes, no | P4 V5 |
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

Each paste shows a top line `N passed N failed`, a report code (one bit per control row) and `stage 99` when it has finished. Every header is a fixed label of at most 40 characters; readings and verdicts are in the subheader. INFO rows name the hypothesis each reading matches. A reading about an entity counts only if a control row shows the entity was made; otherwise its INFO row says "not decided". V6 says "rule did not run" when the left rule never fired.

`pastes/gen.py` compiles the pastes with the pinned build, phase3/main fd84d7e (sha256 `0d2e92543c8f63c37ef53832ffe90635b312a9723a5fdaa6fe6ff856627e5569`). It produced the same .ow bytes as d5d1361, so only the first line of `MANIFEST.tsv` changed, which names the build. That line shows `git describe` of the checkout the generator ran in, 147b968; that commit changed only `verify/lib` Python. The script also runs each paste through that build's simulator and refuses to write anything if a control row fails there. `EXPECTED.tsv` keeps the reading for each hypothesis and adds a last column with what that simulator shows. On this build, P4 V6 shows the left rule running: tag 42, Exists 0, equals the stored reference, and Destroy Effect of the leaver's handle gives -1. That column is a smoke test, not evidence. The pastes have not been run in Overwatch.

## Differential run: N = 60, seed 1000

`python -I verify/lib/diff/run.py --n 60 --seed 1000 --mutants --overrust <build>`. The run was made on 2026-12-13 against phase3/main fd84d7e, which includes sim-ledger (019ace8). The binary is `v1.0.0-rc.4-117-gfd84d7e`, sha256 `0d2e92543c8f63c37ef53832ffe90635b312a9723a5fdaa6fe6ff856627e5569`. The report says `-dirty` only because `verify/lib/test_diff.py` had uncommitted edits; no Rust source was changed.

**Totals**

* There were 60 sequences: 15 each of game/lib × regression/probe, target `sim`.
* 34,470 fields were compared and 3,501 skipped as unknown.
* **All 60 sequences agree exactly** with the model under their best hypothesis.

**Findings**

There are none: no difference of any class (measured, derived, assumed, unknown, runner or unexplained). `test_diff.py` pins this state. It fails on any measured finding. It also checks Player Left Match (T8) on every checkpoint after a leave, so it fails if T8 comes back. That check fails against d5d1361 and passes against fd84d7e.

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

## Departures from the design

* The tests are `verify/lib/test_*.py`, not under `tests/`, and the pastes are in `verify/lib/pastes/`, not in OverRust-bench. Both follow the task's file layout.
* **Rows added.** T8 (measured: a destroyed bot fires Player Left Match), X1, X2 and X3. The model needed X2: the simulator sets Last Created Entity on Create Dummy Bot, and code -2 means "a value no creation gave".
* **Parameters added.** `destroy_effect_removes_beam` (C22), `left_event_on_bot_leave` (T8) and `leaver_equals_stored` (C33).
* **No library exists yet**, so library sequences are lowered through `libspec.expand`, and the library mutants are alternative expansions. Paste P5 is deferred.
* **The library mutants run under `destroy_null = noop`.** `keep` of a none handle destroys Null (design finding 6), so without that hypothesis no regression sequence reaches the none path.
* **A regression sequence means "no state unknown is consulted".** Reading unknowns (C13 id codes, Entity Exists, C16 LCE across rules, left-rule reads) are allowed and skipped per field. In regression sequences a bot's own creations use only kinds whose leave rule is known.
* **O10 and O12 are extended.** O10 also requires pool entries to be non-Null. O12 compares handles and pools with the reference.
* **The runner uses `overrust simulate --scenario bots`, not `overrust test`**, because observations cannot be read out of a test.
  * The scenario's own players hold slots 0 and 1, so at most 4 bots are used, in Team 2 slots 2–5.
  * Observations are banked 8 checkpoints per array, because a Workshop array holds at most 1000 elements.
* **Bytecode in history.** Commits 95784f5 to 31d5aed tracked 13 `__pycache__/*.pyc` files under `verify/lib`. Commit 9b536c8 untracked them, and `verify/lib/.gitignore` now ignores them. The history was left as it is.
