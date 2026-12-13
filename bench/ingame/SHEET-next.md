# Next in-game sheet

The sheet below "Done on 2026-12-13" was run that day: [report](../results/2026-12-13-sitting.md). The next list is still a draft.

Not scheduled. Overwatch is launched only with the owner's approval. The method follows the
2026-12-12 and 2026-12-13 sittings:
- Invite Only lobby;
- every paste hash-checked on the clipboard;
- confirmed results kept apart from inconclusive ones;
- Session 1 told before and after timed rows;
- every paste waits for the host's spawn before it makes a text, and a bot that must live is on the
  host's team;
- no F4g in a rule title;
- a screenshot of every result, import errors and Script Diagnostics included.

Every row needs a control that proves the check worked. A row whose control fails is
inconclusive and changes nothing. Pastes marked *to write* do not exist yet. Their spec is in
the source named, and each must pass `overrust check` and carry a sha256 in its manifest
before it goes on the final sheet.

## Next list (open after 2026-12-13)

| # | Question | Paste (status) | Control | Why it is open |
|---|---|---|---|---|
| 1 | **Heal interleaving:** does a Received Healing rule run inside a sequence with no wait | `facts3/p8-leaver-heal.ow` (P8b, written, not run) | "B own heal fired" reads `1 of 37` | P7 and P8 healed with healer Null, which raises no event. P8b heals with the host |
| 2 | **Entity Exists of a HUD text and of a progress bar text** (HUD and in-world), live and destroyed | *to write* | Text Count +1 for each create; an effect reads True live | Only the in-world text was read: False live, False destroyed |
| 3 | **Negative indices below -1:** writes at -2, -3 and beyond the length | *to write* | `a[1] = 7` gives 10 7 30; `a[-1] = 7` gives 7 20 30 (2026-12-13) | Only -1 was tried; it writes element 0 |
| 4 | **Heal factor and score actions in modes other than Team Deathmatch** | *to write*, from `facts2/world-tdm.ovr` | Damage 30 reads 30; Modify Player Score(bot, 2) adds 2; for the host row, Set Player Score(host, 3) reads 3 | Team Deathmatch healed 14 of 20; Skirmish 37 of 37. Set Player Score did nothing in Team Deathmatch |
| 5 | **The refitted price table's new validation set** | being prepared under `load/` by another agent; not ready | as registered with that set | Effects, beams and the create/destroy split were falsified. Predictions must be registered before the sitting. T1 stays in its registered units |
| 6 | **XC** | *to write*; needs a copy count K first | F3-AA includes 0; P:value is positive | K was never chosen and no merged paste was built (`bench/results/2026-12-13-xc-screen.md`) |
| 7 | **G11** (depth 3, Event Player shapes) | *to write*; spec on outline-evidence | none specified yet | No paste was written for 2026-12-13 |
| 8 | **A human leaver; `Local Player` per viewer** | *to write* | the same steps with a bot (P4, P8, P9) | Needs a second human client |

Optional, if time allows: V4 composites (`load/validate/`), and whether an enemy bot dies because of the
spawn room (read Is In Spawn Room in the tick it is made).

## Done on 2026-12-13

The rows as they were planned, with the outcome. Readings, controls and deviations: [report](../results/2026-12-13-sitting.md).
The files called `r9-f4g` and `f4g-bisect` then are `r9-slots` and `slots-bisect` now.

| # | Item | Paste (status) | Source of the spec | Est. | Settles | Outcome |
|---|---|---|---|---|---|---|
| 1 | **Library pools** P1 textcap, P2 ids, P3 destroys, P4 leave, P6 leave-texts, P7 entity-facts, then the libraries themselves: P5 entity, P5-ui | `verify/lib/pastes/` on phase3/main 1a66a77 (`MANIFEST.tsv`, readings in `EXPECTED.tsv`) | lib-verify design §4; RFC 0001 and 0002 in-game questions | 22 min | Last Text ID at the cap (repeat of L1 on 2.26), id reuse after a free, Entity Exists after each Destroy kind, what a leaving bot takes, the leaver at +1/+2 ticks, whether a rule runs inside a sequence with no wait, `evaluate_once` per player, and the two libraries' glue rules in the real game | **Done.** Settled, except heal interleaving: inconclusive (next list, 1) |
| 2 | **Numerics** Q1 vector ± number, Q2 where the ceiling starts and what large numbers show, Q3 arcsine/arccosine ends, Q9 the `==` band, Q14 ordered comparisons with Bools, Q15 Is Alive of a non-player | `facts2/num-a.ow`, `facts2/num-b.ow` (written, 4e70540) | ledger audit §3 | 8 min | `num.coercion` (F1j/F1k were low confidence), `num.ceiling-value`, `num.trig-ends`, `num.eq-tolerance`, `num.order-bool` | **Done** with the `-spawn` variants |
| 3 | **Rule-size k2 probes** and **G11** (depth 3, Event Player shapes) | `verify/rulesize/MANIFEST-k2.tsv` (phase3/rule-size); G11 on outline-evidence | Session 1 | 15 min | The size estimator's refit; about 0.6 points of T1 | k2 **done**; G11 **not run** (next list, 7) |
| 4 | **XC: not ready, not in this sitting.** The copy count K was never chosen and no merged paste was built. The controls F3-AA and P:value are already inside V1–V3 (row 5) | - | `bench/results/2026-12-13-xc-screen.md` | 0 | - | **Not run** (next list, 6) |
| 5 | **Fitted-model validation** V1 actions (value-matched action pairs, `x = 1` dose 1000/3000), V2 HUD and in-world text pairs (n=4/9, create/destroy imbalance), V3 icon/effect/beam pairs and Destroy All; V4 composites optional | `load/validate/` (written, dd0f252; predictions and decision rules pre-registered in PREDICTIONS.md) | owner decision 2026-12-13; cost-model audit §5 | 44 min (57 with V4; V5 optional, it can only bound the cost) | Whether an action costs about 0 and whether entity kinds price like HUD text; the fitted table stays experimental whatever the result | V1 to V3 **done**; V4, V5 not run |
| 6 | **Lifecycle** Q5 (a new bot reads dead after 1 s), Q6 a player who left, Q7 Entity Exists after Destroy Icon, Beam and In-World Text | `facts2/life.ow` (written) | ledger audit §3 | 6 min | `world.alive-left`, `entity.exists-destroyed` beyond effects | **Done**; Q7 inconclusive in this paste, its values supported by P3 and P9 |
| 7 | **Arrays** Q8 negative and fractional writes and slice lengths, Q12 Index Of at its edges, Q13 writes at large indices | `facts2/arrays.ow` (written) | ledger audit §3 | 5 min | `array.negative-write`, `array.fractional-write`, `array.slice-count`, `array.index-of-edge`, `array.write-cap` | **Done** |
| 8 | **World** Q10 heal factor, Q11 score actions (TDM; the 12-12 F4i control failed, so the rule must fire after the match's own score reset) | `facts2/world-tdm.ow` (written) | ledger audit §3 | 6 min | `world.heal-amount`, `world.score-actions` | **Done** for Team Deathmatch; the F4i row inconclusive (next list, 4) |
| 9 | **Repeats left open on 12-12** F1j with an unobscured v+1 control, f4c with a shorter header, f4g's refusal (bisect), F1f and F4i with working controls | `facts2/r9-f1f.ow`, `facts2/r9-slots.ow`, `facts2/slots-bisect/b0`–`b4` (written) | sitting report, "Skipped and deferred" | 10 min | Only what the clean repeats show | **Done**; F4i inconclusive; bisect `b1` to `b4` **not run** (moot: the rule title was the cause) |

## Not on the next list

- **Q4, filtered Player Left Match for a displaced bot:** the game side is already measured (join-filter 2026-12-08 F1); only the simulator must follow it.
- **Q3/Q4 of the old sheet (OverPy size mode, tick-0 corpus outputs):** waits for the owner's decision on pasting corpus outputs. XC uses only our hand-written workloads.

## Before the next sitting

- Write the pastes marked *to write*, run `overrust check` and the simulator on them, and register the
  predictions.
- `facts2/` was corrected after the sitting; see "Changes after the 2026-12-13 sitting" in its README. Its
  rows need no repeat, apart from the ones on the next list.
- Start no second Overwatch client: computer-use's open_application does.
