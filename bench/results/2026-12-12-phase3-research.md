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

Seventeen gaps are open (review table). Most are low value for optimisation. Ranked by the size of the optimisation they hold back:

| Rank | Gap | Holds back | Size | Probe |
|---|---|---|---|---|
| 1 | No load model. The work model fails chi-square (300/5 in the best refit). Indexed row reads cost about 7× a flat read, and the simulator does not know it. | Every pass judged by load:<br>- no-churn<br>- O8<br>- const-tables<br>- packed-structs<br>- pack-strings<br>- the `balanced` outline rate (`Call Subroutine` is guessed at 0.25) | `balanced` outline is about −3.8% elements under the default goal (size study), plus every runtime claim | F3 (`load/F3-*.ow`). Not a model: one price, measured directly. |
| 2 | Bool/Null in Number parameters. There is no `to_num`. `compare` treats Null as 0 but False ≠ 0. | const-forms, with per-callee exclusions | about −2.0% elements (T2) | F1, F4 (`facts/`) |
| 3 | Outline call semantics G1–G10. Only two levels have been measured (A10). | The depth cap, waiting callees, the G1 split, G3 sharing | Depth cap: 3,908 elements, 0.67%. With it, T1's in-sample −3.00% becomes −3.67%, above the 3.5% bar. | `outline/outline.ow` |
| 4 | The `==` band: the game's lies in [1.0e-5, 1e-4); the simulator uses 1/65536 absolute. | f32-fold; the comparison forms of const-forms | −0.38% | Not prepared (X9 refinement, `1+k·1e-5`). Proposed for the sitting after this one. |
| 5 | Entity re-evaluation per viewer (A25 has no row). | O8; the destroy-then-create rewrite | small | Not prepared. It needs two teams. |
| 6 | String Split on letters (F2). | pack-strings | part of T2 | F2 (`facts/`) |

**Circularity: `compare` cannot settle these alone.**
- `no-churn` and O8 use the same recording rules (A24, A25) in the optimiser and in the simulator. A `compare` "same" for those passes therefore only shows that the two agree with each other.
- Three equality notions are in use:
  - `compare`: about 4 f32 steps, with Null = 0;
  - the bench harness: 1e-5 relative, with Null, False and 0 coerced;
  - the game: an absolute band of unknown size.

  A "same" or "differs" near these edges depends on which notion is used. The competitor "differs" counts in the baseline already carry this caveat.
- **Recommendation (to Session 1, after the sitting):** add one in-game paste per pass whose `compare` evidence is circular. Do not treat a `compare` "same" as soundness evidence for those passes.

**Docs out of step with code or evidence** (handed to Session 1; I do not edit docs/):
- `simulator-fidelity.md` says "15 measured"; `fidelity.rs` registers 16.
- Its "Where it stands" section is stale on `==` and on Resurrect.
- `std-and-packages.md` labels per-player text accounting "measured (L1)". It is not measured: L1 used texts visible to nobody.
- `phase3.md` says entity caps are "unverified, 32–128". N4–N6 measured 128 each.
- The simulator's call depth is 64, but C6 ran more than 1,001 levels in game. W0653's note still calls the depth unknown.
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
1. **One price at a time, inside one paste.** F3 measures the price of `Call Subroutine` directly: N calls a tick of an 8-action body, against the same actions inline. It runs at two doses (64 and 128) to check that the price is linear, plus a 2-action body to tell a price per call from a price per action.
   - **F3-AA:** the same code on both sides, as a null control.
   - **P:value:** re-run from `verify/load/calibration` as a positive control. Its earlier result was +12.6.
   - If F3-AA's interval excludes 0, or P:value moves out of its interval, the sitting's prices are reported but not used.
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
| A creation budget within one tick | Closures on bursts (8 heavy actions in one tick closed the server) | Not prepared. It needs load-harness work and risks a closure, so it comes after F3. |

The other limits are settled well enough for design: 32,768 elements, 128 variables per scope, 1,000 array elements, 128 Custom String characters, call depth of 1,001 or more, 12 bot slots.

## 4. What the sitting unlocks, in order

1. **G10, G3/G7:** soundness of the outlining already shipped in `--goal size`. A failure here means a fix before M1 ships, not an optimisation.
2. **G9:** whether T1 can be met. If three levels pass, raise the depth cap: in sample the gain is 0.67%, enough to cross the bar.
3. **F1/F4/F2:** the T2 rewrites const-forms (about −2%) and pack-strings.
4. **E1/E2:** the pool model of the `ui` and `entity` libraries, before they are designed further.
5. **F3:** the outline rate under the default goal (`balanced`). It also tests the in-paste control design, which XC depends on.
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

## Independent review

(to be filled after review)
