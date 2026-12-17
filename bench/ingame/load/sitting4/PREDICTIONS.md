# Pre-registered predictions: the next sitting's load parts (rows 1b and 2)

Status: **written 2026-12-17, before any sitting; no in-game data exists for these pastes.** Nothing below
may change after the first paste has run, except under "Deviations", with the reason. `build.py` writes
the tables and the pastes; `decode.py` applies section 3. The semantic part of row 1 is
`../../facts3/s12-a21.ow` (`../../facts3/PREDICTIONS-next.md`).

## 1. What is tested

| Paste | Test | Question | Decides |
|---|---|---|---|
| Z1-order | **X:condorder** | Does `--experimental condition-order` save load in game? A: 40 rules as written, `[sum of 11 reads of a global written every tick (always true), never == 1]`; B: the same rules in the order the pass writes, cheap test first. Each arm's rules read their own global, written only in that arm's blocks, so the other arm's rules are not checked again (A18, A19s) | Whether `condition-order` (opportunities-rc5 O2, -20.6% of the corpus's work in registered units) can be promoted; it waits on "a measured saving under the right condition model" (simulator inventory C1) and the owner's decision |
| Z1-order | **X:operand** | Does `--experimental operand-order` save load? A: `r = (sum != -9999) && (a == 5)` as written; B: `r = (a == 5) && (sum != -9999)`, the pass's output; `a` is 3, so B's left operand is False. 160 a tick | A21 by load, at a dose ten times what O2's null result could see: whether `operand-order` is worth keeping |
| Z2-calls | **F3:call1500**, **F3:call3000** | What does a `Call Subroutine` cost? A: `x = 1` inline N times a tick; B: `Call Subroutine(f3s1)` N times, `f3s1` holding `x = 1`. N = 1500 and 3000 (94k and 188k calls a second) | The price of a call, which outline's `balanced` rate (0.25 elements per call a second) assumes equals one registered action, and which `--goal size` ignores |

Both pastes carry the controls of the earlier sets: P:value (the load scale kappa) and F3-AA (the A/A
null). `build.py` stops unless the compiler's own passes write B from A (`check_passes`).

**Why F3 at these doses.** The size study's spec (N calls a tick of an 8-action sequence) was withdrawn in
`../f3.py`: the v0.9 calibration's P:call_subroutine (+0.5 [-0.3, +1.2] at 640 calls a tick, about 40,000 a
second) already bounds a call at about 0.03 load per 1,000 calls a second, and 8-action doses of 64 to 256 a
tick could not resolve below that. A one-action body lets the dose rise to 3000 calls a tick while A stays
near 15 load: at the bound a call would add about 2.8 and 5.6, which these blocks resolve (section 4).
The bound itself rests on one session whose paste provenance is not checked (size study, section 8).

## 2. Predictions

B - A, blocks A B B A A B B A of 12 s, first 4 s of each dropped. Work is the simulator's (rc.5,
on-change-strict, skirmish). **R** is the registered units (action 1, value and condition value 0.25: T1's
units), turned into load at the fitted value price; it is the primary prediction. **F** is the table
`fitted-2026-12-13` rev 2, secondary (experimental, four of its predictions falsified on 2026-12-13).

<!-- BEGIN GENERATED -->
Binary: `overrust 1.0.0-rc.5`, sha256 `8f05f77638519543d6c78eedfb7bcfd659ab2274771c7f19ffe2c10655cb4099`. Table `fitted-2026-12-13 rev 2`.

### pastes/Z1-order.ow (8.3 min, blocks of 12 s, 100 rules, sha256 `0f3a947e53b694b6...`)

| id | simulated work a second, B - A | load A / B (fitted) | **registered B - A (R)** | fitted B - A (F) | the table's interval |
|---|---|---|---|---|---|
| P:value | value +200000 | 2.07 / 14.00 | **+11.93** | +11.93 | [+6.65, +17.21] |
| F3-AA | none | 8.79 / 8.79 | **+0.00** | +0.00 | [+0.00, +0.00] |
| X:condorder | condition_value -59952 | 16.97 / 2.47 | **-3.58** | -14.50 | [-21.59, -7.42] |
| X:operand | none | 17.54 / 17.54 | **+0.00** | +0.00 | [+0.00, +0.00] |

### pastes/Z2-calls.ow (8.3 min, blocks of 12 s, 21 rules, sha256 `de0c3c8a639aba95...`)

| id | simulated work a second, B - A | load A / B (fitted) | **registered B - A (R)** | fitted B - A (F) | the table's interval |
|---|---|---|---|---|---|
| P:value | value +200000 | 2.07 / 14.00 | **+11.93** | +11.93 | [+6.65, +17.21] |
| F3-AA | none | 8.79 / 8.79 | **+0.00** | +0.00 | [+0.00, +0.00] |
| F3:call1500 | action +93750, call_subroutine +93750 | 9.81 / 9.81 | **+22.37** | +0.00 | [-5.06, +7.40] |
| F3:call3000 | action +187500, call_subroutine +187500 | 15.40 / 15.40 | **+44.74** | +0.00 | [-10.11, +14.80] |

X:operand if the game stops at B's false left operand (A21 holds): simulated work B - A value -230000; registered **-13.72**, fitted -13.72 [-19.79, -7.65]. The rows above are the simulator's own rule, both operands evaluated: 0.

X:condorder if the game evaluated every condition of a rule (S12 false): 0.

`--experimental condition-order` writes B from A: `['((((((((((Global.wa + Global.wa) + Global.wa) + Global.wa) + Global.wa) + Global.wa) + Global.wa) + Global.wa) + Global.wa) + Global.wa) + Global.wa) != (-9999);', 'Global.never == 1;']` becomes `['Global.never == 1;', '((((((((((Global.wa + Global.wa) + Global.wa) + Global.wa) + Global.wa) + Global.wa) + Global.wa) + Global.wa) + Global.wa) + Global.wa) + Global.wa) != (-9999);']`.

`--experimental operand-order` writes B from A: `Global.r = (((((((((((Global.a + Global.a) + Global.a) + Global.a) + Global.a) + Global.a) + Global.a) + Global.a) + Global.a) + Global.a) + Global.a) != (-9999)) && (Global.a == 5);` becomes `Global.r = (Global.a == 5) && (((((((((((Global.a + Global.a) + Global.a) + Global.a) + Global.a) + Global.a) + Global.a) + Global.a) + Global.a) + Global.a) + Global.a) != (-9999));`.

Sitting: 16.6 min.
<!-- END GENERATED -->

Other answers the game may give, fixed now:

* **X:condorder** if the game evaluated every condition of a rule whatever its order (S12 false): 0. R
  (-3.58) and F (-14.50) differ fourfold because the table prices a condition value at 0.19 per 1000 a
  second against the units' 0.06; validate3's Y2 tests that price, this row tests the saving's sign and
  size.
* **X:operand** if the game stops an `And` at a false left operand (A21 holds): R -13.72 (above). The
  simulator evaluates both operands, so its own prediction is 0.
* **F3** under the 2026-12-01 bound (0.03 load per 1000 calls a second): at most +2.8 and +5.6. F (the call
  class assumed 0 in the fit, its bound [-5.06, +7.40] and [-10.11, +14.80]): 0.

## 3. Decision rules (fixed before data)

As `../validate3/PREDICTIONS.md` section 3, whose code `decode.py` imports: D is the mean of the pairs B - A
with its 95% t-interval; kappa = D(P:value) / 12.31 (its mean in five earlier readings) and every D is
divided by its paste's kappa, errors included; the margin is r = D / (kappa x prediction), **supported** if
the whole interval of r is inside [0.75, 1.33], **FALSIFIED** if the whole interval is outside it, else **not
contradicted**.

**Validity of a paste:** the host had spawned before the first status row; |F3-AA| plus its half-width under
2.0 load; P:value's interval above 0. A test is inconclusive after a guard stop or with fewer than 3 valid
pairs.

* **X:condorder.** The pass **saves load** if the interval of D/kappa is below 0; **costs load** if above 0;
  otherwise no saving shown. R and F are each judged by the margin. Promotion needs "saves load" here
  **and**, in `../../facts3/s12-a21.ow`, S12a skipped and S12r ran; it stays the owner's decision. "No saving
  shown" with S12a skipped would mean the game re-checks a rule's conditions in a way the on-change model
  does not describe: the pass stays experimental and the simulator's condition model is reopened.
* **X:operand.** r = D / (kappa x -13.72). **A21 holds** at the predicted size if r is supported by the
  margin; **holds, size off** if the lower end of r is above 0.25 and r is not supported; **both operands
  evaluated** if the whole interval of r is inside [-0.25, 0.25]; else not resolved. If both evaluated (and
  s12-a21's A21a ran), `operand-order` cannot save and is withdrawn or left a no-op.
* **F3.** Per dose, p = D / kappa / (calls a second / 1000), in load per 1000 calls a second, also given as
  values a call (p divided by the fitted value price, 0.0597). R (a call as one registered action, four
  values) is judged by the margin. **Linear** if D3000 - 2 x D1500 has an interval that includes 0.
  - **The rate.** The `balanced` rate charges a call as one action of the registered units. If R is
    FALSIFIED below (calls cost less than an action), the rate overcharges calls by 4 / c, c the values a
    call; outline under the default goal (F7, opportunities-rc5 O1: +3,659 calls a second on the corpus,
    summed over the three scenarios) then costs at most p_high x 3.659 load in game, which is reported, and
    F7 may go ahead on load grounds. If R is supported, the rate stands. If R is FALSIFIED above, the rate
    for calls is too low by c / 4 and outline under `--goal size` must be priced again before T1 is
    re-judged (T1 itself stays in its registered units, by the owner's decision).

Support does not promote the fitted table; registered units stay T1's measure.

## 4. Power (by hand, not simulated)

Noise from the 2026-12-13 sitting: pair s.d. 0.73 in 16 s blocks (12 s kept), so about 0.89 with 8 s
kept, and a standard error of about 0.45 for 4 pairs. With the pooled degrees of freedom the half-width is
about 1.0 to 1.4 load.

* X:condorder: R's -3.58 is 8 standard errors from 0, so a saving of the registered size is found; the
  margin cannot support R (the interval of r is about +-0.35 wide), but it falsifies F's -14.5 if R is
  right, and R if F is right.
* X:operand: -13.72 against 0 is 30 standard errors; "both evaluated" needs |D| under 3.4.
* F3: the bound's 2.8 and 5.6 are 6 and 12 standard errors; R's 22.4 and 44.7 would be unmistakable.
  The doses keep A near 10 and 15 load, far under the guard of 180.

## 5. Known limits

* X:condorder's sum reads a global written every tick, the case A19n measured; a condition on values that
  change without an event (time, positions) is sampled (A20) and not tested here.
* 40 rules in each arm stand through the whole paste; when their global does not change they cost
  nothing measurable (A18, A19s: -0.2 and +0.8).
* F3's body is one literal action; a longer body costs the same in A and B. Whether a call's cost grows with
  the callee's length is not tested (the withdrawn seq8/seq2 pair asked that).
* One sitting: within-session intervals understate the spread between games (v0.9 report).

## Deviations

- **2026-12-17, Z2-calls refused at import.** The game (2.26.0.1 - 156318.1) refused `baf390924be6afde`:
  "Multiple rules define the same subroutine". Each F3 part carried its own `harness: f3s1` rule (its
  standalone program needs it), so the merged paste defined `f3s1` twice; rc.5 `check` passed it. Z2 was not
  run, so nothing was measured. `build.py` now keeps the first definition of each subroutine and stops on any
  repeat. The rebuilt Z2 is `de0c3c8a639aba95` (21 rules). Every prediction, dose and block is unchanged;
  only the paste's hash and rule count moved. Z1 was rebuilt byte for byte.
