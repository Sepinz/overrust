# Load sitting 2: the refit with its figures

> **Erratum (2026-12-13):** the entity_pair column was fitted at the wrong dose (n=96, not the measured n=9) and is about 17-39 times low; nothing else in the tables changes. See [errata-entity-pair-dose.md](errata-entity-pair-dose.md).

The load model refitted (`verify/load/refit.py`, S7a) with the figures of
load sitting 2 (sitting of 2026-12-09, decoded by `decode.py --figures`
after the parser fix `24eb5b0`). Nothing in the simulator changes here:
its prices stay provisional (`sched.tick-budget`), and the finding below
goes to Session 1 for a decision.

Inputs: the series from `load_series` at `24eb5b0`
(`bench/out/load-series`, 44 files), the published figures of
2026-12-01, and `load2.tsv` (SHA-256 `F29E3295CDB426BB...`, 21 lines).
Bootstrap: 2000 draws, seed 7. Left out as before: O7, S13, L2-reissue_2,
L2-reissue_4, L2-bots_2, L2-append_long.

## Before and after

Prices per unit of each class as refit.py reports them, per-class model:

| class | every-tick, before | every-tick, with load2 | on-change-strict, before | on-change-strict, with load2 | on-change-strict, load2 without nested arrays |
|---|---|---|---|---|---|
| action | 0 (<= 9.83) | 0 (<= 9.82) | 0 (<= 4.77) | 0 (<= 7.82) | 0 (<= 4.25) |
| value | 3.950 [3.76, 4.14] | 9.154 [9.01, 9.29] | 3.960 [3.76, 4.15] | 9.159 [9.02, 9.30] | 3.978 [3.78, 4.16] |
| condition_check | 29.716 [27.6, 31.8] | 19.026 [16.9, 21.1] | 8.693 [6.06, 11.4] | 0 (<= 41.8) | 0 (<= 15.0) |
| condition_value | 6.341 [6.19, 6.49] | 7.771 [7.63, 7.90] | 10.435 [10.2, 10.6] | 12.024 [11.9, 12.2] | 12.026 [11.9, 12.2] |
| custom_string | 22.393 [17.2, 27.8] | 1.577 [0, 6.70] | 22.355 [16.6, 27.9] | 1.557 [0, 6.74] | 19.467 [14.5, 24.9] |
| call_subroutine | 0.781 [0, 1.93] | 0.781 [0, 1.95] | 0.781 [0, 1.95] | 0.781 [0, 1.92] | 0.781 [0, 1.96] |
| start_rule | 0 (<= 35.5) | 0 (<= 48.1) | 0 (<= 16.2) | 0 (<= 38.7) | 0 (<= 16.2) |
| raycast | 41.498 [36.7, 46.3] | 15.478 [10.9, 20.2] | 41.451 [36.9, 46.3] | 15.453 [10.9, 20.1] | 41.360 [36.6, 46.1] |
| array_element | 2.344 [1.50, 3.13] | 0 (<= 10.8) | 2.323 [1.52, 3.16] | 0 (<= 8.11) | 2.282 [1.44, 3.06] |
| entity_pair | 137.967 [128, 147] | 59.905 [51.0, 68.6] | 137.824 [128, 148] | 59.831 [50.6, 68.3] | 140.370 [131, 150] |
| reevaluation | unpriced | 0.060 [0, 0.26] | unpriced | 0.061 [0, 0.26] | 0 (<= 1.59) |
| chi2 / degrees of freedom | 7422.7 / 18 | 27070.1 / 32 | 1950.8 / 18 | 19350.5 / 33 | 3355.4 / 31 |

Intervals are bootstrap, or a profile bound where the price is at 0.

## Finding: a nested array read costs far more than the model says

With all of load2 the fit is much worse (on-change-strict chi2 per degree
of freedom 108 → 586), and the value price more than doubles, dragging
raycast, custom_string and entity_pair down with it. Two figures cause it:

* `L2-index_read2` (`x = arr2[3][7]`, rows of 20): +103.6 measured, where
  `L2-index_read` (`x = arr[i]`) is +14.1. The simulator counts twice the
  values (4000 against 2000), the game takes roughly 7 times the work
  (approximate: both figures are noisy, each with its own standard error).
* `L2-index_write2`: +32.0 measured against +3.6 for `L2-index_write`;
  the simulator counts 400 actions and 1200 values against 1000 values.

Without these two, chi2 per degree of freedom returns to the earlier
fit's (108), and most prices stay within their earlier intervals. Two do
not (on-change-strict): condition_value rises to 12.026 [11.886, 12.168]
from 10.435 [10.211, 10.647], and condition_check drops to 0 (<= 15.0)
from 8.69; the condition figures of load2 read above the earlier model
(below). Most plausibly a read of a row of
an array of arrays costs in proportion to the row's length (the row is
copied), which the simulator's counts (`array_element`) do not model; a
row length series (rows of 5, 20, 80) would separate a per-element cost
from a fixed surcharge. `--proposed` (`array_length`) does not explain it:
array_length 0.010 [0, 0.088].

The nested figures explain the rise from 108 to 586; they do not make the
model adequate. The 108 baseline is itself rejected by refit.py's own
criterion (a chi2 far above its degrees of freedom: 3355.4 on 31 here,
1950.8 on 18 before load2). Its largest residuals, without the nested
figures (on-change-strict, per class, in standard errors): S14 -29.7,
`L2-condition_value_21` +30.6 (+57.8 measured, +38.5 model),
P-condition_value +25.8, S12 +16.9 and +9.3 (model 0), and
`L2-condition_value_5` +10.9 (+15.4 against +8.5). The condition figures
pull in opposite directions (S14 below the model, the condition-value
series above), so the condition terms, not only nested reads, need
another look before any price is adopted.

## Not done

The simulator's prices are not changed: S7 fits them, and which model to
adopt (and whether nested reads need their own class) is Session 1's
decision. The load series was generated at `24eb5b0`, before the
simulator corrections of `p2s/sim-corrections`, which change values, not
what is counted; the series was not regenerated after them.

Outputs: `C:\OverRust-durable\qual\load2-refit-2026-12-09\`
(`refit-before.txt` `6E2D9E93...`, `refit-after.txt` `0604C9F7...`,
`refit-proposed.txt` `288F0D49...`, `refit-no-nested.txt` `00865A61...`,
`load2-no-nested.tsv` `49CBF74E...`).
