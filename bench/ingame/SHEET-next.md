# Next in-game sheet (draft, 2026-12-13)

Not scheduled. Overwatch is launched only with the owner's approval. The method follows the
2026-12-12 sitting:
- Invite Only lobby;
- every paste hash-checked on the clipboard;
- confirmed results kept apart from inconclusive ones;
- Session 1 told before and after timed rows.

Every row needs a control that proves the check worked. A row whose control fails is
inconclusive and changes nothing. Pastes marked *to write* do not exist yet. Their spec is in
the source named, and each must pass `overrust check` and carry a sha256 in its manifest
before it goes on the final sheet.

## Rows, in priority order

| # | Item | Paste (status) | Source of the spec | Est. | Settles |
|---|---|---|---|---|---|
| 1 | **Library pools** P1 textcap, P2 ids, P3 destroys, P4 leave, P6 leave-texts and adopt-across-wait | `verify/lib/pastes/` on phase3/lib-verify (P1–P4 on phase3/main; P6 on phase3/lib-verify-3) | lib-verify design §4 | 16 min | Last Text ID at the cap (repeat of L1 on 2.26), id reuse after a free (never tested: E3's `id_kind` compared with the last creation), Entity Exists after each Destroy kind, which entities a leaving bot takes |
| 2 | **Numerics** Q1 vector ± number, Q2 where the ceiling starts and what large numbers show, Q3 arcsine/arccosine ends, Q9 the `==` band, Q14 ordered comparisons with Bools, Q15 Is Alive of a non-player | `facts2/num-a.ow`, `facts2/num-b.ow` (written, 4e70540) | ledger audit §3 | 8 min | `num.coercion` (F1j/F1k were low confidence), `num.ceiling-value`, `num.trig-ends`, `num.eq-tolerance`, `num.order-bool` |
| 3 | **Rule-size k2 probes** and **G11** (depth 3, Event Player shapes) | `verify/rulesize/MANIFEST-k2.tsv` (phase3/rule-size); G11 on outline-evidence | Session 1 | 15 min | The size estimator's refit; about 0.6 points of T1 |
| 4 | **Load controls** F3-AA and P:value, then **XC**: p06 OverRust (.ovr) / OSTW, c01 OverRust / OverPy, and an A/A control | `load/F3-AA.ow`, `P-value.ow`; XC via `xc_build.py --pairs` (*K to choose*) | `bench/results/2026-12-13-xc-screen.md` | 5 × 4 min | Whether in-game load separates compilers where the simulator predicts it (+29% and −8.5%) |
| 5 | **Fitted-model validation** V1 actions (value-matched action pairs, `x = 1` dose 1000/3000), V2 HUD and in-world text pairs (n=4/9, create/destroy imbalance), V3 icon/effect/beam pairs and Destroy All; V4 composites optional | `load/validate/` (written, dd0f252; predictions and decision rules pre-registered in PREDICTIONS.md) | owner decision 2026-12-13; cost-model audit §5 | 44 min (57 with V4; V5 optional, it can only bound the cost) | Whether an action costs about 0 and whether entity kinds price like HUD text; the fitted table stays experimental whatever the result |
| 6 | **Lifecycle** Q5 (a new bot reads dead after 1 s), Q6 a player who left, Q7 Entity Exists after Destroy Icon, Beam and In-World Text | `facts2/life.ow` (written) | ledger audit §3 | 6 min | `world.alive-left`, `entity.exists-destroyed` beyond effects |
| 7 | **Arrays** Q8 negative and fractional writes and slice lengths, Q12 Index Of at its edges, Q13 writes at large indices | `facts2/arrays.ow` (written) | ledger audit §3 | 5 min | `array.negative-write`, `array.fractional-write`, `array.slice-count`, `array.index-of-edge`, `array.write-cap` |
| 8 | **World** Q10 heal factor, Q11 score actions (TDM; the 12-12 F4i control failed, so the rule must fire after the match's own score reset) | `facts2/world-tdm.ow` (written) | ledger audit §3 | 6 min | `world.heal-amount`, `world.score-actions` |
| 9 | **Repeats left open on 12-12** F1j with an unobscured v+1 control, f4c with a shorter header, f4g's refusal (bisect), F1f and F4i with working controls | `facts2/r9-f1f.ow`, `facts2/r9-f4g.ow`, `facts2/f4g-bisect/b0`–`b4` (written) | sitting report, "Skipped and deferred" | 10 min | Only what the clean repeats show |

Total: about 2 h 20 min, of which load is about 70 min. Load rows 4 and 5 can be split into a second sitting.

Row 5 uses 16 s blocks to fit the time; its resolution (1.73 load) is scaled from the 20 s figure, not measured. Run F3-AA first and, if its interval is wider than predicted, switch to `--block 20` (about 54 min for V1-V3).

## Not for this sheet

- **Q4, filtered Player Left Match for a displaced bot:** the game side is already measured (join-filter 2026-12-08 F1); only the simulator must follow it.
- **Library smoke test P5:** waits until the libraries exist (the owner decides their architecture first).
- **Q3/Q4 of the old sheet (OverPy size mode, tick-0 corpus outputs):** waits for the owner's decision on pasting corpus outputs. XC uses only our hand-written workloads.

## Before the sitting

- **Done 2026-12-13 (1df5758):** facts2 predictions re-run on phase3/main 67964c6 and embedded
  in num-a, num-b and arrays, recompiled with 70ecf17. Every predicted row passes in the simulator except the
  controls it cannot model (Q10c, Q11c, the F4i, F1f and F4g controls), which only the game can
  settle. See `facts2/PREDICTIONS-main.md`. Re-run again only if the simulator changes before the sitting.
- Q7's beam is destroyed with Destroy Effect, which is the Workshop's only way to remove a beam; that
  is the intended action.
