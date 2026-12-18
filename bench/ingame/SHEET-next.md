# Next in-game sheet

The sheet below "Done on 2026-12-13" was run that day: [report](../results/2026-12-13-sitting.md). Rows 1 to 5
of the 2026-12-17 sheet were run on 2026-12-17 with the owner's approval: [report](../results/2026-12-17-sitting.md).
Rows 6 to 8 are deferred until those results are assessed.

**Outcomes of 2026-12-17 (rows 1 to 5):**
- Row 1: S12 and A21d settled; A21a to A21c inconclusive (C3 control failed).
- Row 2: `condition-order` saves -12.3 load; `operand-order` saves nothing.
- Row 3: not run (paste refused, fixed: `de0c3c8a639aba95`).
- Row 4: refused at import, so O7 is impossible as specified.
- Row 5: G11 4/4 PASS.

Still open: row 3 with the fixed paste; rows 6 to 8; a new C3 probe (see the report).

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

## The next sheet (ready for approval, 2026-12-17)

One ordered list. Rows 1 to 6 are written, checked with `overrust check` (rc.5) and hash-listed, with their
predictions registered before any run: `facts3/PREDICTIONS-next.md` for the facts rows,
`load/sitting4/PREDICTIONS.md` for the load rows. The timed rows (2, 3 and 8) use the load harness: Workshop
Expanse, step out of the spawn room, stand still, two screenshots, Session 1 told before and after.
Minutes include import and start-up.

| # | Row | Paste (sha256, first 16) | Control | Est. | What the answer decides |
|---|---|---|---|---|---|
| 1 | **S12/A21, semantic:** does the game skip an operand after a decisive one, in a rule's condition list (S12a, S12r), and inside `And`/`Or` in a value, an `If` and one condition (A21a to A21d)? The probe is one `Nearest Walkable Position`, read as a rise of Server Load Peak, three trials a row | `facts3/s12-a21.ow` (`cc100adfc6738429`) | T0 nothing evaluated reads "skipped"; C1 the probe alone "ran" with a median rise of 30 or more; C2 `True && probe`, C3 `probe && False`, S12c `[True, probe]` "ran" | 4 | S12a skipped and S12r ran: `condition-order`'s premise holds one evaluation at a time. A21 rows skipped: `operand-order` can save, and the simulator (which evaluates both) is wrong on work; ran: `operand-order` saves nothing. A21d: whether OverRust's split of `&&` into separate conditions is itself a saving |
| 2 | **S12/A21, load:** `condition-order`'s output against the written order (40 rules); `operand-order`'s output against the written `And` (160 a tick) | `load/sitting4/pastes/Z1-order.ow` (`0f3a947e53b694b6`) | P:value positive (the scale); F3-AA within 2.0 of 0 | 8.3 | Whether `--experimental condition-order` saves load in game (registered units predict -3.58, the fitted table -14.50): with row 1 it decides the pass's promotion (owner's decision), the largest work lever measured (-20.6% of the corpus's work). X:operand: A21 by load at ten times O2's old dose |
| 3 | **F3, Call Subroutine:** `Call Subroutine` of a one-action subroutine against the action inline, 1500 and 3000 a tick | `load/sitting4/pastes/Z2-calls.ow` (`de0c3c8a639aba95`; `baf390924be6afde` was refused on 2026-12-17) | as row 2 | 8.3 | The price of a call (registered units count it as one action: +22.4 and +44.7; the 2026-12-01 bound says at most +2.8 and +5.6). Prices outline's `balanced` rate, and so F7 (outline under the default goal, +3,659 calls a second on the corpus) |
| 4 | **Q-S1:** one Workshop setting (same category, name, default, range) written at six places: does it import, does the lobby list it once, does every place read the lobby's value? | `facts3/qs1-settings.ow` (`85a66472f304fbe8`) | "S1 control", written once, reads 5, then the lobby's 37 | 5 | All yes: `const-settings` (O7) may write the setting at every read, freeing up to 292 globals on the corpus. Refused, listed twice, or a place not following the lobby: O7 is off |
| 5 | **G11, `Event Player` at the third call level** (Session 1's priority): three each-player callers in one tick, then after waits; a write to `Event Player`'s variable three levels down; `Last Created Entity` at three levels (lower priority, cheap) | `facts3/g11-depth3.ow` (`ccfe72a60df716e7`, `--no-opt`) | each caller's level-0 read is itself; all three instances ran; the rule's own effect is not Null | 2.5 | PASS: lift the depth cap to 3 for `Event Player`-only sequences in player and subroutine rules, the relaxed outline variant (HO-1 -4.91% against -2.91%, which meets T1). FAIL: the cap stays 2 outside damage-taken rules |
| 6 | **F1j repeat**, `v + True`, `v - True`, `v * True` beside an unobscured `v + 1` (optional: 2026-12-13's num-a Q1a, Q1d, Q1e already settled it) | `facts3/f1j-repeat.ow` (`8a9e7990c643347a`) | `v + (1,1,1)` = (2,3,4); `v + 1` = 1 | 1.5 | Confirms `num.coercion` for a vector and a Bool on a clean screen; drop it first if time is short |
| 7 | **Heal interleaving:** does a Received Healing rule run inside a sequence with no wait (P8b) | `facts3/p8-leaver-heal.ow` (`dd2ffecb44e19a7d`, written, not run) | "B own heal fired" reads `1 of 37` | 3 | P7 and P8 healed with healer Null, which raises no event. P8b heals with the host |
| 8 | **The refitted price table's validation set** (Y1 entities, Y2 conditions, Y3 create against destroy; ranked, stop after any) | `load/validate3/pastes/Y1-entities.ow` (`06bc8dcaf007f2e5`), `Y2-conditions.ow` (`f7d992fd070453ef`), `Y3-create-destroy.ow` (`5f8b6b7b6236e44e`) | as registered with that set | 43.1 | Effects, beams and the create/destroy split were falsified on 2026-12-13; T1 stays in its registered units |
| 9 | **W0513a** (Session 1, 2026-12-18): subroutine `f` defined by a *disabled* rule first and again by an enabled rule | `facts3/w0513-sub.ow` (`59ab2a65a7d09928`) | import result (toast) recorded either way; if imported, the HUD reads `stage 1` | 1 | Imported, "enabled ran 1, disabled ran 0": the disabled duplicate is harmless, W0513 can stay a warning (or be dropped). Refused ("Multiple rules define the same subroutine"): W0513 for subroutines becomes E0506 (155 OverPy corpus files would then be refused as written) |
| 10 | **W0513b** (Session 1, 2026-12-18): one Workshop setting read by an enabled action and again by a *disabled* action | `facts3/w0513-set.ow` (`5d7050ca62e6a296`) | as row 9; then count "S value" under Workshop Settings | 1.5 | Imported, listed once, enabled read follows the lobby (5, then 37): a disabled repeat is harmless. Refused: W0513 for settings becomes E0507 |
| 11 | **C3 probe** (2026-12-18): which `&&`/`||` in a value skips its probe? `probe && f`, `probe && (one > 5)`, `If(probe && f)`, `f && probe`, `probe || t`, `t || probe` (globals; literal operands are folded by the optimiser and never written) | `facts3/c3-probe.ow` (`9592d6cfc31d1a87`) | T0 skipped; C1 ran with a median rise of 30 or more; C2 `t && probe` ran | 2.5 | Whether row 1's C3 "skipped" repeats and for which forms. Any "skipped" contradicts the simulator (which evaluates both operands) and re-opens A21a to A21c; all "ran" makes C3 of 2026-12-17 a one-off |

**Total: 75.7 minutes** of rows (rows 1 to 6: 29.6; row 7: 3; row 8: 43.1), about 85 with the lobby set-up
between pastes. Rows 1 to 5 alone: 28.1.

### Not ready (no paste; not in the total)

| Question | Paste (status) | Control | Why it is open |
|---|---|---|---|
| **Entity Exists of a HUD text and of a progress bar text** (HUD and in-world), live and destroyed | *to write* | Text Count +1 for each create; an effect reads True live | Only the in-world text was read: False live, False destroyed |
| **Negative indices below -1:** writes at -2, -3 and beyond the length | *to write* | `a[1] = 7` gives 10 7 30; `a[-1] = 7` gives 7 20 30 (2026-12-13) | Only -1 was tried; it writes element 0 |
| **Heal factor and score actions in modes other than Team Deathmatch** | *to write*, from `facts2/world-tdm.ovr` | Damage 30 reads 30; Modify Player Score(bot, 2) adds 2; for the host row, Set Player Score(host, 3) reads 3 | Team Deathmatch healed 14 of 20; Skirmish 37 of 37. Set Player Score did nothing in Team Deathmatch |
| **XC** | *to write*; needs a copy count K first | F3-AA includes 0; P:value is positive | K was never chosen and no merged paste was built (`bench/results/2026-12-13-xc-screen.md`) |
| **G11, the other items:** other values and events, `Last ...` across other creating actions, conditional and `Wait Until` waits, other callers of a waiting callee | *to write*, after row 5 | none specified yet | Lower priority (Session 1); row 5 asks the decisive item |
| **A human leaver; `Local Player` per viewer** | *to write* | the same steps with a bot (P4, P8, P9) | Needs a second human client |

**Not pursued: Q-P1** (does the profanity filter mask or refuse a `String Split` table joined with 0). Benefit too small: `pack-strings` saves 24 corpus elements under `--goal size`, which does not justify putting a filtered word into a lobby script on purpose. `pack-strings` stays `--experimental` only (size-study 10.9). No paste will be written.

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

- Rows 1 to 8 of the next sheet are written, checked and registered. The rows under "Not ready" still need
  their pastes, `overrust check`, the simulator and registered predictions.
- `facts2/` was corrected after the sitting; see "Changes after the 2026-12-13 sitting" in its README. Its
  rows need no repeat, apart from the ones on the next list.
- Start no second Overwatch client: computer-use's open_application does.
