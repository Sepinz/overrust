# Phase III research: simulator fidelity, server load, Workshop limits (2026-12-12)

Bench session, branch `phase3/bench`. This is research and preparation only:
- No simulator or compiler code was changed. The simulator is frozen until the in-game sitting, and correctness fixes go through Session 1.
- The game was not launched.

The evidence reviews behind this report are kept raw in
`C:/OverRust-durable/evidence/phase3-bench/research/2026-12-12-review-*.md`. They are:
- simulator fidelity;
- server load;
- Workshop limits;
- in-game inventory.

Each review was compiled read-only by a separate reviewer agent and checked here against the files it cites.

The probes that answer the open questions are written, compiled with rc.4 and simulated. They are in `bench/ingame/`, ordered in `bench/ingame/SHEET.md`.

## 1. Which fidelity gaps block which optimisations

Seventeen gaps are open (review table), and an eighteenth was found later (row 7). Most are low value for optimisation. Ranked by the size of the optimisation they hold back:

| Rank | Gap | Holds back | Size | Probe |
|---|---|---|---|---|
| 1 | No load model. The work model fails chi-square: 300/5 in the best refit, and that only after O7 and S13 were dropped on seeing the misfits, with the action price at 0. With sitting 2 the figure is 3355/31. One noisy pair suggests indexed row reads cost much more than flat reads (+103.6 against +14.1). That the cost depends on row length is a hypothesis. | Every pass judged by load:<br>- no-churn<br>- O8<br>- const-tables<br>- packed-structs<br>- pack-strings<br>- the `balanced` outline rate (`Call Subroutine` is guessed at 0.25) | `balanced` outline: at most about −3.0% elements. The study's −3.86% was the rate-0 figure from before the soundness changes. Also every runtime claim. | None needed for the call price. `P:call_subroutine` already measured +0.5 [−0.3, +1.2] at 640 calls a tick (v0.9.0.md:471), which bounds it at about 0.03 load per 1,000 calls a second. `balanced` can price a call near 0 from that bound. |
| 2 | Bool/Null in Number parameters. There is no `to_num`. `compare` treats Null as 0 but False ≠ 0. | const-forms, with per-callee exclusions | about −2.0% elements (T2) | F1, F4 (`facts/`) |
| 3 | Outline call semantics G1–G10. Only two levels have been measured (A10). | The depth cap, waiting callees, the G1 split, G3 sharing | Depth cap: 3,908 elements, 0.67% in sample. That is the figure with no cap at all (−3.67% against −3.00%). G9 tests three levels, so a pass licenses a cap of 3, which recovers only part of it. The work limit was not checked without the cap. On HO-1 the build as it is measures −2.91% (section 6). | `outline/outline.ow` |
| 4 | The `==` band: the game's lies in [1.0e-5, 1e-4); the simulator uses 1/65536 absolute. | f32-fold; the comparison forms of const-forms | −0.38% | Not prepared (X9 refinement, `1+k·1e-5`). Proposed for the sitting after this one. |
| 5 | Entity re-evaluation per viewer (A25 has no row). | O8; the destroy-then-create rewrite | small | Not prepared. It needs two teams. |
| 6 | String Split on letters (F2). | pack-strings | part of T2 | F2 (`facts/`) |
| 7 | **Saturated ticks are clipped silently** (found 2026-12-12 with Session 1's load_corpus errata). The simulator stops a tick at the action cap (`sched.action-cap`, 50,000 actions, Assumed) or at the provisional work budget (`sched.tick-budget`, 100,000 units: an action 1, a value 0.25; not fitted). `cost` then reports the clipped rate and gives no sign that it did. A bare `While(True)` gives exactly 3,125,062.5 actions/s in every scenario (50,001 × 62.5 ticks). Corpus programs 61 and 77 give exactly 2,584,000/s (41,344 a tick) in every scenario under both builds. That is below the action cap, so it is the work budget if their values run at about 234,624 a tick (14.66 M/s), otherwise a cap not yet identified. Either way both builds hit the same ceiling. | Any pass on a program that saturates: its saving cannot be seen. v0.9's `living-players`/`loop-builtins` (−11.6% on 61 and 77 under v0.9's simulator) reads as 0 on the current one. Also every ranking (W0602, `balanced`) on such programs. | 2 of 191 corpus programs known; not surveyed | None in game: the game shuts such a server down, which neither cap reproduces quantitatively. Simulator side (Session 1): `cost` should report the number of clipped ticks and which cap clipped them, and refuse a work comparison when either side clipped. |

**Circularity: `compare` cannot settle these alone.**
- `no-churn` and O8 use the same recording rules (A24, A25) in the optimiser and in the simulator. A `compare` "same" for those passes therefore only shows that the two agree with each other.
- Three equality notions are in use:
  - `compare`: about 4 f32 steps, with Null = 0;
  - the bench harness: 1e-5 relative, with Null, False and 0 coerced;
  - the game: an absolute band of unknown size.

  A "same" or "differs" near these edges depends on which notion is used. The competitor "differs" counts in the baseline already carry this caveat.
- **Recommendation (to Session 1, after the sitting):** add one in-game paste per pass whose `compare` evidence is circular. Do not treat a `compare` "same" as soundness evidence for those passes.

**Docs out of step with code or evidence.** Handed to Session 1, who applied all of them in 12e7f87 after checking each against the evidence (I do not edit docs/). Three were adjusted:
- A27 passed once, not twice.
- no-churn's evidence is the 12-01 promotion audit, so only O8 is fully circular.
- The "locale leftovers" item was withdrawn: it came from the inventory reviewer and names no rows.
- `simulator-fidelity.md` says "15 measured"; `fidelity.rs` registers 16.
- Its "Where it stands" section is stale on `==` and on Resurrect.
- `std-and-packages.md` labels per-player text accounting "measured (L1)". It is not measured: L1 used texts visible to nobody.
- `phase3.md` says entity caps are "unverified, 32–128". N4–N6 measured 128 each.
- W0653's note still called the call depth unknown (C6 ran 1,001 levels in game, where the probe stopped). Corrected after Session 1's check: the simulator already stops at 10,000 levels, and the 64 cited by the source review was the debugger's break point and stale message text. W0653 now cites 1,024 (12e7f87).
- `verify/schedule-observed.txt` still shows a FAIL against an old prediction.

## 2. Measuring server load, and comparing compiler outputs at runtime

**What is established.**
- **Within one paste:** the ABBAABBA harness resolves about 1.5 load units, with a block s.d. of 0.54.
- **Across pastes:** `wrap.py` resolves about ±0.6 at a load of 20 with 8 pairs. It degrades to about ±6 near saturation.
- **The game closes the server** on work within a single tick, whatever the Average says. A guard cannot prevent this.
- **The cost model:** "work" ranks code by how often it runs. It does not predict load, and no fitted price list passes chi-square. Between sessions, the same pass (O7) measured −92 and −109, and those intervals are disjoint.

**What does not yet exist:**
- A/A controls;
- a positive control repeated in every sitting;
- any comparison of compilers in game.

**Method adopted for this phase.**
1. **No new price probe for `Call Subroutine`.**
   - The F3 doses first drafted here (64 to 256 calls a tick) could not have resolved a price under the bound already measured (+0.5 [−0.3, +1.2] at 640 calls a tick). The expected effect was 0.24 to 0.48, against a detection limit of 1.5.
   - The dose pastes were withdrawn after review.
   - **F3-AA** stays as the sitting's null control: A and B are the same code, so its interval should include 0.
   - **P:value** (`verify/load/calibration`) is re-run as a positive control. It is judged against the spread between sessions, not against its single earlier interval [11.9, 13.4]: O7's two sessions gave disjoint intervals, so one session's interval is too narrow a standard.
2. **Compare compiler outputs inside one paste (XC, `bench/ingame/load/xc.py`).** New tool.
   - **How it works.** It merges two builds' Workshop text into one harness paste:
     - each build's variables and subroutines are renamed apart;
     - every rule except subroutines gets the harness gate `Global.gk == code`;
     - `--copies K` repeats each gated rule to bring the load into the harness's range;
     - `--tick` turns waits of 0.25 s or more into 0.016 s, identically in both builds.
   - **What B−A means.** It is the difference in load between two compilers' code for the same program, measured on one server, so differences between servers drop out.
   - **Limits.** It measures a transformed program:
     - an extra condition on every rule;
     - K copies sharing state;
     - a faster tick.

     So it ranks the outputs' per-execution cost. It does not predict load in a real match. Programs with entities, bots or event-driven rules are not suitable.
   - **Controls.** A/A merges one build with itself under two labels.
   - **Fixed after review:**
     - `Loop;` becomes `Loop If Condition Is True;`, so a loop stops with its gate.
     - `While(True)` is refused.
     - Run-once rules are written once, not K times, to avoid a single-tick burst.
     - `D.Va` is no longer read as a variable.
     - Variable and subroutine limits are checked on the merged paste.
     - `--emit-parts` writes each build's transformed rules as a standalone program. These can be run through `compare` (to check that the transform kept the builds equivalent) and through `cost` (to size K).
   - **Pilot selection.** On p05, the rc.4 and OverPy parts do the same simulated work (2,995 actions a second each), so the pair is effectively A/A. A pilot pair must show a simulated difference large enough to resolve. If none does, the pilot is skipped.
   - **Status.** Verified so far only on p05 (rc.4 against OverPy):
     - the merged paste passes `overrust check`;
     - every variable access is renamed, and the tool now refuses to write a paste with an unrenamed access.
3. **Whole programs across pastes** (`wrap.py`) stay the fallback for programs XC cannot take. Use a balanced crossover, at least 8 adjacent pairs, and two sessions on different days. Report the range across sessions, not a pooled figure.
4. **Report closures and start-up peaks as a separate outcome.** They are a risk measure, not part of the load average.

**What can be claimed today about compiler runtime efficiency: nothing measured in game.** Every runtime figure in the baseline and follow-ups is simulator work. Those figures rank code by execution count and should be described that way.

## 3. Workshop limits for the `entity` and `ui` libraries

**Headline.** The design premise that "the 128-text limit counts per-player texts per player" is not supported.
- L1 measured texts visible to nobody.
- W0606 and the simulator assume one server-wide pool, and public forum posts agree.
- The `ui` library should not be built on the per-player premise until E1 is read.

| Question | Why it matters to the libraries | Probe |
|---|---|---|
| E1: is there a text budget per viewer, or one pool? Does one text for everyone cost 1 slot or 1 per viewer? | `ui`'s slot allocator and its per-player HUD design | `limits/pools.ow` E1a–E1c. The second viewer is a bot. If texts visible only to bots look free, confirm with two human clients before relying on it. |
| E2: do effects, icons and beams share one 128, or have 128 each? Do texts share with them? | `entity`'s pool sizing (one allocator or three) | E2a, E2b |
| E3: can a slot be reused in the same tick? What do Last Created Entity and Last Text ID read after a refused creation? | Detecting a failed creation without a count read | E3a–E3c |
| E5: what is cleaned up when a bot dies, respawns or leaves, for entities from the bot's rules and from global rules? | Leak handling in both libraries | E5 (INFO rows and screenshots; predicted by hand, since the simulator ignores Create Dummy Bot) |
| Play More Effects: does it raise 128? | Capacity | Not prepared (needs the extension) |
| 511-byte runtime string limit; 4 icons per string | `ui` text building | Not prepared; proposed next |
| Rule size: about 98 KB | Large generated `ui` rules | Read from Script Diagnostics during the R1 re-pastes (no new paste) |
| A creation budget within one tick | Closures on bursts (8 heavy actions in one tick closed the server) | Not prepared. It needs load-harness work and risks a closure, so it comes after the load controls. |

The other limits are settled well enough for design: 32,768 elements, 128 variables per scope, 1,000 array elements, 128 Custom String characters, call depth of at least 1,001 (where C6 stopped), 12 bot slots.

## 4. What the sitting unlocks, in order

1. **G10, G3/G7:** soundness of the outlining already shipped in `--goal size`. A failure here means a fix before M1 ships, not an optimisation.
2. **G9:** whether a depth cap of 3 is sound. Session 1 measured the corpus (12e7f87, size-study §9) at cap 2 −3.00%, cap 3 −3.62% and no cap −3.67%. The work limit holds in all three (+0.40%, +0.42%, +0.42%; largest program +4.64%), and no program is larger. So a G9 pass recovers 0.62 points on the corpus. On HO-1 (−2.91% at cap 2) that probably still falls short of 3.5%. G9 is worth doing but does not decide T1, so it keeps normal priority.
3. **F1/F4/F2:** the T2 rewrites const-forms (about −2%) and pack-strings.
4. **E1/E2:** the pool model of the `ui` and `entity` libraries, before they are designed further.
5. **F3-AA and P:value:** the sitting's null and positive controls, which XC depends on.
6. **XC pilot:** whether runtime comparisons between compilers are measurable in game at all. Until it reads, the benchmark makes no runtime-efficiency claim between compilers.

## 5. HO-2 (held-out, second selection)

- **Registration.** HO-2 was pre-registered (`bench/p3/heldout2/PREREG-HO2.md`, 5ff153d) before any fetch. It uses a new candidate source: GitHub code search for Workshop text.
- **Selection.** 46 repositories were new relative to HO-1's candidates. Of these:
  - 35 lacked an accepted licence;
  - 6 were eligible.

  After duplicate removal, 2 programs remained in 2 repositories (frozen at b96ce8e, manifest sha `0cf7d705…`).
- **Results with rc.4.** OverRust compiled both programs, WrightKit (Workshop text) neither, and OverPy round-trip one.
  - Equivalence was "same" for every compile that succeeded. Both controls were usable.
- **Conclusion.** The licensed pool outside the development corpus is close to exhausted by these two searches. Pooled stratum W is now 17 programs from 12 repositories. No further held-out selection is planned unless a new source of licensed programs appears.

## 6. M1 (d6e1813) on the held-out set: T1

T1 is judged on HO-1 as registered (bench/p3/m1/PLAN.md, deviation 1). The build is d6e1813, sha `df45866c…`.

- **Programs.** 12 of 21 HO-1 programs compile under both goals, all Workshop text from 8 repositories. The 9 others fail under both goals: the 6 programs of stratum O and 3 Workshop-text programs. rc.4 compiles the same 12 of 15 Workshop-text programs.
- **Results:**

| Condition | Result | Bar | Holds |
|---|---|---|---|
| (i) elements | −2.91% (95% CI 1.68–3.54% by programs; 1.59–3.48% by repositories) | ≥ 3.5% | no |
| (ii) work | +0.19% total, +0.54% largest program | ≤ +0.6%, ≤ +5% | yes |
| (iii) behaviour | 12/12 same with rc.4's simulator and with M1's | all | yes |
| (iv) no program larger | 0 larger | 0 | yes |

- **Verdict:** T1 is **not met**, on elements, and it agrees with the corpus figure (−3.00%).
- **Registration.** T1 was registered before the two-level call cap was added in review. Without the cap the corpus gave −3.9%, then −3.67% with the soundness guards. The target is not moved.
- **HO-2 supplement.** Its 2 programs give −1.56%, with work and behaviour passing.
- **Untargeted.** `--goal size --experimental const-forms,skip-if,pack-strings` gives −4.91% on HO-1, with work +0.15%, 12/12 same and none larger. Those passes wait on F1 and F2 in game.

## Independent review

A separate reviewer agent checked this report, `xc.py`, `f3.py` and the probe READMEs.
- **Confirmed:** the HO-2, server-load and limits figures.
- **Two critical findings, both corrected above:**
  - F3 as dosed could not resolve the price already bounded by `P:call_subroutine`;
  - the T1 claim overstated what a G9 pass would recover.
- **Also corrected:**
  - the stale −3.8% balanced figure;
  - five XC defects: loops escaping the gate, unchecked transformed equivalence, no sizing, D.Va, the variable limits;
  - the P:value pass rule;
  - the 1,001 wording;
  - the refit figure.
- **Sitting risks** (F4i under Skirmish, rows read at hero select, refused imports blocking F1 and F4, inconsistent import instructions) are handled in `bench/ingame/SHEET.md`.
