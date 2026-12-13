# facts2 predictions: rc.4 against the merged simulator

The pastes were not recompiled. Every `.ow` here still has the hash in `MANIFEST.tsv`, and the
"(sim ...)" text baked into each row is still rc.4's prediction. This file lists what the merged
simulator predicts for the same pastes.

| Build | Commit | `overrust.exe` sha256 | Output |
|---|---|---|---|
| rc.4 (pinned) | - | `27112256c8a936544d6853d512d57e57089dd66b13c47708a87bfaa95cf34c5f` | `sim/*.txt` (run on the `.ovr`) |
| merged phase3/main | `67964c6ee3c237cdd8bb8f9d0f30a1797640ccf2` | `595cbc8bcd7787383dc52e46937633c430449f98be60457c14a098f7fa8b7a75` | `sim-main/*.txt` (run on the committed `.ow`) |

The merged build is origin/phase3/main at 67964c6, built with `cargo build -j 6 --release -p overrust-cli`.
It includes phase3/sim-evidence (d5d1361), phase3/sim-ledger (3593d64) and phase3/sim-perf (979dbfe).
Ledger names below are from `docs/fidelity.md` at that commit.

**How the runs were made.** Each run is `overrust simulate <paste>.ow --seconds N`, with the same N as
`sim/` (40 for life, world-tdm and r9-f1f, otherwise 8). As a cross-check, the merged build was also
run on each `.ovr`, the way the README's Reproduce block makes `sim/`. Apart from the work counts,
the `.ow` and `.ovr` runs gave the same output. rc.4 run on the `.ow` also matched `sim/`. The
only other difference is the expected W0439 warning on `arrays.ovr:105`, the Q12 helper. So the
changes below come from the simulator, not from the input form.

**Checks.** `overrust check` with the merged build passes on all 12 `.ow` files (7 pastes and 5 bisect
files) with no diagnostics. Every paste hash is unchanged.

**Reading the HUD at the sitting.** A row's PASS or FAIL in game still compares against rc.4's
baked prediction. For the 7 rows marked **pred** below, the merged prediction is the "main"
column. A game value equal to it means the merged simulator is right, even when the HUD shows FAIL.

## Summary

- **Rows:** 54, the titles and the r9-f1f instruction row not counted.
- **Changed:** 17.
  - **12 predictions or controls:**
    - **7 predictions changed** (*pred*): Q2b, Q2d, Q3a, Q14a, Q14b, Q12a, Q12b.
    - **5 controls now pass in the simulator** (*ctrl*): Q3c, Q14c, Q15c, Q6c, Q12c. These
      are the five that failed under rc.4 by construction.
  - **5 stand-ins or bot readings, not predictions** (*stand-in*): world-tdm's four random
    score stand-ins, and the "alive" field of the F1f control.
- **Unchanged:** 37.
- **Unexplained:** none. Every change maps to a ledger entry.

Simulator totals on the title line (pass, fail, controls ok, controls failed):

| Paste | rc.4 | merged |
|---|---|---|
| num-a | 10 pass 0 fail, 2 ok 1 failed | 7 pass 3 fail, 3 ok 0 failed |
| num-b | 6 pass 0 fail, 1 ok 2 failed | 4 pass 2 fail, 3 ok 0 failed |
| life | 1 pass 0 fail, 2 ok 1 failed | 1 pass 0 fail, 3 ok 0 failed |
| arrays | 7 pass 0 fail, 3 ok 1 failed | 5 pass 2 fail, 4 ok 0 failed |
| world-tdm | 0 pass 0 fail, 0 ok 3 failed | the same |
| r9-f1f | 0 pass 0 fail, 0 ok 1 failed | the same |
| r9-f4g | 0 pass 0 fail, 0 ok 1 failed | the same |

## The five rc.4-failing controls

All five now pass under the merged simulator, each because of a **measured** ledger entry:

| Control | rc.4 | merged | Ledger |
|---|---|---|---|
| Q3c (N3a) | 0, FAILED | -183.11, ok | `num.trig-domain`, measured: asin(2) is 183.11 millionths under 90 |
| Q14c (F1q) | False, FAILED | True, ok | `num.order-false`, measured: a False held in a variable orders below 0 |
| Q15c (F5a) | False True True, FAILED | True False True, ok | `world.alive-null`, measured |
| Q6c (F5a) | False True, FAILED | True False, ok | `world.alive-null`, measured |
| Q12c (R4a) | 1, FAILED | 2, ok | `array.index-of-flat`, measured |

The controls that still fail in the merged simulator are Q10c, Q11c, the F4i control, the F1f
control and the F4g control. They fail for the same reason as under rc.4: the simulator ignores
dummy bots, healing and score actions. Each of them is recorded as `ignored:*` (contradicted) or
`oracle:*` (unknown) in the run's ledger summary. None is a new problem. In game, every control is
still expected to pass.

## Every row

Kinds: *pred* = a simulator prediction changed; *ctrl* = a control's simulator reading changed;
*stand-in* = an INFO stand-in or bot reading changed (not a prediction); `-` = unchanged.

### num-a (row 2a)

| Row | rc.4 | merged | Changed | Why (ledger) |
|---|---|---|---|---|
| Q1c CONTROL | (2,3,4) (2,4,6), ok | the same | - | |
| Q1a | (2,3,4) (0,1,2) | the same | - | |
| Q1b | (2,3,4) (1,2,3) | the same | - | |
| Q1d | (2,3,4) (0,1,2) | the same | - | |
| Q1e | (1,2,3) (2,3,4) | the same | - | |
| Q1f | (2,3,4) (0,1,2) | the same | - | |
| Q2c CONTROL | 10, ok | the same | - | |
| Q2a | all 10 | the same | - | |
| Q2b | k 39, ratio 0 | **k 31, ratio 1** | pred | `num.overflow` (measured): a number past the ceiling is held there, not set to 0. The simulator's ceiling is 1e30 (`num.ceiling-value`, unknown: the game's M lies somewhere in (1e8, 1e30]). f32 10^30 is above 1e30, so it and every later power hold at M. 10^30/10^29 stays near 10, and k=31 gives M/M = 1. In game, k is the decade in which M lies |
| Q2c INFO | `<1000000000>` `<999999995904>` | the same | - | Both are under 1e30. `num.ceiling-value` is recorded |
| Q2d | 0, False | **-1, True** | pred | `num.overflow`: -10^40 is held at -M, so -M/M = -1 and -M < -1e8. The negative side is the simulator's assumption (`num.ceiling-value`, unknown: "the sign here is the simulator's") |
| Q3c CONTROL | 0, FAILED | -183.11, ok | ctrl | `num.trig-domain` (measured) |
| Q3a | 0, 0 | **-183.11, -167.85** | pred | `num.trig-ends` (unknown): asin(1) and acos(-1) are taken as the measured end values of asin(2) and acos(-2) |
| Q3b | 0, 0, 0 | the same | - | `num.trig-ends`: asin(-2), acos(2) and the radian form are taken as exact |

### num-b (row 2b)

| Row | rc.4 | merged | Changed | Why (ledger) |
|---|---|---|---|---|
| Q9c CONTROL | True False, ok | the same | - | |
| Q9a | True True False | the same | - | |
| Q9b | False False False | the same | - | |
| Q9d | False False | the same | - | |
| Q14c CONTROL | False, FAILED | True, ok | ctrl | `num.order-false` (measured) |
| Q14a | True True True | **True True False** | pred | `num.order-bool` (unknown): a False is below every number, so `False > -1` is False |
| Q14b | True True False | **True True True** | pred | `num.order-bool`: a False is below 0, so `0 > False` is True. `False >= False` is True (equal) |
| Q15c CONTROL | False True True, FAILED | True False True, ok | ctrl | `world.alive-null` (measured) |
| Q15a | False True False | the same | - | `Is Alive` is `!Is Dead` for every value (`world.alive-null`). The non-player case is still unrecorded |

### life (row 6)

| Row | rc.4 | merged | Changed | Why (ledger) |
|---|---|---|---|---|
| Q5c CONTROL | 20 × 3, ok | the same | - | |
| Q5a INFO | 2…2 (stand-in) | the same | - | |
| Q5b INFO | 0 0 0, 173.14 m (stand-in) | the same | - | |
| Q5d INFO | 10 s, False True (stand-in) | the same | - | `world.alive-left` (unknown) is now recorded for the stored bot |
| Q6c CONTROL | False True, FAILED | True False, ok | ctrl | `world.alive-null` (measured) |
| Q6a INFO | False True True True (stand-in) | the same | - | `world.alive-left` (unknown) |
| Q7c CONTROL | 1111, True, ok | the same | - | |
| Q7a | True True False | the same | - | The values are unchanged, but the basis moved: the icon and the beam now fall under `entity.exists-destroyed-other` (unknown), split from `entity.exists-destroyed` (derived, now effects only) |

### arrays (row 7)

| Row | rc.4 | merged | Changed | Why (ledger) |
|---|---|---|---|---|
| Q8c CONTROL | 10 7 30 0 n3, ok | the same | - | |
| Q8a | `10 20 30 0 n3`, `10 7 30 0 n3` | the same | - | |
| Q8b | `10 20 7 0 n3`, `10 20 30 7 n4` | the same | - | |
| Q8d | n1 10 0, n0, n0 | the same | - | |
| F4c CONTROL | n1 20 0, ok | the same | - | |
| F4c | n1 20, n1 10, n0 | the same | - | |
| Q12c CONTROL | 1, FAILED | 2, ok | ctrl | `array.index-of-flat` (measured): the haystack is flattened and searched for the needle's first element |
| Q12a | -1, 0 | **2, -1** | pred | `array.index-of-edge` (unknown): an empty needle searches for 0, which is at index 2 of [1,2,0]. For [[5]], the first element [5] is an array, and `==` against the spread elements 5 and 1 never matches, so -1 |
| Q12b | -1, -1 | **1, -1** | pred | `array.index-of-edge`: rows are spread at every depth, so [[[1],[5]]] becomes [1,5] and 5 is at index 1. [5,6] in [(5,0,0)] stays -1: the vector does not equal 5 |
| Q13c CONTROL | 1000, ok | the same | - | |
| Q13a | 1000, 0 | the same | - | |

### world-tdm (row 8)

| Row | rc.4 | merged | Changed | Why (ledger) |
|---|---|---|---|---|
| Q10c CONTROL | 0, FAILED | the same | - | Bots and damage events are ignored (known) |
| Q10a INFO | 0 ev 0 \| 0 ev 0 | the same | - | |
| Q10b INFO | 0 ev 0 \| 0 ev 0, missing 0 | the same | - | |
| Q11c CONTROL | 79.80 -> 99.10, FAILED | 70.60 -> 88.10, FAILED | stand-in | Random `oracle:team_score` values; still FAILED, as expected (score actions are `ignored:*`). See the timing note below |
| Q11a INFO | -60.90 -67.20 17.90, in progress True | -45.50 -14.90 78.30, in progress True | stand-in | Random `oracle:score_of` values |
| F4i CONTROL | 94.10 -71.40, FAILED | 39.20 81.20, FAILED | stand-in | Random `oracle:score_of` values; still FAILED, as expected |
| F4i INFO | -36.20 37.20 | 15.70 67.60 | stand-in | Random `oracle:score_of` values |

### r9-f1f, r9-f4g (row 9)

| Row | rc.4 | merged | Changed | Why (ledger) |
|---|---|---|---|---|
| F1f CONTROL | alive False, 0 m, 0 m, FAILED | **alive True**, 0 m, 0 m, FAILED | stand-in | The bot is Null in the simulator (`ignored:create_dummy_bot`), and `Is Alive(Null)` is now True (`world.alive-null`). The distances are still 0, because movement is ignored, so the control still fails (known) |
| F1f INFO | 0 m, 0 m | the same | - | |
| F4g CONTROL | False True, host slot 0, FAILED | the same | - | Bots ignored (known) |
| F4g F4h INFO | False True (stand-ins) | the same | - | |

**Timing note (world-tdm, r9-f1f).** In both pastes, everything after the bot's
`Wait Until(Has Spawned(bot) && Is Alive(bot), 10)` now runs 10 s earlier. Examples: world-tdm's
Q10c goes from 16.05 s to 6.05 s, and r9-f1f's report from 23.07 s to 13.07 s. The cause is that
the simulator's bot is Null. Under rc.4, `Is Alive(Null)` was False, so the wait timed out at
10 s. Under the merged build, `world.alive-null` makes it True, so the wait passes at once. That
shift also moves when the random score stand-ins are drawn, which is why world-tdm's stand-in
values differ. It is not a new problem: in game, the real bot decides the timing.

## New problems

None. No change is unexplained. No control fails under the merged simulator for a reason other than
the known bot, heal and score gaps. `check` is clean on every paste.
