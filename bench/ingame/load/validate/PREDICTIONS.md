# Pre-registered predictions: in-game validation of `fitted-2026-12` (2026-12-13)

Status: **written before any sitting; no in-game data exists for these pastes.** Nothing below may
change after the first paste is run, except to record a deviation under "Deviations" with its reason.
The numbers come from `build.py` (regenerate with the same binary to reproduce them byte for byte);
`decode.py` applies the rules of section 4 to the transcribed screen lines.

## 1. What is tested

The fitted price table (`overrust cost --prices fitted-2026-12`, phase3/cost-model c0d9477; spec and
evidence in `C:\OverRust-durable\evidence\phase3-sim\cost-model-audit.md`, sections 1, 3 and 5)
against the registered work units (action 1, value 0.25, condition value 0.25), on workloads not used
in the fit:

* **(a) An action costs about 0 beyond its values** (fit -0.15 [-0.54, +0.24] value-equivalents; the
  registered units say 4). Paste V1.
* **(b) Entity create and destroy each cost half of one HUD-text pair** (38.6 [19.5, 57.7] load per
  1000 pairs a second, one row at n=9), and effects, icons, beams, in-world texts and `Destroy All`
  cost the same as HUD text (never measured). Pastes V2 and V3.
* **Overall accuracy** on three mixed workloads derived from our hand-written probes. Paste V4
  (optional: after the 45-minute core).
* **(c) A `Local Player` text against one text per player** (RFC 0002 in-game question 4; added
  2026-12-13 before any sitting, with the same binary). Paste V5 (optional, after V4): 24 HUD texts
  visible to all players that read `Local Player.cp0` (B) against 24 per player, each visible to its
  player and reading `Event Player.cp0` (A), with the host and 3 bots in both arms and every player's
  `cp0` changing every tick. The simulator re-evaluates a `Local Player` text once, not once per viewer
  (its `entity.reevaluation` assumption, never measured); this is the first in-game reading of it.

Both models are put in load units with the same value price, so they differ only in their relative
prices: registered load = 0.0639 x (4 x actions + values + condition values) per 1000 a second.

## 2. Price classes each test bears on

| Class | Status before this sitting | Tests |
|---|---|---|
| value (action side) | **measured** (P:value S1 +12.6, S4 +11.8) | P:value in every paste (positive control and scale) |
| action (net of its values) | **inferred**: assumed 0 from the fit of P:action and L2:action_value | V:act_vm, V:act_rm, V:act_lit1000, V:act_lit3000 |
| literal against global read, `+` against read | **not identified** (audit section 5, item 2) | V:act_lit* (action + literal); V:act_vm against V:act_rm (additivity only) |
| HUD text create + destroy pair | **measured**, one row (S1, n=9, +22.6) | V:hud4, V:hud9 (dose; V:hud9 repeats the fitted row) |
| create = destroy = half a pair | **inferred** (the fit cannot split the pair) | V:hud_dh, V:iwt_dall |
| destroy of an already destroyed id | **unmeasured** | V:hud_dh |
| `Destroy All ...` (the simulator counts one destroy) | **unmeasured** | V:iwt_dall |
| in-world text, effect, icon, beam effect | **unmeasured** (priced as HUD text) | V:iwt4, V:effect4, V:icon4, V:beam4 |
| custom_string surcharge | measured, one row (S1) | inside the HUD and in-world text creates; V:cx_tables |
| raycast surcharge | measured, one row (S1) | V:cx_players |
| array_element surcharge | inferred (about 0 over its values) | V:cx_players |
| condition value, condition check | measured / not identified | none: the gates are the same in A and B |
| Nearest Walkable Position, state re-issues, bots present | unmeasured, not priced | none (bots are the same in A and B of V:cx_players) |

V:hud9 and V:act_lit1000 repeat rows the fit used (P:entity_pair at n=9, P:action at n=1000): they are
replications and dose anchors, not out-of-sample tests.

## 3. Predictions

Each experiment is an A/B pair in A B B A A B B A blocks. "B - A work" is the simulator's difference
(on-change-strict, skirmish scenario, 20 s), in occurrences a tick. Registered load: the units of B - A
at the value price, with the value price's interval and the 12.4% session term. Fitted: the table's
estimate of B - A with its two intervals, priced classes only (fit covariance and session term), and
with the assumed-0 classes at their fit bounds (added, not combined). Fitted A / B are the binary's
own `load_estimate` of each standalone part (`parts/`); `build.py` checks that its port of
`fitted.rs` reproduces them.

<!-- BEGIN GENERATED -->
Binary: `overrust 1.0.0-rc.4`, phase3/cost-model c0d9477, sha256 `3562856bd8df78a4f6d89b994f740b3d71943deaf6fe7b8fceec0dec5237ee11`. Simulation: `overrust cost --prices fitted-2026-12 --json --seconds 20 --scenario skirmish`, conditions on-change-strict. Blocks of 16 s; resolution R = 1.73 (loops), 2.47 (bots).

### pastes/V1-actions.ow (14.8 min, 24 rules, sha256 `90c4eda0cf033de1...`)

| # | id | B - A work a tick (simulator) | registered units/s A / B / B-A | registered load B-A [95%] | fitted load A / B (binary) | fitted B-A | priced-only 95% | with assumed-0 bounds |
|---|---|---|---|---|---|---|---|---|
| 1 | P:value | value +3200 | 36985 / 86985 / +50000 | +12.79 [+8.74, +16.83] | 2.22 / 15.01 | **+12.79** | [+8.74, +16.83] | [+8.74, +16.83] |
| 2 | F3-AA | none | 102017 / 102017 / +0 | +0.00 [+0.00, +0.00] | 9.42 / 9.42 | **+0.00** | [+0.00, +0.00] | [+0.00, +0.00] |
| 3 | V:act_vm | action +1792 | 40017 / 152017 / +112000 | +28.65 [+19.59, +37.70] | 7.88 / 7.88 | **+0.00** | [+0.00, +0.00] | [-3.97, +1.78] |
| 4 | V:act_rm | action +1344, value -1344 | 59892 / 122892 / +63000 | +16.11 [+11.02, +21.21] | 11.82 / 6.45 | **-5.37** | [-7.07, -3.67] | [-10.05, -2.34] |
| 5 | V:act_lit1000 | action +1000, value +1000 | 13938 / 92063 / +78125 | +19.98 [+13.66, +26.30] | 1.52 / 5.52 | **+4.00** | [+2.73, +5.26] | [+0.52, +6.25] |
| 6 | V:act_lit3000 | action +3000, value +3000 | 41282 / 275657 / +234375 | +59.94 [+40.99, +78.90] | 4.52 / 16.50 | **+11.99** | [+8.20, +15.78] | [+1.55, +18.76] |

### pastes/V2-entities-hud.ow (14.8 min, 24 rules, sha256 `22c708cb34d8c92f...`)

| # | id | B - A work a tick (simulator) | registered units/s A / B / B-A | registered load B-A [95%] | fitted load A / B (binary) | fitted B-A | priced-only 95% | with assumed-0 bounds |
|---|---|---|---|---|---|---|---|---|
| 1 | P:value | value +3200 | 36985 / 86985 / +50000 | +12.79 [+8.74, +16.83] | 2.22 / 15.01 | **+12.79** | [+8.74, +16.83] | [+8.74, +16.83] |
| 2 | F3-AA | none | 102017 / 102017 / +0 | +0.00 [+0.00, +0.00] | 9.42 / 9.42 | **+0.00** | [+0.00, +0.00] | [+0.00, +0.00] |
| 3 | V:hud4 | action +8, custom_string +4, entity_create +4, entity_destroy +4, value +76 | 704 / 2392 / +1688 | +0.43 [+0.30, +0.57] | 0.07 / 10.12 | **+10.05** | [+4.69, +15.41] | [+4.67, +15.42] |
| 4 | V:hud9 | action +18, custom_string +9, entity_create +9, entity_destroy +9, value +171 | 1251 / 5048 / +3797 | +0.97 [+0.66, +1.28] | 0.13 / 22.74 | **+22.61** | [+10.55, +34.67] | [+10.51, +34.69] |
| 5 | V:hud_dh | action +7, entity_destroy +7, value +7 | 798 / 1345 / +547 | +0.14 [+0.10, +0.18] | 2.54 / 11.02 | **+8.48** | [+3.82, +13.14] | [+3.80, +13.14] |
| 6 | V:iwt4 | action +8, custom_string +4, entity_create +4, entity_destroy +4, value +68 | 704 / 2267 / +1562 | +0.40 [+0.27, +0.53] | 0.07 / 10.09 | **+10.02** | [+4.66, +15.38] | [+4.64, +15.38] |

### pastes/V3-entities-kinds.ow (14.8 min, 24 rules, sha256 `def35a29c4c8946b...`)

| # | id | B - A work a tick (simulator) | registered units/s A / B / B-A | registered load B-A [95%] | fitted load A / B (binary) | fitted B-A | priced-only 95% | with assumed-0 bounds |
|---|---|---|---|---|---|---|---|---|
| 1 | P:value | value +3200 | 36985 / 86985 / +50000 | +12.79 [+8.74, +16.83] | 2.22 / 15.01 | **+12.79** | [+8.74, +16.83] | [+8.74, +16.83] |
| 2 | F3-AA | none | 102017 / 102017 / +0 | +0.00 [+0.00, +0.00] | 9.42 / 9.42 | **+0.00** | [+0.00, +0.00] | [+0.00, +0.00] |
| 3 | V:iwt_dall | action -7, entity_destroy -7, value -8 | 3829 / 3267 / -562 | -0.14 [-0.19, -0.10] | 20.10 / 11.62 | **-8.48** | [-13.14, -3.82] | [-13.15, -3.81] |
| 4 | V:icon4 | action +8, entity_create +4, entity_destroy +4, value +44 | 704 / 1892 / +1188 | +0.30 [+0.21, +0.40] | 0.07 / 9.90 | **+9.83** | [+4.49, +15.17] | [+4.48, +15.18] |
| 5 | V:effect4 | action +8, entity_create +4, entity_destroy +4, value +44 | 704 / 1892 / +1188 | +0.30 [+0.21, +0.40] | 0.07 / 9.90 | **+9.83** | [+4.49, +15.17] | [+4.48, +15.18] |
| 6 | V:beam4 | action +8, entity_create +4, entity_destroy +4, value +56 | 704 / 2079 / +1375 | +0.35 [+0.24, +0.46] | 0.07 / 9.95 | **+9.88** | [+4.54, +15.22] | [+4.52, +15.23] |

### pastes/V4-composites.ow (12.8 min, 22 rules, sha256 `e7870d07ac35986c...`)

| # | id | B - A work a tick (simulator) | registered units/s A / B / B-A | registered load B-A [95%] | fitted load A / B (binary) | fitted B-A | priced-only 95% | with assumed-0 bounds |
|---|---|---|---|---|---|---|---|---|
| 1 | P:value | value +3200 | 36985 / 86985 / +50000 | +12.79 [+8.74, +16.83] | 2.22 / 15.01 | **+12.79** | [+8.74, +16.83] | [+8.74, +16.83] |
| 2 | F3-AA | none | 102017 / 102017 / +0 | +0.00 [+0.00, +0.00] | 9.42 / 9.42 | **+0.00** | [+0.00, +0.00] | [+0.00, +0.00] |
| 3 | V:cx_tables | action +360, custom_string +192, value +2784 | 923 / 66923 / +66000 | +16.88 [+11.54, +22.22] | 0.09 / 15.48 | **+15.39** | [+9.66, +21.12] | [+8.86, +21.48] |
| 4 | V:cx_logic | action +1080, value +4824 | 1251 / 144126 / +142875 | +36.54 [+24.99, +48.10] | 0.13 / 19.41 | **+19.28** | [+13.18, +25.37] | [+10.79, +26.45] |
| 5 | V:cx_players | action +480, array_element +319.744, raycast +32, value +3006.98 | 704 / 77688 / +76984 | +19.69 [+13.46, +25.92] | 0.07 / 14.03 | **+13.96** | [+9.84, +18.08] | [+8.77, +18.56] |

### pastes/V5-ui-local.ow (8.5 min, 20 rules, sha256 `8783f28ea80e9741...`)

| # | id | B - A work a tick (simulator) | registered units/s A / B / B-A | registered load B-A [95%] | fitted load A / B (binary) | fitted B-A | priced-only 95% | with assumed-0 bounds |
|---|---|---|---|---|---|---|---|---|
| 1 | P:value | value +3200 | 36985 / 86985 / +50000 | +12.79 [+8.74, +16.83] | 2.22 / 15.01 | **+12.79** | [+8.74, +16.83] | [+8.74, +16.83] |
| 2 | F3-AA | none | 102017 / 102017 / +0 | +0.00 [+0.00, +0.00] | 9.42 / 9.42 | **+0.00** | [+0.00, +0.00] | [+0.00, +0.00] |
| 3 | V:ui_local | action -0.12, custom_string -72, entity_create -0.058, reevaluation -1031.17, value -13.602 | 889 / 669 / -220 | -0.06 [-0.07, -0.04] | 2.35 / 0.63 | **-1.72** | [-3.30, -0.14] | [-3.55, +0.63] |

Sitting: core V1-V3 44.4 min; with the optional V4 and V5 65.8 min.
<!-- END GENERATED -->

## 4. Decision rules (fixed before data)

Notation: D = measured B - A (mean of the 4 pairs), with its 95% t-interval CI (method of
verify/load/decode.py: the paste's pooled s per noise group when it has 6 residuals or more, the
experiment's own s when that is over twice the pooled s). R = resolution: 1.73 load (loops) and 2.47
(bots) at 16 s blocks (1.5 at 20 s, scaled by sqrt(16/12); bots by S3's 1.24 / 0.87).

**Validity of a paste** (checked first; a failure makes every verdict of the paste inconclusive):

1. F3-AA (A/A null): its CI must include 0.
2. P:value (positive control): it must run all its pairs unstopped, and its CI must exclude 0.
   kappa = D(P:value) / 12.79 is the paste's scale. If kappa is outside the session band
   [0.79, 1.27], the scaled verdicts (both models' predictions multiplied by kappa) are primary for that
   paste; otherwise the unscaled ones are, and the scaled ones are reported beside them.
3. The game closing a paste: every experiment it did not finish is inconclusive. The paste may be run
   once more in the same sitting; the rerun is reported as such.

**Validity of an experiment:** a guard stop (`STOPPED`), or fewer than 3 valid pairs, makes it
inconclusive.

**Windows.** Fitted window W_F = [min(bound_low, low, F - R), max(bound_high, high, F + R)].
Registered window W_R = [min(reg_low, Reg - R), max(reg_high, Reg + R)].

**Verdict of one experiment** (by D):
* *fitted supported*: D in W_F and outside W_R;
* *registered supported*: D in W_R and outside W_F;
* *neither*: D outside both (both models wrong; report D);
* *not discriminating*: D in both (by design this happens only for V:cx_tables).

**Falsification of the fitted prediction:** the whole CI lies outside W_F (above or below).

### (a) Actions cost about 0 beyond their values

* **Supported** if V:act_vm and V:act_rm are both *fitted supported* and neither is falsified.
  (V:act_vm: fitted 0 [-3.97, +1.78] against registered +28.65; V:act_rm: fitted -5.37
  [-10.05, -2.34] against +16.11.)
* **Falsified** if the CI of V:act_vm or of V:act_rm lies wholly outside W_F. Above W_F: an action
  costs more than the fit's upper bound (0.24 values); the price is reported as r_action =
  D / (kappa x 0.0639 x 0.0625 x actions a tick added). If D is then also in W_R, the registered price
  (4 values) is supported.
* **Inconsistent** (reported, no verdict on (a)) if one of the two is fitted supported and the other
  registered supported, or if the additivity check fails: in values an action, vm - rm - 1 must have a
  CI including 0 (vm - rm is P:value's own read/add mix, so this checks additivity, not the split).
* **Action plus literal** (V:act_lit1000, V:act_lit3000): fitted +4.00 and +11.99 (the literal priced as
  a value) against registered +19.98 and +59.94; same verdict rules. S1 measured +2.4 at 1000: a D
  below F but inside W_F is not a falsification.
* **Linearity:** the CI of D(lit3000) - 3 x D(lit1000) (each scaled by its paste's kappa) includes 0:
  linear; else not linear, and the dose series is reported, not fitted.

### (b) Entities: half a HUD-text pair each, every kind the same

* **HUD text (measured class):** supported if V:hud4 and V:hud9 are fitted supported and neither is
  falsified. Linear if the CI of D(hud9) - 9/4 x D(hud4) includes 0.
* **Each unmeasured kind** (V:iwt4, V:effect4, V:icon4, V:beam4; fitted about +10, registered +0.3 to
  +0.4): *priced like HUD text* if D is in W_F and the CI is not outside it; **falsified** for that
  kind if the CI lies above W_F (dearer than HUD text) or below it (cheaper). Its price multiplier
  is reported as (D_kind / kappa_V3) / (D_hud4 / kappa_V2) (V:iwt4 is in V2 with V:hud4: unscaled).
  *Registered supported* (D in W_R) means the kind costs no more than its actions and values.
* **The half-and-half split:**
  * V:hud_dh (7 more destroys, of an id already destroyed): fitted +8.48 against registered +0.14.
    In W_F: a destroy action costs half a pair even when it finds nothing. CI below W_F:
    **falsified for destroys that find nothing** (it says nothing about destroys that remove an
    entity).
  * V:iwt_dall (8 creates, then `Destroy All In-World Text` instead of 8 destroys): fitted -8.48
    against registered -0.14. In W_F: `Destroy All` of 8 costs one destroy, and destroys cost half a
    pair: supported. CI above W_F (a smaller saving): **falsified**: either destroys cost less than
    half a pair, or `Destroy All` of 8 costs more than one destroy. The two are told apart only
    together with V:iwt4: if V:iwt4 is in W_F and V:iwt_dall is about 0, the cost of a pair sits in
    its create (the split is wrong); a V:iwt_dall below W_F means `Destroy All` saves more than 7
    half-pairs.
* (b) as a whole is **supported** if HUD text is supported, the split is not falsified, and every
  kind is priced like HUD text; **falsified** if any kind or the split is falsified (the falsified part is
  named); **inconclusive** for the parts whose paste or experiment is.

### Overall accuracy (composites, V4, optional)

* A composite is *accurate* if D is in W_F; *fitted closer* if |D - F| < |D - Reg| (scaled by kappa when
  the paste's scale rule says so). V:cx_tables (fitted +15.39, registered +16.88) does not discriminate
  between the models: it counts for accuracy only.
* The fitted table's accuracy is **supported** if at least 2 of the 3 composites are accurate and none is
  falsified; **not supported** if 2 or more are falsified. It is **better than the registered units** if
  it is closer in both V:cx_logic (fitted +19.28 against +36.54) and V:cx_players (+13.96 against
  +19.69).

### (c) A `Local Player` text against one per player (V5, optional)

V:ui_local: fitted **-1.72** [-3.30, -0.14] (B cheaper: 24 texts re-evaluated each tick instead of 96)
against registered -0.06. Both are inside one resolution (R = 2.47, bots) of 0, so by design this
experiment cannot tell the two models apart; it is a bound on the RFC's open question, decided by D
alone (after the validity rules, and scaled by kappa when the scale rule says so):

* **`Local Player` text dearer**: the CI lies wholly above +R: one text every player sees costs more
  than N per-player texts by more than the resolution (the game does per-viewer work the per-player
  texts do not). Reported as falsifying the simulator's `entity.reevaluation` assumption for
  `Local Player` texts.
* **`Local Player` text cheaper beyond the fit**: the CI lies wholly below -R - |F|, i.e. below -4.19:
  per-player texts cost more than the fitted re-evaluation price says.
* **No difference larger than R**: the CI lies within [-4.19, +2.47]. The answer is the bound: on a
  4-player lobby, 24 `Local Player` texts cost no more than 24 x 4 per-player texts plus 2.47 load.
  This is the expected outcome under both models.
* Anything else (a CI that straddles a bound): inconclusive, reported with D.

The 4 players include 3 bots, which have no client; a lobby of real players could add per-client work
this experiment cannot see (section 5).

### What counts as inconclusive, in short

A failed control (F3-AA CI excluding 0, P:value not positive or stopped), a guard stop, a closed paste,
fewer than 3 valid pairs, or (for a derived result) a missing or inconclusive term. An inconclusive
result is reported as such and is never counted for or against either model.

## 5. Known limits of these tests (decided before data)

* Every entity is visible to `Null`, as in the measured P:entity_pair row. A realistic entity visible to
  all players may cost more; that is not tested here.
* `Destroy All HUD Text` is not used: it would destroy the harness's own HUD lines in the middle of a
  block. `Destroy All` is tested with in-world text instead (V:iwt_dall), whose per-entity price comes
  from V:iwt4.
* The literal of V:act_lit* and the reads of V:act_vm/V:act_rm are priced as values in both models; a
  literal cheaper than a read (S1's +2.4 against +4.0 suggests it) moves V:act_lit* below F but inside
  W_F.
* V5's viewers are the host and 3 bots. Bots have no client, so if the game evaluates a `Local Player`
  text per connected client, V5 sees one client; the per-client cost in a full lobby of humans is
  not tested. The dose is fixed by the text cap: 24 x 4 per-player texts plus the harness's 15 is 111
  of 128.
* Blocks are 16 s (`build.py --block 20` gives the 20 s harness of earlier sittings, about 54 minutes
  for V1-V3).

## Deviations

* 2026-12-13, before any sitting: paste V5 and section (c) added. The c0d9477 binary was rebuilt from
  the same commit (the first build was gone); its sha256 differs (`3562856b...` against `d374adf5...`),
  but `build.py` with it reproduces V1-V4, every part and every number above byte for byte (only the
  binary line changes), so the V1-V4 predictions are unchanged.
