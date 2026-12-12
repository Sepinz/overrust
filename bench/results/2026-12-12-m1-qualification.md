# M1 (phase3/main d6e1813) qualification against rc.4 and the competitors

The bench session did this independently, following `bench/p3/m1/PLAN.md` (registered before the
build was named; deviation 1 recorded before any M1 run).

**Build.**
- d6e1813 (code identical to 052224c), release profile, built from a detached worktree.
- `overrust-m1-d6e1813.exe`, sha256 `df45866c03804dc353e2110438265e886dfb75866528381623bac774734a6b58`.
- `--version` still reports 1.0.0-rc.4.

**Baseline.** rc.4, sha `27112256…cf34c5f`. The competitors are the baseline's tools, unchanged.

**Evidence.** Raw evidence is outside Git:
- `C:/OverRust-durable/evidence/phase3-bench/pass-m1-d6e1813/` (untimed);
- `pass-m1-d6e1813-time/` (timed);
- `phase3-heldout*/t1-m1-d6e1813*/` (T1).

## Summary

| Check | Result |
|---|---|
| Test suite (nextest, release) | 1,573 run, 1,573 pass, 5 skipped |
| Compile success vs rc.4 (23 workloads × 7 OverRust configurations; 65 corpus × 3) | No program changes status, in either direction |
| Default output vs rc.4, workloads | 23/23 byte-identical in every non-size configuration |
| Default output vs rc.4, corpus (48 that compile) | 18 identical; 30 differ, all "same behaviour" (rc.4's simulator, 4 worlds, 20 s); elements −51 in total; declared globals −27 |
| `--goal size` vs rc.4 `--goal size`, corpus | 38 differ, all "same"; elements −2.98% (−3.01% against rc.4's default). This agrees with Session 1's −3.00%. |
| **T1 on HO-1** (registered) | **Not met**: −2.91% elements (95% CI 1.68–3.54%) against the 3.5% bar. Work +0.19% (largest program +0.54%), behaviour 12/12 same in both simulators, no program larger. |
| `verify/` pastes | 14 of 28 outputs changed. 13 are "same". `verify.ovr` differs only in the element count it prints about itself (2713 → 2702), as expected. |
| Cold compile time, default, corpus | **M1 is faster**: the per-program geometric mean of time ratios is 0.75, the total 0.67 (3.17 s → 2.13 s over 44 programs); the best program runs at 0.29× |
| Cold compile time, default, workloads | Unchanged to slightly faster: geomean 0.987 (`or`) and 0.982 (`or-opy`) |
| Cold compile time, `--goal size`, corpus | **M1 is slower**: geomean 1.61×, total 2.15× (1.50 s → 3.21 s), worst program 3.9×. The slowest program takes 259 ms. |
| Cold compile time, `--goal size`, workloads | geomean 1.05×; `rules1000` 32 → 73 ms (2.3×) |
| Peak memory | Unchanged: per-workload median ratio 1.00, largest increase +5.9% (`or-opy`); maximum 21.6 MiB |
| LSP latency | Measured earlier on the P8 build (pass S6, followups §6b). Not re-run. |

**Timing method.** The baseline's method:
- P-cores pinned;
- interleaved, shuffled per round;
- workloads: 2 warm-up and 7 timed rounds;
- corpus: 1 warm-up and 5 timed rounds;
- every run's output hash checked: 0 failures in 2,664 timed runs.

Session 1's builds were paused for the whole run. Per round, the CPU's busy mean was at most 2.1% and its maximum at most 17.7%.

## Competitors

The anchors were re-timed in the same rounds. Their ratios against OverRust are essentially the
baseline's:

| Anchor | Workloads (geomean, against M1 `or-opy`) | Corpus |
|---|---|---|
| OverPy (`opy`) | 7.3× slower | 8.0× slower |
| WrightKit (`wk-nc`) | 2.6× slower | 2.7× slower (14 programs) |
| OSTW | 17.4× slower | — |

The size and behaviour comparisons against competitors are unchanged from the baseline for the default goal: no workload output changed. The corpus outputs that changed lost 51 elements in total out of about 583,000.

## Findings worth acting on

1. **`--goal size` compile time doubles.**
   - On the corpus, M1 takes 2.15× rc.4's time under `--goal size`. The worst program runs at 3.9×.
   - rc.4's size goal was faster than its default goal, because it skipped passes. M1's size goal now costs about what rc.4's default did.
   - The absolute times stay small: at most 259 ms.
   - This is outlining's cost, not a regression in the default path. It should be stated in the release notes, and watched if outlining grows to the three-level cap.
2. **Default compile time improved by a third on the corpus.** This confirms Session 1's compile-time scaling claim (P3) on independent, black-box programs.
3. **T1 is not met on HO-1**, consistent with the corpus figure under the two-level call cap.
   - The registration predates that cap. The target was not moved.
   - Lifting the cap depends on in-game G9, and recovers at most 0.67 points in sample.
4. **No behaviour difference was found anywhere.** That covers the 84 changed outputs (30 corpus default, 38 corpus size, 8 workloads `or-size`, 8 workloads `or-opy-size`) and the 14 `verify/` pastes, compared in rc.4's simulator. The usual limits of `compare` apply: equality notions, unmodelled world actions, and O8's circularity, though O8 is experimental and not in these builds' defaults.

## Not done

- **HO-1 remaining set under the PREREG configurations with M1** (plan step 6). Covered in substance by T1, which compiled every non-spent HO-1 program with M1 under both goals. The OverPy and WrightKit configurations do not depend on the M1 build.
- **In-game confirmation** of the changed pastes. These are listed for the R1 re-paste: the inventory's 13, plus promo-o6 and promo-o9.

## Independent review

(pending)
