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
| 1 | **Library pools** P1 textcap, P2 ids, P3 destroys, P4 leave, P6 leave-texts, P7 entity-facts, then the libraries themselves: P5 entity, P5-ui | `verify/lib/pastes/` on phase3/main 1a66a77 (`MANIFEST.tsv`, readings in `EXPECTED.tsv`) | lib-verify design §4; RFC 0001 and 0002 in-game questions | 22 min | Last Text ID at the cap (repeat of L1 on 2.26), id reuse after a free, Entity Exists after each Destroy kind, what a leaving bot takes, the leaver at +1/+2 ticks, whether a rule runs inside a sequence with no wait, `evaluate_once` per player, and the two libraries' glue rules in the real game |
| 2 | **Numerics** Q1 vector ± number, Q2 where the ceiling starts and what large numbers show, Q3 arcsine/arccosine ends, Q9 the `==` band, Q14 ordered comparisons with Bools, Q15 Is Alive of a non-player | `facts2/num-a.ow`, `facts2/num-b.ow` (written, 4e70540) | ledger audit §3 | 8 min | `num.coercion` (F1j/F1k were low confidence), `num.ceiling-value`, `num.trig-ends`, `num.eq-tolerance`, `num.order-bool` |
| 3 | **Rule-size k2 probes** and **G11** (depth 3, Event Player shapes) | `verify/rulesize/MANIFEST-k2.tsv` (phase3/rule-size); G11 on outline-evidence | Session 1 | 15 min | The size estimator's refit; about 0.6 points of T1 |
| 4 | **XC: not ready, not in this sitting.** The copy count K was never chosen and no merged paste was built. The controls F3-AA and P:value are already inside V1–V3 (row 5) | - | `bench/results/2026-12-13-xc-screen.md` | 0 | - |
| 5 | **Fitted-model validation** V1 actions (value-matched action pairs, `x = 1` dose 1000/3000), V2 HUD and in-world text pairs (n=4/9, create/destroy imbalance), V3 icon/effect/beam pairs and Destroy All; V4 composites optional | `load/validate/` (written, dd0f252; predictions and decision rules pre-registered in PREDICTIONS.md) | owner decision 2026-12-13; cost-model audit §5 | 44 min (57 with V4; V5 optional, it can only bound the cost) | Whether an action costs about 0 and whether entity kinds price like HUD text; the fitted table stays experimental whatever the result |
| 6 | **Lifecycle** Q5 (a new bot reads dead after 1 s), Q6 a player who left, Q7 Entity Exists after Destroy Icon, Beam and In-World Text | `facts2/life.ow` (written) | ledger audit §3 | 6 min | `world.alive-left`, `entity.exists-destroyed` beyond effects |
| 7 | **Arrays** Q8 negative and fractional writes and slice lengths, Q12 Index Of at its edges, Q13 writes at large indices | `facts2/arrays.ow` (written) | ledger audit §3 | 5 min | `array.negative-write`, `array.fractional-write`, `array.slice-count`, `array.index-of-edge`, `array.write-cap` |
| 8 | **World** Q10 heal factor, Q11 score actions (TDM; the 12-12 F4i control failed, so the rule must fire after the match's own score reset) | `facts2/world-tdm.ow` (written) | ledger audit §3 | 6 min | `world.heal-amount`, `world.score-actions` |
| 9 | **Repeats left open on 12-12** F1j with an unobscured v+1 control, f4c with a shorter header, f4g's refusal (bisect), F1f and F4i with working controls | `facts2/r9-f1f.ow`, `facts2/r9-f4g.ow`, `facts2/f4g-bisect/b0`–`b4` (written) | sitting report, "Skipped and deferred" | 10 min | Only what the clean repeats show |

Total: about 2 h 5 min, of which row 5 (load) is 44 min. Row 5 can be split into a second sitting.

Row 5 uses 16 s blocks to fit the time; its resolution (1.73 load) is scaled from the 20 s figure, not measured. Run F3-AA first and, if its interval is wider than predicted, switch to `--block 20` (about 54 min for V1-V3).

## Not for this sheet

- **Q4, filtered Player Left Match for a displaced bot:** the game side is already measured (join-filter 2026-12-08 F1); only the simulator must follow it.
- **XC (row 4):** needs a copy count K and built, checked pastes. K needs a mapping from simulated
  work to load, which row 5 tests.
- **Per-viewer `Local Player` values, and what a leaving human takes:** need a second human client.
- **Q3/Q4 of the old sheet (OverPy size mode, tick-0 corpus outputs):** waits for the owner's decision on pasting corpus outputs. XC uses only our hand-written workloads.

## Before the sitting

- **Done 2026-12-13 (1df5758):** facts2 predictions re-run on phase3/main 67964c6 and embedded
  in num-a, num-b and arrays, recompiled with 70ecf17. Every predicted row passes in the simulator except the
  controls it cannot model (Q10c, Q11c, the F4i, F1f and F4g controls), which only the game can
  settle. See `facts2/PREDICTIONS-main.md`. The pastes are frozen: a later simulator change moves only
  the simulator column, not the readings.
- **Read by eye:** P6 rows W7 and I print no verdict. At the report, screenshot the whole screen and note
  which `P6 W7` headers show (ALWAYS must, NEVER must not, or W7 is inconclusive) and the name in each
  `P6 I:` text (host and 3 bots).
- **P7 is the 435897f build on purpose** (it needs the old unguarded `Hud::adopt`).
- Q7's beam is destroyed with Destroy Effect, which is the Workshop's only way to remove a beam; that
  is the intended action.
