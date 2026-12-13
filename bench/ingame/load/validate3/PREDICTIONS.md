# Pre-registered predictions: third validation, `fitted-2026-12-13` revision 2

Status: **written before any sitting; no in-game data exists for these pastes.** Nothing below may change
after the first paste has run, except under "Deviations", with the reason. It replaces `../validate2/`,
which was never run. `build.py` writes the tables, `decode.py` applies section 3 and `power.py` runs
that same code on simulated sittings.

## 1. What is tested

None of these rows is in the fit except W:effect4, which repeats a fitted row in a new sitting. P:value
is the load scale. Pastes are in order of worth: **Y1 stands alone**, then Y2, then Y3.

| Test | Question |
|---|---|
| **Y1** W:effect4 | Does the effect price, from one sitting, come back in another? |
| W:effect2, W:hud12 | Do the pair prices hold at half the effect dose and beyond the HUD doses? |
| W:mixed | Do prices add up when five kinds, extra destroys and plain actions share a tick? |
| W:eff_dh | Is a Destroy Effect that finds nothing as cheap as the HUD one its price comes from? |
| W:stand120 | Do 120 effects that only stand cost anything? The table has no such class. |
| **Y2** W:c_clock, W:c_global, W:c_position | Does one price fit conditions that read a clock, a global written every tick, or Position Of, at nearly equal node counts (24, 24 and 26 a rule)? |
| W:c_distance | Do conditions on `Distance Between` of two globals that never change cost load (the table: 0), and is that about 1 load per 1000 calls a second, as three readings suggest? |
| W:literal | Is a literal cheaper than a read? (the table: one price) |
| W:barhud4 | What does a progress bar pair cost? (the table: no price) |
| **Y3** W:timing | How much of work done only in the sampled 2 s does the sample see? Control for the next two. |
| W:eff_cd | Is an effect's cost in its create or in its destroy? The table charges the create. |
| W:eff_rm | Does a destroy that removes an effect cost more than one of an effect already destroyed? |

**Hypotheses formed on the fitted data, tested here for the first time:** clock reads, literals and
indexed reads have prices of their own (the split fit: a clock read 0.319 above another condition value
of 0.149; a literal 0.043 against a read 0.066). They are not in the table. Indexed reads are not tested.

## 2. Predictions

B - A, blocks A B B A A B B A, first 4 s of each dropped. Work is the simulator's (on-change-strict,
skirmish); for W:timing, W:eff_cd, W:eff_rm and W:stand120 it is the work of the kept seconds. Runs .2 and .3 of
Y3 have the predictions of .1. The table's interval is 3.18 s.d. and is shown, not used: section 3
judges by a fixed margin.

<!-- BEGIN GENERATED -->
Binary: `overrust 1.0.0-rc.4`, phase3/cost-refit-2 98ee85ef, sha256 `a31e7409c89b7e39ec5f1357ff12b418b76eb1d7385ab93a6c6f99bb8843ba61`.

### pastes/Y1-entities.ow (14.7 min, blocks of 12 s, 28 rules, sha256 `06bc8dcaf007f2e5...`)

| id | creates and destroys a second, B - A | other work a second, B - A | load A / B | **fitted B - A (F)** | the table's interval | registered units |
|---|---|---|---|---|---|---|
| P:value | none | value +200000 | 2.07 / 14.00 | **+11.93** | [+6.65, +17.21] | +11.93 |
| F3-AA | none | none | 8.79 / 8.79 | **+0.00** | [+0.00, +0.00] | +0.00 |
| W:effect4 | effect +250/+250 | action +500, value +2750 | 0.06 / 42.71 | **+42.65** | [+9.66, +75.64] | +0.28 |
| W:effect2 | effect +125/+125 | action +250, value +1375 | 0.04 / 21.37 | **+21.32** | [+4.83, +37.82] | +0.14 |
| W:hud12 | hud +750/+750 | action +1500, custom_string +750, value +14250 | 0.09 / 30.15 | **+30.06** | [+13.36, +46.77] | +1.21 |
| W:mixed | beam +62.5/+0, effect +62.5/+0, hud +125/+562.5, icon +62.5/+0, iwt +62.5/+0 | action +15937.5, custom_string +187.5, value +20875 | 0.03 / 33.47 | **+33.44** | [+16.26, +50.65] | +5.05 |
| W:eff_dh | effect +0/+3000 | action +3000, value +3000 | 10.69 / 25.57 | **+14.88** | [+1.44, +28.33] | +0.89 |
| W:stand120 | effect +0/+0 | value +250 | -0.00 / 0.01 | **+0.01** | [+0.01, +0.02] | +0.01 |

### pastes/Y2-conditions.ow (14.7 min, blocks of 12 s, 182 rules, sha256 `f7d992fd070453ef...`)

| id | creates and destroys a second, B - A | other work a second, B - A | load A / B | **fitted B - A (F)** | the table's interval | registered units |
|---|---|---|---|---|---|---|
| P:value | none | value +200000 | 2.07 / 14.00 | **+11.93** | [+6.65, +17.21] | +11.93 |
| F3-AA | none | none | 8.79 / 8.79 | **+0.00** | [+0.00, +0.00] | +0.00 |
| W:c_clock | none | condition_value +60000 | 2.42 / 16.93 | **+14.52** | [+7.42, +21.61] | +3.58 |
| W:c_global | none | condition_value +60000 | 2.46 / 16.97 | **+14.52** | [+7.42, +21.61] | +3.58 |
| W:c_position | none | condition_value +65000 | 2.42 / 18.14 | **+15.72** | [+8.04, +23.41] | +3.88 |
| W:c_distance | none | condition_value +44 | 0.00 / 0.01 | **+0.01** | [+0.01, +0.02] | +0.00 |
| W:literal | none | none | 20.52 / 20.52 | **+0.00** | [+0.00, +0.00] | +0.00 |
| W:barhud4 | bar +250/+250 | action +500, value +3000 | 0.06 / 0.24 | **+0.18** | [+0.09, +0.27] | +0.30 |

### pastes/Y3-create-destroy.ow (13.7 min, blocks of 6 s, 42 rules, sha256 `5f8b6b7b6236e44e...`)

| id | creates and destroys a second, B - A | other work a second, B - A | load A / B | **fitted B - A (F)** | the table's interval | registered units |
|---|---|---|---|---|---|---|
| P:value.1 | none | value +200000 | 2.07 / 14.00 | **+11.93** | [+6.65, +17.21] | +11.93 |
| F3-AA.1 | none | none | 8.79 / 8.79 | **+0.00** | [+0.00, +0.00] | +0.00 |
| W:timing.1 | effect +0/+0 | value +192000 | 2.01 / 13.47 | **+11.45** | [+6.38, +16.52] | +11.45 |
| W:eff_cd.1 | effect +60/-60 | value +480 | 0.34 / 9.98 | **+9.64** | [+1.82, +17.45] | +0.03 |
| W:eff_rm.1 | effect -0/+0 | none | 0.34 / 0.34 | **-0.00** | [-0.00, -0.00] | +0.00 |

W:eff_cd, D expected once divided by the share seen: +9.61 if the whole pair is in the create, -10.20 if it is in the removal.

Sitting: 43.1 min.
<!-- END GENERATED -->

The split fit predicts +17.7 for W:c_clock, +8.9 for W:c_global, +8.5 for W:c_position (S14's own price) and
-5.8 for W:literal. W:c_distance: about +12.6 at one price a call, +5 to +9 at one price a node (the
readings give 0.09, 0.10 and 0.16).

## 3. Decision rules (fixed before data)

D is the mean of the pairs B - A with its 95% t-interval, by the method of `../validate/decode.py`; in Y3 the
three runs of a test are one set of 12 pairs.

**Scale.** kappa = D(P:value) / 12.31, the mean of its five earlier readings (s.e. 0.23), not the fit's
11.93. Every D is divided by its paste's kappa, and the errors of both, the 0.23 included, go into the interval.

**Margin.** r = D / (kappa x F), F the fitted B - A. **Supported**: the whole interval of r is inside
[0.75, 1.33]. **Falsified**: the whole interval is outside it. Anything else: **not contradicted**, which is
no support. "Supported" therefore means correct to within a quarter to a third, and nothing finer; it does
not mean linear in the dose.

**Validity.** A paste counts only if
* the host had spawned before the first status row (the paste waits for it; if rows are missing, stop and
  paste again);
* |F3-AA| plus its half-width is under 2.0 load (Y3, three runs: 3.0);
* P:value ran and its interval is above 0.

A test is inconclusive after a guard stop, or with fewer than 3 valid pairs (Y3: 9 of 12). A paste the
game closes may run once more, reported as a rerun.

* **Entity prices** (W:effect4, W:effect2, W:hud12, W:mixed, W:eff_dh): supported on independent data if all
  five are; falsified if any is, naming it; else not contradicted, or inconclusive if one is missing.
* **The one condition price** (W:c_clock, W:c_global, W:c_position): the same, on its own line.
* **W:stand120:** under 2 load for 120 if the whole interval is within 2 of 0; a cost the table lacks if
  it is above 0 and reaches 2 or more; else not resolved.
* **Clock against global:** D(clock) - D(global), as a part of the split's 8.76. A clock read costs more if
  the interval is above 0.2 (two loads may differ by their own scale). The split's figure is judged by the margin.
* **W:literal:** a literal is cheaper if the interval of D is below 0; the split's -5.80 is judged by the margin.
* **W:c_distance:** costs load if the interval is above 0; one price a call (12.6) is judged by the margin.
  A cost here also means that an unchanged input does not stop the game from checking such a condition.
* **W:barhud4:** the pair price and its interval. No verdict.
* **Y3.** share = D(W:timing) / (0.96 x D(P:value)). If the lower end of its interval is under **0.5**, W:eff_cd
  and W:eff_rm are **inconclusive**. Otherwise both are divided by W:timing's figure over 0.96 x 12.31, which holds the share and
  the scale. W:eff_cd: above 0 the create costs more, below 0 the destroy; "all in the create" is judged by
  the margin. W:eff_rm: above 0, removing costs more than finding nothing.

Support does not promote the table: the registered units stay the default and the official measure, and
the chi2/dof bar of 2 is a separate condition. No split price enters the table from this sitting without
a new fit and its own validation.

## 4. Power

`power.py --sims 4000`, through `decode.py`. Noise: pair s.d. 0.73 in 16 s blocks on 2026-12-13, scaled to the
samples kept; a 12.4% scale for the whole paste; and for each test a scale of its own, s.d. 4% (column
"power") or 12.4% (column "apart": a class that does not share P:value's scale, which kappa cannot remove).
The paste's validity, 98% or more, is included.

### Validity

| truth and verdict | power | apart |
|---|---|---|
| Y1-entities: valid | 98% | 98% |
| Y2-conditions: valid | 98% | 98% |
| Y3-create-destroy: valid | 100% | 100% |

### Y1: each entity test

| truth and verdict | power | apart |
|---|---|---|
| W:effect4, price x1: supported | 98% | 85% |
| W:effect4, price x0.8: supported | 30% | 40% |
| W:effect4, price x1.2: supported | 63% | 55% |
| W:effect4, price x0.6: FALSIFIED | 96% | 83% |
| W:effect4, price x1.6: FALSIFIED | 94% | 75% |
| W:effect2, price x1: supported | 97% | 83% |
| W:effect2, price x0.8: supported | 24% | 36% |
| W:effect2, price x1.2: supported | 59% | 54% |
| W:effect2, price x0.6: FALSIFIED | 94% | 81% |
| W:effect2, price x1.6: FALSIFIED | 92% | 73% |
| W:hud12, price x1: supported | 97% | 84% |
| W:hud12, price x0.8: supported | 28% | 39% |
| W:hud12, price x1.2: supported | 62% | 54% |
| W:hud12, price x0.6: FALSIFIED | 95% | 82% |
| W:hud12, price x1.6: FALSIFIED | 93% | 74% |
| W:mixed, price x1: supported | 98% | 84% |
| W:mixed, price x0.8: supported | 28% | 39% |
| W:mixed, price x1.2: supported | 62% | 55% |
| W:mixed, price x0.6: FALSIFIED | 96% | 82% |
| W:mixed, price x1.6: FALSIFIED | 94% | 75% |
| W:eff_dh, price x1: supported | 97% | 80% |
| W:eff_dh, price x0.8: supported | 19% | 32% |
| W:eff_dh, price x1.2: supported | 56% | 52% |
| W:eff_dh, price x0.6: FALSIFIED | 89% | 76% |
| W:eff_dh, price x1.6: FALSIFIED | 90% | 72% |
| all five, prices x1: supported | 96% | 44% |
| all five, prices x1: any falsified | 0% | 2% |
| all five, prices x0.8: supported | 2% | 2% |
| all five, prices x0.8: any falsified | 2% | 44% |
| all five, prices x1.2: supported | 25% | 7% |
| all five, prices x1.2: any falsified | 0% | 27% |
| all five, prices x0.6: supported | 0% | 0% |
| all five, prices x0.6: any falsified | 98% | 98% |
| all five, prices x1.6: supported | 0% | 0% |
| all five, prices x1.6: any falsified | 98% | 97% |
| W:stand120, true cost 0: reported as a cost | 1% | 1% |
| W:stand120, true cost 2: reported as a cost | 94% | 92% |
| W:stand120, true cost 3: reported as a cost | 98% | 98% |
| W:stand120, true cost 5: reported as a cost | 98% | 98% |
| W:stand120, true cost 0: reported as under 2 | 93% | 93% |

### Y2: each condition and value test

| truth and verdict | power | apart |
|---|---|---|
| W:c_clock, the table's one price: supported | 97% | 79% |
| W:c_clock, the split's price (17.7 against 14.5): falsified | 0% | 7% |
| W:c_global, the table's one price: supported | 97% | 79% |
| W:c_global, the split's price (8.9 against 14.5): falsified | 84% | 71% |
| W:c_position, the table's one price: supported | 97% | 81% |
| W:c_position, the split's price (8.5 against 15.7): falsified | 97% | 91% |
| clock - global, 0 x the split's figure: a clock read costs more | 0% | 4% |
| W:literal, 0 x the split's figure: a literal costs less | 2% | 2% |
| clock - global, 0.5 x the split's figure: a clock read costs more | 89% | 72% |
| W:literal, 0.5 x the split's figure: a literal costs less | 98% | 98% |
| clock - global, 1 x the split's figure: a clock read costs more | 98% | 97% |
| W:literal, 1 x the split's figure: a literal costs less | 98% | 98% |
| W:literal, the split's figure: supported | 67% | 49% |
| clock - global, the split's figure: supported | 62% | 30% |
| W:c_distance costs nothing: cost found | 3% | 3% |
| W:c_distance costs nothing: one price a call supported | 0% | 0% |
| W:c_distance costs one price a call: cost found | 98% | 98% |
| W:c_distance costs one price a call: one price a call supported | 96% | 77% |
| W:c_distance costs one price a node, 0.12: cost found | 98% | 98% |
| W:c_distance costs one price a node, 0.12: one price a call supported | 0% | 0% |

### Y3: create against destroy, by the share of the timed work the sample sees

| truth and verdict | power | apart |
|---|---|---|
| share 1: inconclusive | 0% | 0% |
| share 1, all in the create: supported | 83% | 61% |
| share 1, all in the removal: create rule falsified | 100% | 100% |
| share 1, half and half: create rule falsified | 100% | 100% |
| share 1, half in the removal: eff_rm finds it | 100% | 100% |
| share 0.8: inconclusive | 0% | 0% |
| share 0.8, all in the create: supported | 60% | 43% |
| share 0.8, all in the removal: create rule falsified | 100% | 100% |
| share 0.8, half and half: create rule falsified | 100% | 100% |
| share 0.8, half in the removal: eff_rm finds it | 100% | 100% |
| share 0.6: inconclusive | 57% | 57% |
| share 0.6, all in the create: supported | 13% | 10% |
| share 0.6, all in the removal: create rule falsified | 43% | 43% |
| share 0.6, half and half: create rule falsified | 43% | 43% |
| share 0.6, half in the removal: eff_rm finds it | 43% | 43% |
| share 0.45: inconclusive | 100% | 100% |
| share 0.45, all in the create: supported | 0% | 0% |
| share 0.45, all in the removal: create rule falsified | 0% | 0% |
| share 0.45, half and half: create rule falsified | 0% | 0% |
| share 0.45, half in the removal: eff_rm finds it | 0% | 0% |

What this says: at exactly right prices Y1 supports all five entity tests 96% of the time, and 44% if each
class has a scale of its own. A table wrong by 20% is usually "not contradicted", and one wrong by 40% or more is
falsified. The table's one condition price cannot be told from the split's clock price by W:c_clock
alone (17.7 against 14.5 is inside the margin): W:c_global, W:c_position and the difference carry that.

## 5. Known limits

* Closed gates: A's condition rules may still have their gate checked every tick, as the simulator counts
  it (+2.4 in both arms). If the game does not, the first three D are up to 2.4 too high by the table's price.
* The host stands still, so W:c_position says nothing about a moving player.
* W:eff_cd's A makes 120 effects in the block's first second, 3 s before the sampled window; a longer lag than
  W:timing can see would move D down. Standing effects average 60 in A and in B; W:stand120 bounds what that hides.
* One action a tick in Y3 is the simulator's count (120 in the kept 2 s of every block); W:timing catches it if the game runs slower.
* Beams' create and destroy, in-world bars, and one HUD price at 6 a tick are not tested, to keep the time down.
* Every entity is visible to Null, as in the fitted rows. Entities players see may cost more.
* Predicted loads stay well under the guard of 180 average: the highest is W:effect4, +42.7, which averaged 67
  and peaked at 152 on 2026-12-13. A progress bar pair would have to cost 4 times an effect pair to reach the guard.

## Deviations

None.
