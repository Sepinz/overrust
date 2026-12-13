# Errata: the entity_pair figure was refitted at the wrong dose

Found by the independent cost-model audit (2026-12-13,
`C:\OverRust-durable\evidence\phase3-sim\cost-model-audit.md`); fixed on
`phase3/load-dose`. This file corrects nothing in place: the published
figures and the reports that use them stay as they were, and each
correction is here.

## The error

`P:entity_pair` (B: `Create HUD Text` then `Destroy HUD Text`; A: nothing)
reads **+22.6 [+21.9, +23.4]** in game, measured at **n=9** pairs a tick
(2026-12-01, session S1; [v0.9.0.md](v0.9.0.md), the calibration table).
The paste committed with the harness was at **n=96**, the dose
`experiments.py` chose from its first guess. That run averaged 222 and the
load guard stopped it ([v0.9.0.md](v0.9.0.md), "Why the game closed the
server").

The S7a refit (`verify/load/refit.py`) sets each published figure against
the simulated work of the committed paste, so it set +22.6 against the work
of 96 pairs a tick: 10.7 times the work the game ran. Every entity_pair price
it printed is too low. That includes the S7a, S7c and load-sitting-2 refits
and the column in [phase2-load2-refit.md](phase2-load2-refit.md).

The n=96 paste does not reproduce the published figure either: run as
committed, it reaches the guard.

## Where +22.6 came from

| Question | Answer |
|---|---|
| Which paste? | `calibration/P-entity_pair.ow` at n=9, harness 9b551fa (the calibration table says the first nine experiments ran on 9b551fa; P:entity_pair is the eighth) |
| Is the dose recorded? | Yes, twice: v0.9.0.md ("priced (n=9; n=96 stopped by the guard)") and `C:\OverRust-durable\session-notes\load-harness-findings-2026-12-01.md` item 8 ("~22.6 at n=9") |
| Is a paste hash recorded? | **No.** The raw screen lines, the pastes as run and the log were in `bench/out/load-2026-12-01/` on drive A:, which was lost on 2026-12-02 (`C:\OverRust-durable\lost-on-A-main-checkout.txt`). |
| Is the n=9 paste in Git? | **No.** Every committed version of the paste (9b551fa, d348701, 3348257, and up to 96695bc) is n=96. Nothing else holds an n=9 copy: not the other branches or the stash, not the 203 unreachable blobs, not the 104 copies under `C:\Projects` and `C:\OverRust-durable`. |
| How was n=9 chosen? | Not recorded. It is what `gen.py` gives when it is sized from the n=96 run's 222 (about 37 per 1000 pairs a second). |
| Is it independently checked? | Yes, loosely. If load is linear in the dose, n=9's +22.6 predicts 241 at n=96; the game showed 222 before the guard stopped it. |

**The committed paste is regenerated, not restored.** `experiments.py` now
fixes P:entity_pair at `ENTITY_PAIR_DOSE = 9` (`lo = hi = 9`), and `gen.py`
wrote `calibration/P-entity_pair.ow` (SHA-256 `8d81188f8896b9ae...`). Its
measured loop is 9 passes of one pair, without unrolling. That is the shape
the 2026-12-01 generator also gives at 9: its `unrolled` is the same, and 9
is odd, so it is not unrolled. The rest of the paste is the current harness (3348257 and later:
the five-line HUD and the 0.25 s guard), not 9b551fa's. Re-running it
reproduces the dose, not the exact paste of 2026-12-01.

The n=96 variant is not kept as a file: `gen.py --check` refuses pastes
that no experiment generates. If it is needed, it is `git show
3348257:verify/load/calibration/P-entity_pair.ow` (SHA-256
`efe4a340...`). **It exceeds the load guard: it averaged 222 and was
stopped.**

## What changed in the harness

- `refit.py`: each figure carries its dose (`n=` per tick, or None for a
  fixed workload). `PUBLISHED` has P:entity_pair at 9. Before it fits,
  `report` refuses a figure in two cases:
  - its committed paste shows another `n=`;
  - a `P:` series whose priced class does not move by the dose. That catches
    a series written from an older paste: the S7c series fails, with
    `entity_pair moves by 96`.

  The report now has a `Doses:` line.
- `decode.py --figures` writes an `n` column, the dose the screen showed.
  `refit.py --figures` checks it against the paste. A file without the column
  (load sitting 2's `load2.tsv`) is read as "not recorded": its pastes' dose
  is assumed, and the report names those figures.
- `test_load.Doses`:
  - every published row's dose equals its paste's;
  - a row at another dose is refused;
  - a stale series is refused;
  - P:entity_pair plans at 9.
  - The golden series now moves P:condition_value and P:raycast by their
    pastes' doses. `testdata/golden/README.txt` says how the golden changed.

## Every row's dose against its paste

The in-game dose is from the screen line where one survives. The pastes are
the committed ones (unchanged at 9b551fa, 3348257 and 1c5f5d2, except O7
and P:entity_pair).

| Figure | Session | Dose in game | Source of the dose | Paste `n=` before | Match |
|---|---|---|---|---|---|
| P:entity_pair | S1 | **9** | v0.9.0.md | **96** | **no: this errata** |
| P:action, value, custom_string, call_subroutine, start_rule, raycast, array_element, condition_check, condition_value | S1 | not recorded (screen lines lost) | the committed paste, unchanged since 9b551fa | 1000, 3200, 144, 640, 320, 160, 1600, 544, 1760 | assumed; no evidence of a mismatch |
| O2, O3, O4, O6, O9, O10 | S1 (O4, O6, O9 also S1b) | not recorded | the committed paste, unchanged since 9b551fa | 80, 352, 544, 8, 320, 496 | assumed |
| O7 | S1, S1b | 2 (8 re-issues every 4 ticks) | v0.9.0.md, "Measured at 8 re-issues every 4 ticks only"; paste changed from 136 to 2 by 1c5f5d2 to match | 2 | yes |
| O7 | S3 | 2 | screen line `O7 n=2` (sitting-2026-12-09) | 2 | yes |
| X:team, A18, A19s, A19n, S12, S13, S14, O8 | S1 | fixed workloads (no `n=`) | — | none | yes |
| L2:action_value, index_read, index_read2, index_write | S3 | 1000 each | screen lines | 1000 | yes |
| L2:index_write2, condition_value_5, condition_value_21 | S3 | 200, 704, 3200 | screen lines | 200, 704, 3200 | yes |
| P:reevaluation | S3 | 6500 | screen line | 6500 | yes |
| other L2 rows (S12_*, checks_values, reissue_*, bots_2, append_long) | S3 | fixed (no `n=` shown) | screen lines | none | yes |
| P:value | S4 | 3200 | screen line (sitting-2026-12-12) | 3200 | yes (not in `refit.py`'s inputs) |
| Vc partial (action, custom_string, call_subroutine, start_rule) | 2026-12-01 | not recorded | — | — | not used by any fit |

**P:entity_pair is the only mismatch found.** Nine S1 P: rows and six S1 O
rows cannot be verified, because their screen lines were lost. Their pastes
never changed dose between the generator's commit and the sitting.

## The corrected price

**Gross**, from the figure alone, linear in the dose:

- 22.6 / (9 × 0.0625) = **40.2 load per 1000 pairs a second** [38.9, 41.6].
- In action-side values (P:value, S1: 12.6 / (3200 × 0.0625) = 0.0630): **638
  value-equivalents per pair [594, 681]**. The interval combines both figures'
  standard errors (delta method).
- The audit gives 638 [594, 681]; recomputed here, the same.
- Pairing +22.6 with n=96 gives 3.77 per 1000/s, 10.7 times too low.
- The simulator counts a pair as 2 actions and 19 values: 27
  value-equivalents, about **24 times less**.

**In the refit** (per-class model, load units per 1000 a tick), recomputed
from:

- the series of `load_series` at this branch (44 files, kept in
  `C:\OverRust-durable\evidence\phase3-dose\series`);
- 2000 draws, seed 7, as in phase2-load2-refit.md.

The n=96 column is reproduced to the last digit by swapping in the S7c series
of the n=96 paste (`series-n96`).

| entity_pair | every-tick, before | every-tick, with load2 | on-change-strict, before | on-change-strict, with load2 | on-change-strict, load2 without nested arrays |
|---|---|---|---|---|---|
| published (n=96) | 137.967 [128, 147] | 59.905 [51.0, 68.6] | 137.824 [128, 148] | 59.831 [50.6, 68.3] | 140.370 [131, 150] |
| **corrected (n=9)** | **2413.662 [2331, 2495]** | **2335.600 [2253, 2419]** | **2413.519 [2325, 2496]** | **2335.525 [2251, 2418]** | **2416.064 [2333, 2499]** |

Net of the generic work the fit takes off, the price rises about 17.5 times
(about 39 times with load2), not 10.7 times. The generic work of a pair (the
values, the custom string) is fixed by other figures, so a dose 10.7 times
smaller leaves a much larger share of +22.6 to entity_pair. 2413.7 a tick is
38.6 per 1000 pairs a second. That agrees with the audit's fitted 604
value-equivalents and with Session 2's draft table `fitted-2026-12` (38.63 per
1000/s on `phase3/cost-model`, already at n=9).

**Nothing else in the refit changes.** Every other price, every interval
and every chi2 is identical to the digit, in all five columns. P:entity_pair
is the only figure that moves entity_pair, so the fit gives it its own figure
exactly whatever the dose.

The bootstrap intervals are as narrow as they were. The chi2 is still about
100 to 600 per degree of freedom, so they understate the error, as
phase2-load2-refit.md says. The audit's fit with a session term gives 604
[280, 928].

## Which conclusions change

| What | Where | Relied on the entity_pair price? | Consequence |
|---|---|---|---|
| The entity_pair column, and "the value price more than doubles, dragging raycast, custom_string and entity_pair down" | [phase2-load2-refit.md](phase2-load2-refit.md) | yes | **The column is about 17–39× low** (see above). The drag on entity_pair is small: with load2 it falls 3% (2414 to 2336), not 57% (138 to 60). The drag on raycast and custom_string, the nested-read finding and every other price stand. |
| S7a's "entity pair: 138", and the confounding of entity pair with custom string | [simulator-fidelity.md](../design/simulator-fidelity.md), S7a result | yes | **138 should read 2414.** Structurally the confounding still holds (only P:entity_pair moves both). In size it is now negligible: at n=9 the custom string is 0.2 of the 22.6. The S7c statement "every other price moves by under 1%" is unaffected. |
| The P:entity_pair row and its dose | [v0.9.0.md](v0.9.0.md) | no: the figure and n=9 are right | The paste committed with it was at n=96 and did not reproduce the figure. Now regenerated at n=9. No price from that session was promoted, so no decision moves. |
| D4 (+22.6, n=9) and E9 (n=96 stopped at 222) | `docs/research/simulator/inventory-docs.md` | no | Correct as written. |
| The simulator's work units and tick budget (`sim/mod.rs` `TICK_UNITS`, `overrust cost` `VALUE_WEIGHT`), `sim/prices.rs`, `sim/work.rs` | phase3/main | no: no entity price is committed, and a prices file is only read if given | **No change here** (Session 2 owns these on `phase3/cost-model`). A pair counts 27 value-equivalents; the game takes about 638. HUD create and destroy is one of the constructs the units underprice most. That is the audit's finding, not caused by this error. Session 2's `fitted-2026-12` already uses n=9. |
| Optimiser passes | `serverload/` | no: no pass prices entities | `churn.rs` leaves destroy-then-create of a HUD, effect or text unhandled. At about 638 value-equivalents a pair, against about 0.02 a re-evaluated value (P:reevaluation), that rewrite is worth more than the units said. That is an input to prioritising, not a changed decision. |
| W0605, W0616, W0654 (entities created in loops, remade texts and effects, heavy actions) | `analysis/stability.rs`, `docs/diagnostics.md` | no: their thresholds come from the game's limits and the crash guides | Unaffected. The measured price supports them. |
| std-costs `Entities` column | `stdcosts.rs`, `docs/std-costs.md` | no: it counts entity slots against the game's caps | Unaffected. |
| RFC 0001 (`entity`), "Server work" | `docs/rfcs/0001-entity.md` | no price used | Unaffected as written. `clear()` destroys a whole pool in one tick, and a create plus destroy is about 40 load per 1000 a second. Destroys alone are not measured. |
| The value price (about 9.15) that phase2-A4-sum.md quotes | `phase2-A4-sum.md` | no | Unchanged to the digit. |
| Promotions, prices files, `cost --prices` | — | no | No prices file was ever written from the refit, and no pass promotion used it. |

**No decision, optimiser cost or std cost relied on the published
entity_pair price.** Two docs repeat it: phase2-load2-refit.md and
simulator-fidelity.md. Each now has a pointer here, and so does v0.9.0.md,
whose committed paste was the wrong dose.

## Evidence

`C:\OverRust-durable\evidence\phase3-dose\`:

- `series/`: `load_series` at this branch, regenerated with the n=9 paste.
- `series-n96/`: the same, with the S7c series of the n=96 paste in place of
  P:entity_pair's.
- The six reports `refit-n9-*.md` and `refit-n96-*.md`: before load2, with
  `load2.tsv` (SHA-256 `F29E3295CDB426BB...`), and with load2 without
  `L2-index_read2` and `L2-index_write2` (`load2-without-nested.tsv`).
- The n96 reports were written by `refit.py` at 96695bc, which has no dose
  check.

What was measured, and what was not:

- **Measured** (in game, 2026-12-01): +22.6 [+21.9, +23.4] at n=9, and 222 at
  n=96 before the guard.
- **Derived:** the gross price and the value-equivalents. They assume load is
  linear in the dose.
- **Simulated:** the work.
- **Not measured:** the dose series (n=4 and n=9, the audit's experiment 6),
  and effects, icons and beams.
