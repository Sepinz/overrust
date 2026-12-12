# M1 qualification and the T1 judgment on HO-1: analysis plan

Registered 2026-12-12, before the M1 build was named and before anything was run with it. The
text below is not edited after the first run. Later changes go under "Deviations", each with
its reason.

## Builds

- **Baseline:** OverRust rc.4 (`overrust-rc4.exe`, sha `27112256…cf34c5f`), unchanged.
- **M1:** the `phase3/main` commit that Session 1 names as M1 integrated.
  - Built with the **release** profile from a detached worktree of that commit
    (`C:/Projects/OverRust-simjson`, target dir `bench-tools/target-simjson`).
  - Copied to `C:/OverRust-durable/bench-tools/overrust-m1-<commit>.exe`.
  - Recorded by commit and sha256: the version string still reads rc.4.
- **Competitors:** the baseline's tools, unchanged (OverPy 9.7.21, WrightKit 0.50.3 with
  opy-provider 0.4.19, OSTW 3.5.0).

## Part A. T1 on HO-1 (size-study §6, as registered by Session 1)

T1 is `--goal size` (the default passes plus outline) against the default goal, on the same
build. It is met when all three of these hold on HO-1:

- **(i) Elements:** at least 3.5% fewer elements than the default.
- **(ii) Work:** simulated work at most +0.6%, and no program over +5%.
- **(iii) Behaviour:** identical in `compare` in every world, on every program.

The study's "no program larger than under the default" is also checked and reported.

### Programs

- Every HO-1 program, both strata, that is **not spent** (SPENT.md) and that the M1 build
  compiles under **both** goals (exit code 0).
- Programs that fail under one goal only are listed, by count, as failures of that goal.
- The stratum W input is the original Workshop text. Stratum O is the `.opy` main file.

### Measures, as in the size study's method (§1)

- **Elements:** `overrust stats X -q [--goal size]`, the `elements` line, from the M1 build.
  - Cross-check: `wsstats` on each compiled output. If the two disagree in direction, this
    is reported.
- **Work:** `overrust cost X -q [--goal size] --json`, M1 build. Taken as `per_second`
  `on-change-strict`, summed over the reported scenarios, with
  units = action + 0.25 × (value + condition_value). `call_subroutine` is reported
  separately.
- **Behaviour:** `overrust compare DEFAULT_OUT SIZE_OUT --seconds 20`, over all four worlds.
  - Run with rc.4's simulator, the fixed oracle of HO-1.
  - Also run with the M1 build's simulator. If the two simulators disagree, this is reported.
  - The verdict counts exit code 0 as "same". Any other result is reported with its level.

### Aggregates and decision

- **Primary, as the study computes it:**
  - (i) 1 − Σ size elements / Σ default elements, over the programs above.
  - (ii) Σ size work / Σ default work − 1, and the maximum per-program change.
- **Intervals (reported, not part of the decision):**
  - A bootstrap 95% interval for each total ratio, resampling programs (10,000 resamples,
    seed 1).
  - The same, resampling repositories.
  - The per-program geometric mean of the element ratios, with its interval.
- **Verdict.** T1 is **met** if the three conditions hold on the point estimates. If not, the
  verdict names each condition that failed.
  - HO-1 is small (about a dozen programs from 10 repositories). The intervals are given so
    that "met" or "not met" is read with that in mind.
  - The study's rule "if HO-1 comes out well below the corpus" is applied as written.
- **Reporting:** aggregates only, plus program identifiers in a figure's caption if needed.
  No program text, path or repository name.

## Part B. Independent qualification of the M1 build

Every result is reported next to rc.4's. The aim is to check Session 1's claims, not to
repeat their method.

1. **Test suite:** `cargo nextest` or `cargo test` on the commit, release profile, in the
   detached worktree. Untimed. Pass and fail counts are reported.
2. **Compile success:** 23 workloads, 65 corpus programs (black box) and HO-1. M1 against
   rc.4, every OverRust configuration (`or`, `or-size`, `or-port`, `or-opy`, `or-opy-size`).
   Any program that rc.4 compiles and M1 refuses (or the reverse) is listed by id and
   diagnostic code.
3. **Behaviour against rc.4:** `compare RC4_OUT M1_OUT` per program and configuration, with
   rc.4's simulator.
   - The default goal should be unchanged in behaviour.
   - Outputs that are byte-identical to rc.4's are counted.
   - Outputs that differ but are "same" in behaviour are counted.
   - Any "differs" is investigated with a fresh hand-written reproduction. A corpus or HO-1
     program is never opened.
4. **Size and work:** elements (`wsstats`, the baseline's counter) and work, M1 against rc.4
   and against each competitor's headline configuration, using the baseline's tables and
   method. Session 1's figures are checked:
   - corpus globals 2,418 → 2,391;
   - `--goal size` −3.00% elements and +0.32% work on the corpus.
5. **Timed (quiet window, Session 1's builds paused):** cold compile time and peak memory.
   M1, rc.4 and the competitors' headline configurations, with the baseline's method (pinned,
   interleaved, warm-ups), on the workloads and the corpus. The LSP latency is not re-run,
   because pass S6 already measured it.
6. **HO-1, remaining set:** PREREG's configurations, with M1 added. Its results are reported
   next to rc.4's on the same programs.
7. **In-game impact:** compile every `verify/*.ovr` and `verify/*.opy` with rc.4 and with M1,
   and list the pastes whose output changed. This updates sitting items 5–6 (re-pastes).

## Independence

- HO-1 results go to Session 1 as aggregates and diagnostic-code counts only.
- Any program behind a fix goes to SPENT.md first.
- The findings and this plan's execution are reviewed by an independent reviewer before they
  are reported.

## Deviations



1. 2026-12-12, before any M1 run, from Session 1's clarification of the registered text
   (size-study §6):
   - T1 also fails if any single program is larger under `--goal size` than under the
     default. This is added to the verdict as condition (iv).
   - The "well below the corpus" rule applies to T2, not T1, so it is not applied to T1.
   - **Untargeted extra figure:** `--goal size --experimental const-forms,skip-if,pack-strings`
     on HO-1, reported for context only.
   - **Registration fact:** T1 was registered before the two-level call cap was added in review.
     - Corpus figure under the registered T1: 3.9%, then 3.67% with the soundness guards.
     - With the cap: 3.00%.
     - The build is judged as it is, against 3.5%.
   - **M1 commit:** d6e1813, whose code is the same as 052224c.
