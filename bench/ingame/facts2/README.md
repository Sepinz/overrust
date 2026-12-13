# Next-sheet facts: rows 2, 6, 7, 8 and 9 (`facts2/`)

Self-checking in-game pastes for rows 2, 6, 7, 8 and 9 of `bench/ingame/SHEET-next.md`.
They have not been run in game yet.

- **Spec:** section 3 of `C:/OverRust-durable/evidence/phase3-sim/ledger-audit.md` (Q1 to Q15).
- **Row 9:** the "Skipped and deferred" part of `bench/results/2026-12-12-sitting.md`, and
  NOTES 2g, 2j, 2n, 2q and 2r of `C:/OverRust-durable/evidence/sitting-2026-12-12/`.
- **Conventions:** copied from `bench/ingame/facts/` and `limits/pools.ovr`.

Each paste is OverRust source (`.ovr`), compiled as follows (see "Which simulator the
predictions come from"):

- **life, world-tdm, r9-f1f and r9-f4g:** the same pinned binary as the 12-12 facts,
  `C:/OverRust-durable/bench-tools/overrust-rc4.exe`, sha256
  `27112256c8a936544d6853d512d57e57089dd66b13c47708a87bfaa95cf34c5f`.
- **num-a, num-b and arrays:** recompiled with phase3/main 70ecf17.
- **The f4g bisect:** hand-written (see below).

`MANIFEST.tsv` names each file's compiler.

## The pastes

| Paste | Sheet row | Mode | Questions | Elements | Est. at the sitting |
|---|---|---|---|---:|---|
| `num-a.ow` | 2 | Skirmish | Q1 (and the F1j/F1k repeat), Q2, Q3 | 1243 | 2 min |
| `num-b.ow` | 2 | Skirmish | Q9, Q14, Q15 | 771 | 2 min |
| `life.ow` | 6 | Skirmish | Q5, Q6, Q7 | 672 | 2.5 min |
| `arrays.ow` | 7 | Skirmish | Q8, Q12, Q13 (and the F4c repeat) | 1248 | 2 min |
| `world-tdm.ow` | 8 | **Team Deathmatch** | Q10, Q11 (and the F4i repeat) | 624 | 3.5 min |
| `r9-f1f.ow` | 9 | Skirmish | F1f repeat | 406 | 2.5 min |
| `r9-f4g.ow` | 9 | Skirmish | F4g, F4h through OverRust's own output | 226 | 1.5 min |
| `f4g-bisect/b0` to `b4` | 9 | Skirmish | why the hand-written f4g is refused | hand-written | 3 min |

The total is about 19 minutes, against the sheet's 35 for these rows. Row 2 is two pastes
rather than one: 23 rows do not fit on one screen with the layout below.

Three row-9 repeats are folded into other pastes, to save imports:

- **F1j/F1k** are rows Q1d and Q1f of `num-a`, with literal `True`. The rows Q1a to Q1c around
  them now make the control that was hidden on 12-12.
- **f4c** is rows F4c of `arrays`, with a short header.
- **F4i** is the last two rows of `world-tdm`. The rule now waits for `Is Game In Progress` and
  2 s more.

Each `.ovr` has comments that explain its rows. The sha256 of every `.ow` is in `MANIFEST.tsv`.

## Which simulator the predictions come from

**The predictions come from the merged simulator, not rc.4.**

- **Build:** origin/phase3/main at commit `70ecf1783fbd903079b34c50d284580ac487735d`. It has the
  simulator-evidence fixes, the ledger fixes and the speed-up.
- **Binary:** `overrust.exe`, sha256
  `08e02d3d17c70bcabfe3ef0e16b3a709d1cfa74dc1c1c049c539c6b368f76667`.
- **Runs:** in `sim-main/*.txt`.
- **Manifest:** `MANIFEST.tsv` names this build as `sim_build`, and as `compiler` for the
  recompiled pastes.
- **First pass:** made with 67964c6 (sha256 `595cbc8b...`). 67964c6 has the same code; 70ecf17
  differs only in docs.

**Pastes updated.** Seven rows had a merged prediction that differs from rc.4's: Q2b, Q2d and Q3a
(num-a), Q14a and Q14b (num-b), and Q12a and Q12b (arrays). Their "(sim ...)" text and pass checks
now carry the merged values. No other row and no control changed. num-a, num-b and arrays were
recompiled with 70ecf17.

**Superseded.** The rc.4 hashes of these three pastes are superseded:

- `num-a.ow`: `11a4cb5c...`
- `num-b.ow`: `657364c3...`
- `arrays.ow`: `1fbea5c0...`

The full old and new hashes are in `PREDICTIONS-main.md`, and the current ones in `MANIFEST.tsv`.
The other pastes keep their rc.4 compiles and hashes; their predictions are the same under both
simulators.

**In the simulator, every row with a prediction PASSes.** Every control is ok except Q10c, Q11c,
the F4i control, the F1f control and the F4g control. Those need dummy bots, damage or healing
events, or scores, which the simulator does not model.

**For the record.** `sim/*.txt` (rc.4's runs) is kept, and so is the rc.4 "Sim" column in the
tables below. For the 7 rows above, that column is no longer what the HUD prints: see
`PREDICTIONS-main.md`, where every row is compared, rc.4 against merged, with the ledger reason
for each change.

## Layout and row kinds (lessons of 2026-12-12)

- **Settings block and English names.** Every paste has a settings block (a rules-only paste
  does not import through Settings) and `Game Mode Start: Immediately`.
- **Results stay on the HUD.** There are no Small Messages, which would fall in hero select.
- **Title.** The Top title is short, for example `row 2a   stage N  (99 = done)`. Its second
  line reads `sim: P pass F fail  code C   controls: K ok B failed`.
- **Spacer rows.** The first two rows of each column (sort order 0 and 1) are spacers that show
  `-`. On 12-12, the rows there sat under the title box or the match clock (F1b, F1d, F1j2,
  F5b, N3b).
- **Short headers.** Headers are 45 characters or fewer in the large font, against about 120
  for f4c. Each header names the row and what it computes. The line below holds only the values,
  then the prediction in parentheses.
- **Row kinds:**
  - **PASS / FAIL** (green / red): the game equals, or differs from, the simulator's
    prediction. The prediction is written in the paste after `overrust simulate` was run on it.
  - **CONTROL ok / CONTROL FAILED** (blue / orange): a known game value, computed in the same
    way as its rows. If a control fails in game, the rows it covers are **inconclusive**.
  - **INFO** (yellow): no simulator prediction exists, because the simulator ignores dummy bots
    and score actions. The parenthesis gives its stand-in reading, marked "stand-in". That is
    not a prediction.
- **Run-time inputs.** Inputs come from `one` (set at run time) or Bools held in variables, so
  nothing is folded. `num-a`, `arrays`, `world-tdm` and `r9-f1f` write the literals `True` and
  `False` in Number slots where a row says so, as the 12-12 pastes did. Each of those forms
  imported on 12-12.

**Controls that fail in the simulator.**

- **Under rc.4:** Q3c (N3a), Q14c (F1q), Q15c and Q6c (F5a), and Q12c (R4a) failed. Each is a
  game value that rc.4 gets wrong.
- **Under the merged simulator:** all five pass.
- **In both:** the controls that need a bot or a score (Q10c, Q11c, F4i, F1f, F4g) fail, because
  the simulator ignores bots and scores.

In game, every control is expected to pass.

## How to run

Use the 12-12 procedure:

1. Invite Only lobby, English client, alone. Write down the build first.
2. Put the paste on the clipboard with `load.ps1`, which checks its hash.
3. Open Settings, click the clipboard icon, then Confirm.
4. Start, and pick a hero (any hero except Ana).
5. Take one screenshot of the whole screen at `stage 99`.

Notes for particular pastes:

- **num-a, num-b, arrays:** done about 1 to 3 s after you spawn. num-b and arrays wait for your
  spawn only in their last part.
- **life:** about 9 s after you spawn. A bot appears 3 m to your left (Team 2, slot 2, as in
  f5-alive).
- **world-tdm:** Team Deathmatch. Stay out of the fight. The rule waits for the match to be in
  progress (after Assemble Heroes and the countdown), then 2 s more. An Ana bot joins the other
  team next to you, and the report comes about 15 s later.
- **r9-f1f:**
  1. Walk out of the spawn room onto open, flat ground, and press **Interact**.
  2. An Ana bot is made 3 m to your right. It walks forward 4 times for 2 s, each time from the
     same start.
  3. Keep the area in front of it clear.
- **r9-f4g:** puts an Ana bot in **your own team**, slot 1.
- **f4g-bisect:** import only. Note *refused* (with the toast's text) or *imported*. Do not
  start the game. After each refused import, check that the importer still works by importing
  `facts/f4d.ow`, as on 12-12. Order:
  1. **b0** is the 12-12 `f4g-bare` unchanged. It must be refused; this is the bisect's control.
     If it imports, the refusal does not repeat on this build: write that down and stop.
  2. **b1** removes the Create Dummy Bot line (and the `Global.bot =` line after it).
  3. Only if b1 imports: **b2** uses `Team 2` instead of `Team 1`, **b3** uses slot 2 instead
     of slot 1, and **b4** uses `Vector(-3, 0, 0)`. Each is one change from b0.

  `facts/f4a.ow` (also 7 variables, rule on line 27) imported on 12-12. The one text that
  appears only in f4g and its variants is `Create Dummy Bot(Hero(Ana), Team 1, 1, ...)`, which
  is why the bisect starts there.

## Rows, predictions and what each outcome means

Values are listed in the order they appear on the HUD.

- **"Sim" column:** rc.4's `overrust simulate` (8 s runs; 40 s for life, world-tdm and r9-f1f),
  kept for the record.
- **Changed rows:** Q2b, Q2d, Q3a, Q14a, Q14b, Q12a and Q12b. The pastes now print the merged
  prediction for these, as listed in `PREDICTIONS-main.md`:

  | Row | Merged prediction |
  |---|---|
  | Q2b | k 31, ratio 1 |
  | Q2d | -1, True |
  | Q3a | -183.11, -167.85 |
  | Q14a | True True False |
  | Q14b | True True True |
  | Q12a | 2, -1 |
  | Q12b | 1, -1 |

- **Every other row:** the prediction is the same under both simulators.

### num-a (row 2a)

| Row | Computes | Sim prediction | Game outcome → meaning |
|---|---|---|---|
| Q1c CONTROL | `v+(1,1,1)`, `v*2`, v = (1, 2, 3) | (2,3,4), (2,4,6) | ok → Q1 rows count. FAILED → Q1 inconclusive |
| Q1a | `v+1`, `v-1` | (2,3,4), (0,1,2) | (2,3,4)/(0,1,2): the sim's broadcast is right, and `num.coercion` for vector ± number becomes Measured. 1 and −1: the vector counts as 0 (the sim is wrong, and an unrecorded rule on a common operation). 2 and 0: the vector counts as its X |
| Q1b | `1+v`, `v+0` | (2,3,4), (1,2,3) | The same reading. Also shows whether order matters (number first) and whether `+0` keeps the vector (1,2,3) or gives 0 |
| Q1d | `v+True`, `v-True` (F1j) | (2,3,4), (0,1,2) | 1 and −1 confirm 12-12 F1j at full confidence, now beside a working Q1a. If Q1a reads (2,3,4) but Q1d reads 1, True differs from 1 in vector arithmetic (unlikely after F1h) |
| Q1e | `v*True`; `w=v; w+=1` | (1,2,3), (2,3,4) | A scaled vector for `*` was seen on 12-12. `+=` reading 1 means Modify follows the `+` rule |
| Q1f | `w+=True`, `w-=True` (F1k) | (2,3,4), (0,1,2) | 1 and −1 confirm F1k |
| Q2c CONTROL | 10^8 / 10^7 | 10 | ok → the 10^k chain is exact up to 10^8 |
| Q2a | ratio 10^k / 10^(k−1), k = 9 10 12 15 20 25 30 | all 10 | The first k whose ratio is not 10 brackets the ceiling M between 10^(k−1) and 10^k. All 10 means M > 1e30, which contradicts 12-12 N4 (1e30 behaved as M): look again |
| Q2b | first k with ratio < 9.9, and that ratio | k 39, ratio 0 (rc.4 still overflows to 0) | k is the exact decade of the ceiling, and the ratio is M / 10^(k−1), which locates M within that decade. A ratio of 0 would mean overflow to 0 after all |
| Q2c INFO | 10^9 and 10^12 as text | `<1000000000>` `<999999995904>` | `<100000000>` for both means the text is capped at 1e8 for display only (with N4b, x > 1e8). The full digits mean the cap is not display-only and N4a's 100000000 was M itself |
| Q2d | (0−10^40)/10^40; 0−10^40 < −1e8 | 0, False | −1 and True: a negative ceiling of the same size, which settles `num.overflow`'s "with its sign". 0 and False: the sim's overflow to 0, which contradicts 12-12 |
| Q3c CONTROL | (asin(2)−90)·1e6 | 0 (the sim is wrong, as known) | −183.11 → ok (it repeats 12-12 N3a). Anything else → Q3 inconclusive |
| Q3a | (asin(1)−90)·1e6, (acos(−1)−180)·1e6 | 0, 0 | −183.11 and −167.85: asin(1) and acos(−1) equal the clamped values, and `num.trig-domain`'s "1 or more" becomes Measured. 0 and 0: the ends are exact, and the clamp is not a plain clamp |
| Q3b | ·1e6: asin(−2)+90, acos(2), asin_rad(2)−1.5707964 | 0, 0, 0 | +183.11 / near 0 / near 0 fix the other ends. The last value is radians: about 0 means the radian clamp is the f32 π/2 |

### num-b (row 2b)

| Row | Computes | Sim | Game outcome → meaning |
|---|---|---|---|
| Q9c CONTROL | 1+d==1 for d = 1e-5, 1e-4 | True False | ok → the band lies in (1e-5, 1e-4), as before |
| Q9a | d = 1.2e-5, 1.5e-5, 2e-5 | True True False | The flip point fixes the band. True True False matches the sim's 1/65536 |
| Q9b | d = 3e-5, 5e-5, 7e-5 | False False False | Any True here means the band is wider than the sim's. Record the last True |
| Q9d | 1000+d==1000 for d = 0.002, 0.005 | False False | True means a relative band at large magnitudes, which contradicts the absolute model |
| Q14c CONTROL | `False < 0`, with False held in a variable | False (sim wrong, known) | True → ok (12-12 F1q repeats). False → Q14 inconclusive |
| Q14a | True<2, True>0, False>−1 | True True True | Each value is one shape of `num.order-bool`. On 12-12, False ordered below −1 for `<`, so False>−1 may read False |
| Q14b | False>=False, True<=1, 0>False | True True False | The same. 0>False reading True would match F1q's "False below 0" |
| Q15c CONTROL | Is Alive(Null), Is Dead(Null), Is Alive(host) | False True True (sim wrong, known) | True False True → ok |
| Q15a | Is Alive(5), Is Dead(5), Is Alive((0,0,0)) | False True False | Either reading decides the unrecorded non-player case. True False True would mean non-players read as Null does |

### life (row 6)

| Row | Computes | Sim | Game outcome → meaning |
|---|---|---|---|
| Q5c CONTROL | host sampled 20× at 0.25 s: 2·Has Spawned + Is Alive | 20 × 3 | ok → the sampling works |
| Q5a INFO | the new bot, the same 20 samples | 2…2 (stand-in) | All 0: the bot never spawned, so the sim's instant-alive bot is wrong for this placement. 3…3 then 2: it spawned alive, then something killed it (map or placement). 3 throughout: F5e does not repeat |
| Q5b INFO | bot health at 1 s, 3 s, 5 s; distance moved | 0 0 0, 173.14 m (stand-in) | Health falling to 0 means it was killed. A large distance means it was moved, for example to a spawn |
| Q5d INFO | F5e's own steps: time waited by the Wait Until (10 = timed out), then Is Alive, Is Dead 1 s later | 10 s, False True (stand-in) | Waited 10 → the bot never met the condition. Waited < 10 and then False True → it died after spawning |
| Q6c CONTROL | Is Alive, Is Dead of Null | False True (sim wrong, known) | True False → ok |
| Q6a INFO | the stored bot 1 s after Destroy Dummy Bot: Is Alive, Is Dead, Has Spawned, Entity Exists | stand-in values | A clean reading decides `world.alive-left`. Entity Exists False repeats U14/F5e |
| Q7c CONTROL | Entity Exists of an effect, icon, beam and in-world text while alive (`1111`), and of the effect after Destroy Effect | 1111, True | ok → U14 repeats, and the reading works |
| Q7a | Entity Exists after Destroy Icon, Destroy Effect (on the beam), Destroy In-World Text | True True False | An icon reading False matches E5d and needs its own entry (`entity.exists-destroyed` split). Each value decides its kind |

### arrays (row 7)

Values are elements 0 to 3 and `n` = Count Of.

| Row | Computes | Sim | Game outcome → meaning |
|---|---|---|---|
| Q8c CONTROL | a[1]=7 on [10,20,30] | 10 7 30 0 n3 | ok → the writes work |
| Q8a | a[−1]=7, a[0.5]=7 | `10 20 30 0 n3` (ignored), `10 7 30 0 n3` (rounded to 1) | Decides `array.negative-write` and `fractional-write`. For example, 7 at index 0 for −1 would mean clamping |
| Q8b | a[1.5]=7, a[2.5]=7 | `10 20 7 0 n3`, `10 20 30 7 n4` (round half up) | Whether 2.5 rounds to 2 or 3; and whether 1.5 truncates (index 1) |
| Q8d | Slice(a, 0, 1.5), (0, −1), (0, 0.4): count and first two | n1 10 0, n0, n0 | Decides `array.slice-count`. n2 for 1.5 would mean the length rounds up or to the nearest |
| F4c CONTROL | Slice(a, 1, 1) | n1 20 0 | ok → slices read correctly |
| F4c | Slice(True,True), (False,True), (True,False) | n1 20, n1 10, n0 | Equal to the sim → True and False act as 1 and 0 (F4c, settled now that it is readable) |
| Q12c CONTROL | R4a: [5,6] in [[1,2],[5,6],[7]] | 1 (rc.4 wrong, known) | 2 → ok |
| Q12a | [] in [[1,2],[0]]; [[5]] in [[[5]],[1]] | −1, 0 | Under the flattened-first-element rule: an empty needle has no first element (−1, or 2 if read as 0); [[5]]'s first element [5] is the needle |
| Q12b | 5 in [[[1],[5]]]; [5,6] in [(5,0,0)] | −1, −1 | Shows whether flattening goes deeper than one level, and whether a vector's X matches a number. Each value decides `array.index-of-edge` |
| Q13c CONTROL | 1,100 appends keep | 1000 | ok → the cap repeats (L4) |
| Q13a | a=[]; a[1500]=7: count, a[1500] | 1000, 0 | 1501 and 7: no cap on writes (the sim is wrong, so `array.write-cap` becomes Contradicted). 1000 and 0: a cap as the sim has it. 0 and 0: the write is refused |

### world-tdm (row 8, Team Deathmatch)

| Row | Computes | Sim | Game outcome → meaning |
|---|---|---|---|
| Q10c CONTROL | Damage 30: Event Damage | (bots ignored) | 30 → ok (T1) |
| Q10a INFO | Heal 20 with 30 missing: by the host; by Null. Health gained, then `ev` = Event Healing | 0 ev 0 (stand-in) | 14 for both: a mode or hero factor. 20 with Null and 14 with the host: a healer factor |
| Q10b INFO | the same after Set Healing Received(bot, 100), then Set Healing Dealt(host, 100); the missing health | 0 ev 0 | 20 after either: that setting's default is not 100 in this mode |
| Q11c CONTROL | Modify Team Score +3 | (random stand-in) | +3 → ok (T14) |
| Q11a INFO | Score Of(bot) before, after Set 5, after Modify +2; whether the game is in progress | (random stand-in) | 0 5 7: the actions work after FIGHT, so the 12-12 failures were timing. 0 0 2: Set is ignored and Modify works. 0 0 0: player score actions do nothing in this mode |
| F4i CONTROL | Score Of(host) before, after Set 3 | (random stand-in) | 3 → ok, and F4i counts |
| F4i INFO | after Set False, after Set True | (random stand-in) | 0 and 1 → False and True act as 0 and 1 in Set Player Score |

### r9-f1f, r9-f4g (row 9)

| Row | Computes | Sim | Game outcome → meaning |
|---|---|---|---|
| F1f CONTROL | the bot is alive; distance moved at speed 100, before and after | (bots ignored) | Alive, and both over 1 m → ok |
| F1f INFO | distance moved in 2 s at speed False, then True | 0 0 | About 0.1 m at True: 1%. 0 at True: True is not taken as 1 here. Over 1 m: speed True is ignored |
| F4g CONTROL | Players In Slot(1, my team) is the bot; (0, …) is the host; Slot Of(host) | (stand-ins) | True True 0 → ok |
| F4g F4h INFO | Players In Slot(True, …) is the bot; (False, …) is the host | (stand-ins) | True True → True and False act as 1 and 0. If this paste imports, the 12-12 refusal was specific to the hand-written file |

## Questions the spec leaves open

1. **Predictions from rc.4 (resolved).** The predictions were re-run with the merged
   phase3/main, and the 7 rows that differ were updated in the pastes; see "Which simulator
   the predictions come from".
2. **Spacer rows.** Two `-` rows per column are a guess at the height of the title box and the
   clock. Check the first screenshot, and add a third spacer if a row is still covered.
3. **Q10.** Should the heal also be measured on a hero other than Ana (a hero factor)? The spec
   names only the healer and the settings.
4. **Q5.** f5-alive's bot was placed at −3 m. Here it is at the same place, and F1f's at +3 m.
   If Q5 shows the placement kills the bot, F1f is still valid only if its own control passes.
5. **Q7.** The beam is destroyed with Destroy Effect, as the Workshop has no separate Destroy
   Beam action. Is that the intended "Destroy Beam Effect"?
6. **f4g-bisect.** The variants are hand-written `.ow`, not OverRust output, because the question
   is about that hand-written file. They pass `overrust check`.
7. **Repeats not included.** The audit's other open repeats (G2 and N2 in clean rows) are not in
   sheet row 9 and are not included.

## Reproduce

```
O=C:/OverRust-durable/bench-tools/overrust-rc4.exe
$O check    num-a.ovr
$O compile  num-a.ovr -o num-a.ow
$O check    num-a.ow
$O simulate num-a.ovr --seconds 8      # 40 for life, world-tdm, r9-f1f
$O stats    num-a.ovr
```

This reproduces the rc.4 pastes: life, world-tdm, r9-f1f and r9-f4g. The block originally
reproduced all seven pastes, and `sim/`.

num-a, num-b and arrays are compiled with the merged build, and every `sim-main/` run is made on
the committed `.ow`:

```
M=<phase3/main 70ecf17>/target/release/overrust.exe   # sha256 08e02d3d...
$M check    num-a.ovr
$M compile  num-a.ovr -o num-a.ow                    # num-a, num-b, arrays only
$M check    num-a.ow
$M simulate num-a.ow --seconds 8      # 40 for life, world-tdm, r9-f1f
```

The merged `check` passes on every `.ow` (bisect files included) with no diagnostics. On the
`.ovr`, it warns only W0439 at `arrays.ovr:108`. That is the Q12 helper, which on purpose searches
an array of arrays. Simulating the `.ovr` instead of the `.ow` gives the same output apart from the
work counts.
