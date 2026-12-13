# M1 (phase3/main d6e1813) qualification against rc.4 and the competitors

This qualification was done independently by the bench session, following `bench/p3/m1/PLAN.md`. The plan was
registered before the build was named, and deviation 1 was recorded before any M1 run. An
independent reviewer recomputed every figure; their corrections are applied (see the end).

**Build.**
- d6e1813 (code = 052224c), release profile, from a detached worktree.
- `overrust-m1-d6e1813.exe`, sha256 `df45866c03804dc353e2110438265e886dfb75866528381623bac774734a6b58`.
- `--version` still says 1.0.0-rc.4.

**Baseline.** rc.4, sha `27112256…cf34c5f`. The competitors are the baseline's builds, unchanged.

**Evidence** (outside Git):
- `evidence/phase3-bench/pass-m1-d6e1813/` (untimed);
- `pass-m1-d6e1813-time/` (timed);
- `m1-d6e1813-recheck.json`, plus its row files `-globals.jsonl` and `-corpus-work.jsonl` (recomputations);
- `phase3-heldout*/t1-m1-d6e1813*/` (T1).

Scripts are in `bench/p3/m1/`: `qualify.py`, `t1.py`, `timed.py`, `recheck.py`.

**Element measures.** Two different counters appear below, and they are not interchangeable:
- **"stats"** is `overrust stats FILE`. On a source file this is the compiler's own count, the measure T1 is registered on. On a `.ow` file it compiles the text again through rc.4's optimiser and drops the variable declarations.
- **"as written"** is `bench/wsstats.py` on the output text, the baseline's counter.

The first draft of this report used "stats" on outputs. It now gives the as-written figures for outputs.

## 1. Correctness and compatibility (untimed)

**Tests.** `cargo nextest run --release --workspace` on d6e1813: 1,573 run, 1,573 pass, 5 skipped.
- The 5 skipped tests are `#[ignore]` measurement harnesses, listed in `m1-d6e1813-tests-ignored.txt`: `load_series`, `sim_bench`, `analysis_cost`, `join_tick_impact`, `onchange_impact`.
- Session 1 reports 1,583 with doctests, plus clean clippy and wasm runs.

**Compile success.** No program changes status in either direction:
- 23 workloads × 7 OverRust configurations (`or`, `or-size`, `or-port`, `or-opy`, `or-opy-size`, and the two no-opt configurations);
- 65 corpus programs × 3 configurations.

**Outputs against rc.4, behaviour by `compare` with rc.4's simulator (4 worlds, 20 s):**

| Set / configuration | Identical | Differ, "same" | Differ, "differs" | Elements as written, rc.4 → M1 |
|---|---|---|---|---|
| Workloads, `or`, `or-port`, `or-opy`, no-opt | 23/23 each | 0 | 0 | unchanged |
| Workloads, `or-size` | 15 | 8 | 0 | 37,249 → 24,042 (−35.5%) |
| Workloads, `or-opy-size` | 15 | 8 | 0 | 37,254 → 22,389 (−39.9%) |
| Corpus, `or-opy` (48 compile) | 18 | 30 | 0 | 526,157 → 526,140 (−17; 46 programs, 2 not parsed by wsstats) |
| Corpus, `or-opy-size` | 10 | 38 | 0 | 525,997 → 509,903 (−3.06% against rc.4's size goal) |

Notes on the table:
- **Workload size figures.** The workloads are synthetic and highly repetitive, so their size figures are not representative. rc.4's size goal saved nothing on them.
- **Declared globals, corpus `or-opy`:** 2,424 → 2,397, which is −27 (rows in `m1-d6e1813-globals.jsonl`). Session 1 reports the same delta from a total of 2,418; the absolute count differs by 6, which is a counting difference.
- **Corpus, "stats" measure** (Session 1's): `--goal size` against the default is −3.00% in Session 1's figure and −2.98% here against rc.4's size goal.

**Corpus work, `--goal size` against M1's default** (`m1-d6e1813-corpus-work.jsonl`; PLAN step 4):
- 48 programs. Work units as registered (on-change-strict; action + 0.25 × (value + condition_value); summed over scenarios, with the scenario sets checked to match).
- Total **+0.395%**, largest program **+4.64%**. This matches Session 1's current figure (+0.395% at cap 2). Their earlier +0.32% claim is superseded. *Corrected below: +0.430% without the two clipped programs.*
- **Calls:** `Call Subroutine` actions per second, summed, go from 52,745 to 74,326 (+41%). *Not reliable: two clipped programs carry most of these calls; on the other 46, 5,584 → 26,380 (about 4.7×). See the clipping check below.*
- The registered work units count a call as one action. The load harness has measured that price as indistinguishable from 0 (`P:call_subroutine`, +0.5 [−0.3, +1.2] at 640 a tick), but it is not modelled separately.
- **Clipping check (added 2026-12-13, fidelity gap 7).** With the clip-report build (`overrust cost --json`, top-level `clipped`), two of the 48 programs, `c5c6d6f73` and `c222cc23a`, are clipped in both forms. Their work figures are therefore lower bounds, not measurements. Without them (46 programs): total **+0.430%** (with them +0.395%); largest program still **+4.64%**; calls 5,584 → 26,380. The two clipped programs carried 47,161 of the 52,745 default calls, so the "+41%" call figure is dominated by clipped programs and is not a reliable measure. The sign and size of the work conclusion do not change. HO-1 (T1, section 2): all 21 programs scanned, none clipped.
- **Simulator-version caveat (added 2026-12-13).** Two things depend on the simulator version. Where a program is clipped moves with it: for `c5c6d6f73` the full scenario clips at tick 85 under phase3/main e75e5e6 and at tick 476 under phase3/sim-evidence. Default compiled output can also change with it, because the default goal's hoisting prices moves from a simulator profile (ARCHITECTURE D21). Figures for clipped programs, and outputs of programs that profile, are therefore comparable only between runs that name the same compiler and simulator build.

**`verify/` pastes.** 14 of 28 outputs changed.
- 13 are "same".
- `verify.ovr` differs in `compare` in one place: the element count it prints about itself, `element_count!()`, a "stats" count of the source. That count goes from 2713 to 2702 because 3 hoist globals are gone.
- "stats" on the two outputs gives 2683 for both, because it recompiles the text and drops declarations. That is why the two figures do not reconcile.
- In game, the Workshop editor should show 2702 on re-paste.
- promo-o6 and promo-o9 changed and are now on Session 1's re-paste list.

## 2. T1 on HO-1 (registered; PLAN part A and deviation 1)

**Sample.**
- 21 programs are not spent. 9 fail under both goals:
  - all 6 in stratum O;
  - 3 in stratum W.

  rc.4, OverPy and WrightKit fail the same programs in the PREREG run, so this is a property of the set, not of M1.
- That leaves 12 programs, all stratum W, from 8 repositories. The plan expected about 10 repositories.
- One program holds 49% of the elements. Without it, the saving is 2.20%.

| Condition | Result | Bar | Holds |
|---|---|---|---|
| (i) elements ("stats", Σ ratio) | −2.91%. Bootstrap 95% CI 1.68–3.54% by programs, 1.59–3.48% by repositories. As written: also −2.91%. | ≥ 3.5% | **no** |
| (ii) work | Σ +0.19%; largest program +0.54% | ≤ +0.6%; ≤ +5% | yes |
| (iii) behaviour | 12/12 "same", with rc.4's simulator and with M1's | all | yes |
| (iv) no program larger | 0 | 0 | yes |

**Verdict: T1 not met**, on elements.
- The interval by programs touches the bar; the interval by repositories does not.
- T1 was registered before the two-level call cap was added. The target was not moved.
- Session 1 measured the corpus with a cap of 3 at −3.62% against −3.00% at cap 2. So an in-game G9 pass is unlikely to lift HO-1 past 3.5%.

**Calls under the size goal:** 17.8 → 670.8 a second, summed over scenarios.

**Supplements** (not part of the verdict):
- **HO-2:** 2 programs, −1.56%, with work, behaviour and size passing.
- **Untargeted:** `--goal size --experimental const-forms,skip-if,pack-strings` on HO-1 gives −4.91% (CI 3.15–5.89%), work +0.15%, 12/12 "same", none larger.

## 3. Compile time and memory (timed)

**Method.** The baseline's harness, reduced:
- P-cores pinned, every cell once per round, shuffled per round, output hash checked on every run.
- Workloads: 2 warm-up and 7 timed rounds. Corpus: 1 warm-up and 5 timed rounds. One pass each.
- The baseline ran 20–30 rounds in two passes, with BCa intervals and Holm-corrected tests. This pass reports the geometric mean of per-program paired ratios (median over rounds of the per-round ratio), with a bootstrap 95% interval over programs.
- 2,664 timed runs, with 0 exit-code or hash failures.
- Session 1's builds were paused throughout. The busy maximum over the timed rounds was 6.3%; 17.7% was in a warm-up round. Busy is sampled only in the second before each round.

| Comparison | n | Geomean ratio (95% CI) | Total time |
|---|---|---|---|
| Corpus, default: M1 / rc.4 | 44 | **0.753 (0.686–0.823)** | 3.17 s → 2.13 s |
| Workloads `or`: M1 / rc.4 | 23 | 0.987 (0.971–0.999) | 384 → 378 ms |
| Workloads `or-opy`: M1 / rc.4 | 23 | 0.983 (0.966–0.995) | 402 → 394 ms |
| Corpus, size: M1 / rc.4 | 44 | **1.606 (1.398–1.857)** | 1.50 s → 3.21 s |
| Corpus, M1 size / M1 default | 44 | 1.266 (1.124–1.431) | 2.13 s → 3.21 s |
| Corpus, rc.4 size / rc.4 default | 44 | 0.595 (0.517–0.687) | 3.17 s → 1.50 s |
| Workloads `or-size`: M1 / rc.4 | 23 | 1.052 (0.987–1.151) | 382 → 434 ms (`rules1000` 32 → 73 ms) |

**The default speed-up is broad.**
- 25 of 44 programs are below 0.95×, and none is above 1.05× (per-round paired ratios).
- Every program that took rc.4 more than 49 ms got faster. The small programs, dominated by start-up, stayed at about 1.0×.
- Without the five largest savers, the total ratio is still 0.73.
- This confirms Session 1's compile-time scaling claim (P3) on black-box programs.

**The size-goal slowdown, decomposed.** M1's size goal takes 1.72 s more than rc.4's on the corpus.
- rc.4's size goal skipped passes the default runs, and was 0.60× its default.
- M1's size goal runs the default passes plus outlining.
- About 1.08 s is the size goal over M1's own default (1.27× by geomean, 1.51× in total), which bounds the cost of outlining.
- About 0.64 s comes from the size goal now running the default passes.
- The slowest program is 259 ms. No profiling was done, so this split is by goal, not by pass.

**Memory, workloads** (3 rounds, no warm-up):

| Configuration | Peak commit (the baseline's headline): median ratio, largest | Peak working set: median, largest |
|---|---|---|
| `or` | 1.003, +2.8% (rules10); max 9.7 MiB | 1.000, +0.8% |
| `or-size` | 1.007, **+10.3%** (rules300); max 9.9 MiB | 1.005, +2.9% |
| `or-opy` | 0.996, +3.9% (rules1000); max 16.8 MiB | 0.996, +5.9%; max 21.6 MiB |

**Memory, corpus** (44 programs; 3 rounds, no warm-up; measured in a separate quiet window; 0 exit-code or hash failures):

| Configuration | Peak commit: median ratio M1/rc.4 (range); largest program | Peak working set |
|---|---|---|
| `or-opy` | 0.999 (0.20–1.05); largest 49.1 MiB → 29.8 MiB | 1.000 (0.31–1.02); 49.0 → 28.6 MiB |
| `or-opy-size` | 1.001 (0.94–1.04); 30.1 → 30.1 MiB | 1.003 (0.99–1.05); 28.6 → 28.7 MiB |

Typical memory is unchanged. The default goal's largest program needs 40% less, and no program needs more than 5% more.

## 4. Competitors

The anchors were timed in the same rounds. Their ratios move because OverRust got faster, not because the competitors changed.

| Anchor / OverRust `or-opy` | n | Against rc.4 | Against M1 | Baseline |
|---|---|---|---|---|
| OverPy, corpus | 42 | 6.16× (5.49–6.92) | 7.95× (7.34–8.59) | 6.2× |
| WrightKit `wk-nc`, corpus | 14 | 2.35× (2.00–2.67) | 2.68× (2.57–2.79) | 2.34× |
| OverPy, workloads | 23 | 7.14× | 7.24× | — |
| WrightKit, workloads | 23 | 2.58× | 2.62× | — |
| OSTW, workloads | 23 | 17.1× | 17.4× | — |

**Selection.** The corpus anchors exclude the 4 programs with empty output (timed.py:54). OverPy is faster on exactly those programs (baseline §2), so n is 42 against the baseline's 46, and this favours OverRust. The OverPy figure should be read with that in mind.

For the default goal, size and behaviour comparisons against competitors are unchanged: no workload output changed, and the corpus outputs changed by −17 elements as written.

### Size against the competitors (as written; `m1-d6e1813-size-table.json`)

The competitors' outputs come from pass A, which uses the same tool builds. Ratios are the competitor's elements over M1's, on the programs that both compiled; a ratio above 1 means M1 is smaller.

| Corpus, M1 `--goal size` against | n | Total ratio | Geomean | Programs where M1 is smaller / larger |
|---|---|---|---|---|
| OverPy size mode (`opy-size`) | 40 | **0.993** | 0.982 | 14 / 24 |
| OverPy size mode, strict (no coercion rewrites) | 40 | **0.994** | 0.983 | 14 / 24 |
| WrightKit size (`wk-size`) | 10 | 1.090 | 0.982 | 5 / 3 |
| rc.4 `--goal size` | 40 | 1.032 | 1.033 | 36 / 0 |
| OverPy default (`opy`) | 40 | 1.045 | 1.042 | 33 / 5 |

| Corpus, M1 default against | n | Total ratio | Geomean | Programs where M1 is smaller / larger |
|---|---|---|---|---|
| OverPy default | 40 | 1.012 | 1.009 | 24 / 13 |
| WrightKit `wk-nc` | 10 | 1.097 | 1.022 | 7 / 1 |

**Reading.**
- **OverPy's size mode is still smaller than OverRust's size goal on the corpus**, by about 0.7% in total and 1.8% by geomean. It is smaller on 24 of 40 programs, even in its strict variant, which makes no type-coercion rewrites. M1 narrows the gap that rc.4 left (rc.4's size goal was about 3.9% larger in total), but does not close it.
- **WrightKit's size result rests on 10 programs.** M1 is smaller in total there but larger by geomean, so it is not a ranking.
- **Behaviour caveat.** OverPy's size mode "differs" in behaviour on part of the corpus (baseline §5). The ranking above is code size only.
- **Hand-written workloads.** M1's size goal is 1.53× smaller in total than OverPy's size mode, but larger by geomean (0.96). It is larger on 13 of 23 workloads. The total is driven by the repetitive scale workloads, so it is not quoted as a result.

## 5. Findings

1. **No behaviour difference was found in any changed output** (84 compiler outputs, all "same"). The `verify/` pastes have one expected difference: `verify.ovr`'s printed self-count. The usual limits of `compare` apply.
2. **Default compile time on the corpus improved by about a quarter** by geomean (a third in total). The improvement is broad and confirmed.
3. **`--goal size` compiles 1.6× slower than rc.4's size goal** on the corpus, and 1.27× slower than M1's own default. It costs about what rc.4's default did. Worth a release-notes line.
4. **T1 is not met on HO-1** (−2.91%). It agrees with the corpus figure (−3.00%) at the two-level cap.
5. **OverPy's size mode is still the smallest on the corpus**: 0.7% smaller in total than M1's size goal, and smaller on 24 of 40 programs. M1 narrowed the gap from about 3.9%.
6. **Calls are not priced.** The size goal raises `Call Subroutine` counts by 41% on the corpus and about 38× on HO-1. The registered work units count them as ordinary actions. The existing in-game bound says that is acceptable, but nothing models it.

## 6. Not done

- **HO-1 under the PREREG competitor configurations with M1** (plan step 6). Covered for OverRust by T1; the competitor configurations do not depend on M1.
- Work comparisons against the competitors' outputs (the size table above covers elements only).
- **In-game confirmation** of the changed pastes (the sitting's R1).

## Independent review

A reviewer recomputed every number from the raw evidence. Test counts, compile status, identity counts, timing, memory and T1 all reproduced, and the T1 computation matches the registered definition.

**Corrections applied:**
- the competitor ratios were not "essentially the baseline's", and the anchor selection was undisclosed;
- "the baseline's method" was an overclaim;
- the size-goal slowdown was attributed to outlining without decomposition;
- registered measures were missing: corpus work, calls, the untargeted figure, HO-2, corpus memory;
- the T1 sample was not described;
- the memory metric was working set, not the baseline's peak commit;
- "no behaviour difference anywhere" contradicted the `verify.ovr` row;
- the globals figure had no raw rows.

**Found during the corrections:** "stats" on `.ow` outputs is not the as-written count. As-written figures replace it above. The T1 figure was unaffected: it is registered on "stats" of the source, and as-written agrees.
