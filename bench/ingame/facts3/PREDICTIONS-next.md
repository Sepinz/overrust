# Pre-registered predictions: facts3 rows of the next sitting

Status: **written before any sitting; none of these pastes has run in game.** Nothing below may change
after the first of them has run, except under "Deviations", with the reason. The load parts of row 1 and
row 2 are registered separately in `../load/sitting4/PREDICTIONS.md`.

Compiler and simulator: `overrust 1.0.0-rc.5` (`C:\OverRust-durable\bin\left-rounds\rc5.exe`, sha256
`8f05f77638519543d6c78eedfb7bcfd659ab2274771c7f19ffe2c10655cb4099`). Every `.ow` passes `overrust check`;
hashes in `MANIFEST.tsv`; simulator runs in `sim/`.

Verdict words as in the 2026-12-13 report: a row counts only if its control held; a failed control makes
the rows it covers **inconclusive**, and an inconclusive row changes nothing.

## Row 1a: `s12-a21.ow`, does evaluation stop at the first decisive operand?

**What is already known.** S12 (rule conditions) is supported by load only: the 2026-12-01 probe (150
rules: a false first condition alone 4, followed by an 11-term sum 4, the sum alone 57 to 64) and the
calibration's S12 (+6.9 [+6.1, +7.7]). A21 (`And`/`Or` inside a value) has never been asked; the v0.9
load experiment O2 read +0.4 [-0.4, +1.2], a weak hint that values do not stop. Neither was ever seen one
evaluation at a time.

**Method.** The operand that may or may not run is one `Nearest Walkable Position`, which took about a
whole tick on 2026-12-01 (peak 255). Per trial: wait 3 s, read Server Load Peak, evaluate once (or move
the one input of the row's rule condition), wait 0.25 s, read again; `d` is the rise; three trials a row.
"ran": every d at least half of C1's median rise; "skipped": every d under a quarter of it; otherwise
"mixed", which is inconclusive. The paste prints the three d, its word and the simulator's word.

**Controls.** T0 (nothing evaluated) skipped; C1 (the probe alone) ran with a median rise of 30 or more;
C2 (`True && probe`), C3 (`probe && False`) and S12c (`[True, probe]` as two conditions) ran. If C1 or T0
fails, the whole paste is inconclusive (the probe is not heavy enough in this build, or the server is
noisy); if C2 or C3 fails, A21a to A21c are; if S12c fails, A21d, S12a and S12r are.

**Simulator** (`sim_check.py`, `sim/s12-a21-rows.tsv`; Server Load Peak is a stand-in there, so the
paste's own verdicts mean nothing in `simulate`): it evaluates both operands of `And`/`Or` in values and
in a single condition, and stops a condition list at its first false condition.

| Row | Form | Simulator | Game "skipped" means | Game "ran" means |
|---|---|---|---|---|
| A21a | `r = False && probe` | ran | **A21 holds in values**: `operand-order` (O2) can save; the simulator's evaluation rule is wrong for work (fidelity: new row `logic.short-circuit`, and A4 of the simulator inventory); Z1's X:operand then prices it | A21 false: `operand-order` cannot save anything; withdraw it (or leave it a no-op); the simulator's rule is measured |
| A21b | `r = True \|\| probe` | ran | the same for `Or` | the same |
| A21c | `If(False && probe)` | ran | the same inside an `If` | the same |
| A21d | one condition `(False && probe) == True` | ran | an `And` inside one condition stops too | an `And` inside a condition costs both operands; OverRust's split of a top-level `&&` into separate conditions is then what lets S12 apply: keep it, and count it as a saving |
| S12a | conditions `[False, probe]` | skipped | **S12 confirmed** one evaluation at a time: the premise of `condition-order` holds | S12 contradicted: `condition-order` cannot save; the 2026-12-01 probe needs another reading |
| S12r | conditions `[probe, False]` | ran | the game did not evaluate a first condition whose input changed: inconclusive for the pass (and against A19n) | **order matters**: the written order costs the probe, the order `condition-order` writes does not |

`condition-order` saves only if S12a is skipped **and** S12r ran; Z1's X:condorder then says how much.

## Row 3: `qs1-settings.ow`, Q-S1 (one Workshop setting at several places)

"S1 value" (category "OverRust Q-S1", default 5, range 0 to 100, sort 0) is written at six places: two
rule conditions (`== 5`, `== 37`), the host's player rule, a global rule's action, a subroutine and a HUD
text that re-evaluates its string. "S1 control" (sort 1) is written once.

**Readings, in order.** (1) The import: accepted, or the error text (screenshot). (2) Settings > Workshop
Settings, before starting: how many "S1 value" entries it lists. (3) Run 1 at the defaults. (4) Set "S1
value" and "S1 control" to 37 (if "S1 value" is listed twice, set only the first and write that down),
then run 2.

**Control.** Run 1: S1 control 5. Run 2: S1 control 37 (the lobby change took effect). A failed control
makes that run inconclusive.

**Simulator** (`sim/qs1-settings.txt`): run 1 only, as the simulator has no lobby: global 5, subroutine
5, player 5, live HUD 5, rule `== 5` fired 1, `== 37` fired 0.

| Reading | Prediction | What it decides |
|---|---|---|
| import | accepted | refused: `const-settings` (O7) is impossible as specified; OverRust must emit a setting once (and `check` should warn on a repeated one) |
| entries listed | 1 | 2 or more: each place is its own setting; O7 must keep one place (the global), so it frees nothing |
| run 1 | every place 5, `== 5` fired | anything else: a repeated setting is not read as one; O7 off |
| run 2 | every place 37, `== 37` fired 1, `== 5` fired 0 | a place still at 5: only the first place follows the lobby; O7 off. All 37: **O7 may write the setting at every read** (it frees up to 292 globals on the corpus); its remaining gate is the review of the pass itself |

## Row 4: `g11-depth3.ow`, G11 (the third call level for `Event Player`)

Session 1's priority within G11: `Event Player` three call levels down from an `Ongoing - Each Player`
rule. This decides the relaxed outline variant (a sequence that reads nothing but `Event Player`, and
no `Last ...` value, may take the third level from any player or subroutine rule): corpus -3.62%; on HO-1
-4.91% against -2.91% for the default goal, which meets T1. G11d (`Last Created Entity` at three levels)
is one of the lower-priority items, added because it is cheap.

Compiled with `--no-opt` (as `../outline/outline.ow`), so every `Call Subroutine` is in the paste as
written. Two Ana bots of the host's team, slots 1 and 2. Tags: host 1, bot 1 2, bot 2 3.

**Control.** The level-0 read (the rule itself) of each caller, the first of the four flags in each
group, reads 1; done = 3 (all three instances ran). If either fails, G11a to G11c are inconclusive.
G11d's control: the rule's own effect is not Null.

**Simulator** (`sim/g11-depth3.txt`): 4 passed, 0 failed, code 0.

| Row | Prediction | Game PASS means | Game FAIL means |
|---|---|---|---|
| G11a | each caller `1111 after 1`, untagged 0 | `Event Player` holds three levels down from an each-player rule, with three instances in one tick: **lift the depth cap to 3 for `Event Player`-only sequences in player and subroutine rules** (Session 1's relaxed variant; HO-1 -4.91%) | keep the cap at 2 outside damage-taken rules; the flags show the first level that lost it |
| G11b | 101 102 103 | a write to `Event Player.x` three levels down reaches the caller's player (the common outlined shape) | outlined sequences that write player variables of `Event Player` must stay at two levels |
| G11c | as G11a, marks 101 102 103 | the same after waits in the calling instances | the cap stays 2 for callers that waited |
| G11d | 1 1 | lift `Last Created Entity` to three levels (G9 read only `Last Text ID`) | keep `Last Created Entity` at two levels |

Not covered here (lower priority, as Session 1 asked): other event values and events, `Last ...` across
other creating actions, conditional and `Wait Until` waits, other callers of a waiting callee.

## Row 5: `f1j-repeat.ow`, F1j repeat

Already settled on 2026-12-13 (num-a Q1a, Q1d, Q1e, with the Q1c control held): `v + 1` = 1,
`v + True` = 1, `v - True` = -1, `v * True` = (1, 2, 3). rc.5's simulator agrees (`sim/f1j-repeat.txt`:
2 controls ok, 3 passed). This paste only repeats it on a screen with nothing else on it, as the sheet
asked.

| Row | Prediction | A different value means |
|---|---|---|
| c1 control `v + (1,1,1)` | (2.00, 3.00, 4.00) | the paste does not read vectors: inconclusive |
| c2 control `v + 1` | 1 | 2026-12-13's Q1a does not repeat: inconclusive, and Q1a must be asked again |
| a `v + True` | 1 | `num.coercion` for a vector and a Bool needs a new entry |
| b `v - True` | -1 | the same |
| c `v * True` | (1.00, 2.00, 3.00) | the same |

## Deviations

None.
