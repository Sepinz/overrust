# Pre-registered predictions: second validation, the refit `fitted-2026-12-13`

> **Superseded on 2026-12-13 by `../validate3/` and never run.** An independent review
> (evidence/phase3-sim/cost-independent-1213.md) found that its rules could call a correct table
> falsified (W3 has no check that the sampled 2 s hold the timed work), that "supported" meant only
> within about a third, that W:eff_rm's A destroys an empty array element (0) and not an effect already
> destroyed, that it scales by a fitted 11.33 the direct readings do not support (12.3), and that it tests
> neither conditions nor literals. It also predicts from revision 1 of the table, which was corrected.
> Kept as the record; do not run it.

Status: **written before any sitting; no in-game data exists for these pastes.** Nothing below may
change after the first paste has run, except under "Deviations", with the reason. The first set
(`../validate/PREDICTIONS.md`) is frozen and separate. `build.py` writes the tables and `decode.py`
applies section 3.

## 1. What is tested, and why

`fitted-2026-12-13` was refitted with the results of the sitting of 2026-12-13, so that sitting can no
longer test it. None of the experiments below is in the fit. The controls are: P:value is a fitted row,
and serves only as the load scale and positive control.

| Experiment | Question |
|---|---|
| W:hud6, W:hud12 | Does the HUD pair price hold between and beyond the fitted 4 and 9 a tick? The fitted rows already reject a strict line. |
| W:effect2 | Does the effect price, from one dose of 4, hold at 2? |
| W:mixed | Do the prices add up when five kinds, extra destroys and plain actions share a tick? |
| W:eff_dh | Is a Destroy Effect that finds nothing as cheap as the HUD one the price comes from? |
| W:barhud4, W:bariwt4 | What do progress bars cost? **The table has no price for them**; its figure below is their values only. |
| W:eff_cd, W:beam_cd | Is the cost of an effect or beam in its create or in its destroy? The table charges it to the create, which no data supports yet. |
| W:eff_rm | Does a destroy that removes an effect cost more than one that finds nothing? |

## 2. Predictions

B - A, A B B A A B B A blocks. Work is the simulator's (on-change-strict, skirmish, 20 s); for W3 it is
the work of the kept 2 s of a block. `registered` is the registered units at the same value price.
R is the resolution at 4 pairs, scaled from the 1.5 of 20 s blocks; W3 pools 12 pairs, so its R is 2.45.
Runs .2 and .3 of W3 have the predictions of .1.

<!-- BEGIN GENERATED -->
Binary: `overrust 1.0.0-rc.4`, phase3/cost-refit 063c5575, sha256 `2fe4b6f23153fd62eb378b6f2b5682d029b877d07f03ab3a6a7a78e03101db38`.

### pastes/W1-doses.ow (14.8 min, blocks of 16 s, R = 1.73, 24 rules, sha256 `5ac3ec5bdf441ce0...`)

| id | B - A, creates and destroys a second by kind | B - A, other work a second | load A / B | **fitted B - A** | 95%, priced classes | with assumed-0 bounds | registered [95%] |
|---|---|---|---|---|---|---|---|
| P:value | none | value +200000 | 1.97 / 13.30 | **+11.33** | [+8.17, +14.50] | [+8.17, +14.50] | +11.33 [+8.17, +14.50] |
| F3-AA | none | none | 8.35 / 8.35 | **+0.00** | [+0.00, +0.00] | [+0.00, +0.00] | +0.00 [+0.00, +0.00] |
| W:hud6 | hud +375/+375 | action +750, custom_string +375, value +7125 | 0.08 / 15.04 | **+14.96** | [+9.66, +20.26] | [+9.65, +20.27] | +0.57 [+0.41, +0.73] |
| W:hud12 | hud +750/+750 | action +1500, custom_string +750, value +14250 | 0.08 / 30.01 | **+29.92** | [+19.32, +40.52] | [+19.31, +40.53] | +1.15 [+0.83, +1.47] |
| W:effect2 | effect +125/+125 | action +250, value +1375 | 0.04 / 21.36 | **+21.33** | [+10.62, +32.03] | [+10.62, +32.03] | +0.13 [+0.10, +0.17] |
| W:mixed | beam +62.5/+0, effect +62.5/+0, hud +125/+562.5, icon +62.5/+0, iwt +62.5/+0 | action +15937.5, custom_string +187.5, value +20875 | 0.03 / 33.40 | **+33.37** | [+22.62, +44.13] | [+22.46, +44.23] | +4.79 [+3.46, +6.13] |

### pastes/W2-bars.ow (12.7 min, blocks of 16 s, R = 1.73, 22 rules, sha256 `ff616893e7f1954e...`)

| id | B - A, creates and destroys a second by kind | B - A, other work a second | load A / B | **fitted B - A** | 95%, priced classes | with assumed-0 bounds | registered [95%] |
|---|---|---|---|---|---|---|---|
| P:value | none | value +200000 | 1.97 / 13.30 | **+11.33** | [+8.17, +14.50] | [+8.17, +14.50] | +11.33 [+8.17, +14.50] |
| F3-AA | none | none | 8.35 / 8.35 | **+0.00** | [+0.00, +0.00] | [+0.00, +0.00] | +0.00 [+0.00, +0.00] |
| W:barhud4 | bar +250/+250 | action +500, value +3000 | 0.06 / 0.23 | **+0.17** | [+0.12, +0.22] | [+0.12, +0.22] | +0.28 [+0.20, +0.36] |
| W:bariwt4 | bar +250/+250 | action +500, value +4000 | 0.06 / 0.29 | **+0.23** | [+0.16, +0.29] | [+0.16, +0.29] | +0.34 [+0.25, +0.43] |
| W:eff_dh | effect +0/+1000 | action +1000, value +1000 | 10.69 / 15.64 | **+4.94** | [+2.03, +7.86] | [+2.02, +7.86] | +0.28 [+0.20, +0.36] |

### pastes/W3-create-destroy.ow (10.5 min, blocks of 6 s, R = 4.24, 34 rules, sha256 `5acb8efe0e1d5a9b...`)

| id | B - A, creates and destroys a second by kind | B - A, other work a second | load A / B | **fitted B - A** | 95%, priced classes | with assumed-0 bounds | registered [95%] |
|---|---|---|---|---|---|---|---|
| P:value | none | value +200000 | 1.97 / 13.30 | **+11.33** | [+8.17, +14.50] | [+8.17, +14.50] | +11.33 [+8.17, +14.50] |
| F3-AA | none | none | 8.35 / 8.35 | **+0.00** | [+0.00, +0.00] | [+0.00, +0.00] | +0.00 [+0.00, +0.00] |
| W:eff_cd.1 | effect +60/-60 | value +480 | 0.34 / 9.98 | **+9.64** | [+4.56, +14.72] | [+4.56, +14.72] | +0.03 [+0.02, +0.03] |
| W:beam_cd.1 | beam +60/-60 | value +660 | 0.34 / 10.36 | **+10.02** | [+4.75, +15.29] | [+4.75, +15.29] | +0.04 [+0.03, +0.05] |
| W:eff_rm.1 | effect +0/+0 | none | 0.34 / 0.34 | **+0.00** | [+0.00, +0.00] | [+0.00, +0.00] | +0.00 [+0.00, +0.00] |

Split of the effect pair, D expected: +9.61 if the whole cost is in the create, -10.20 if it is in the removal.
Split of the beam pair, D expected: +9.99 if the whole cost is in the create, -10.57 if it is in the removal.

Sitting: 38.0 min.
<!-- END GENERATED -->

W:eff_rm: 0 if removing costs nothing beyond the destroy action; +9.9 if the whole pair is in the removal.

## 3. Decision rules (fixed before data)

D is the mean of the pairs B - A with its 95% t-interval, by the method of `../validate/decode.py`.

**Validity.** A paste is inconclusive if F3-AA's interval excludes 0, or if P:value is stopped or its
interval reaches 0. An experiment is inconclusive after a guard stop or with fewer than 3 valid pairs (W3:
fewer than 9 of 12). A paste the game closes may run once more, reported as a rerun.

**Scale.** kappa = D(P:value) / predicted. In W1 and W2, if kappa is outside [0.79, 1.27] the windows are
multiplied by it. Not in W3: its P:value keeps one sample a block, too noisy for a scale.

**Window** W = [min(lower bounds, F - R), max(upper bounds, F + R)], F the fitted B - A.

* W:hud6, W:hud12, W:effect2, W:mixed, W:eff_dh: **supported** if D is in W and outside the registered
  window; **falsified** if the whole interval is outside W; not discriminating if D is in both.
* **The table is supported on independent data** if all five are supported, **not validated** if any is
  falsified, else inconclusive. Support does not promote it: the registered units stay the default and the
  official measure, and the chi2/dof bar of 2 is a separate condition.
* **HUD linearity:** hud12 - 2 x hud6. An interval that excludes 0 means a single HUD price is an
  approximation here too. The four doses (4, 6, 9, 12) are then reported; no curve is chosen after the fact
  in this document.
* **Progress bars:** the pair price is reported with its interval. *Like a HUD text* if D is in the window of
  4 HUD text pairs, *above* or *below* if the whole interval is. No verdict on the table.
* **W:eff_cd, W:beam_cd:** interval above 0: the create costs more than the destroy; below 0: the destroy
  costs more; otherwise not separated. The table's rule is falsified if the interval is outside W.
* **W:eff_rm:** interval above 0: a removing destroy costs more than one that finds nothing.

## 4. Known limits

* Server Load Average looks 2 s back. If it lags, or the 120 actions do not line up with the sampled 2 s,
  W3's differences shrink toward 0 in both directions: a "not separated" is weak evidence for an even
  split. The pair price from the steady doses is not affected.
* In W3 the average number of standing effects is 60 in A and in B, but it rises in B and falls in A.
* The simulator's harness run shows the intended counts (120 creates or 120 destroys in the kept 2 s, in
  every block); whether the game keeps one action a tick under this load is assumed.
* Every entity is visible to Null, as in the fitted rows. Entities players see may cost more.
* The registered window of W:eff_dh is close to the fitted one's lower end: a small D there discriminates
  poorly.

## Deviations

None.
