# Phase III follow-ups to the rc.4 baseline

Date: 2026-12-12. Companion to
[2026-12-12-phase3-baseline.md](2026-12-12-phase3-baseline.md) (the "baseline", immutable).
Corrections to the baseline are in [the errata](2026-12-12-phase3-baseline-errata.md). The tools,
machine and harness are the baseline's.
- Raw evidence: `C:/OverRust-durable/evidence/phase3-bench/` (passes `S3` and `S4`,
  `selfnoise/`) and `C:/OverRust-durable/evidence/phase3-heldout/`.
- Only aggregates are committed, as in the baseline.

## 1. The behavioural discrepancy on `c4a2767c8` and the "compare blind spot" (lead 5)

**Verdict: there is no divergence and no blind spot.** The harness compared `simulate`'s
two-decimal printout as text, and one value sits on a rounding halfway point. Erratum E2 gives
the mechanism, found by Session 1 and confirmed here with its fresh reproduction.

- **Printed rounding.** OverPy's default optimiser folds `-0.15 * 7` to the literal `-1.05`.
  OverRust, and OverPy's own unoptimised build, compute it in 32-bit.
  - `simulate` prints -0.91 for one and -0.92 for the other.
  - `compare` compares final globals numerically (within about 1e-5) and reports the same,
    correctly.
- **The action check was a prefix.** `simulate` prints the first 200 or so actions, so "190
  actions match" covered 190 of about 5,210 (erratum E3).
- **Two worlds** (erratum E4). `simulate`'s default world is skirmish with no deaths, which
  `compare` never runs.
- **Reference self-noise** (`bench/p3/selfnoise.py`, on pass A's verified outputs). The same
  checks were run between each compiler's own variants:

  | pair | programs | text identical | `compare` same | `compare` differs | of which not comparable | global differs only in `simulate`'s printout |
  |---|---|---|---|---|---|---|
  | OverRust default ~ noopt | 45 | 8 | 37 | 0 | 0 | 0 |
  | OverRust default ~ size | 48 | 33 | 15 | 0 | 0 | 0 |
  | OverPy default ~ noopt | 48 | 0 | 38 | 10 | 6 (5 over the element limit, 1 removed placeholder) | 4 |
  | OverPy default ~ size | 48 | 0 | 25 | 23 | 1 | 4 |
  | OverPy default ~ size + strict | 48 | 0 | 25 | 23 | 1 | 4 |

  The OverRust rows cover 45 and 48 corpus programs: OverRust's noopt build was verified on 45.
  These are not the same subset as the OverPy rows.

  - **Numeric re-check.** Every global that differed only in `simulate`'s printout was checked.
    - In `selfnoise.jsonl`'s `globals_differ_up_to_coercion` field, no such global still
      differs after the game's Null/False/0 coercion, except `lobbyData` on `c4a2767c8`.
    - That one is within one printed unit (`selfnoise/simonly-numeric.json`).
    - None is a real divergence in the deathless world.
    - In `simonly-numeric.json`, "larger" means more than one printed unit apart before
      coercion. It covers the self-noise pairs and pass A's records, so 8 entries appear twice.
      See the README beside it.
  - **OverPy's two paths disagree on 4 programs.** OverPy's default and unoptimised outputs
    differ in `compare` at tick 0: HUD text in 3, a Bool argument in 1. OverRust's output agrees
    with OverPy's default in `compare` on all four. Whether OverPy's optimiser or its
    unoptimised path is wrong there, or the simulator models something unfaithfully, is not
    settled.
  - **OverPy's size mode changes `compare`'s verdict on 23 of 48 programs, and strict mode
    does too.** In pass A's records against OverPy's default, both size modes "differ" on 9
    programs, and on 3 more the coercion was not judged. Either OverPy's size optimisations
    change observable behaviour, or `compare` gives false positives on them. That cannot be
    settled without the game.
    - If it is the first, the baseline's "OverPy's size mode is smaller" (§3) compares output
      that is not equivalent, and strict mode does not prevent it (erratum E6).
    - If it is the second, every `compare` "differs" verdict against a competitor is weaker
      than the baseline presents it.
    - The baseline review's argument that "strict mode is as small", so the semantics caveat was
      unsupported, does not hold either way.
  - **OverRust's own variants never disagree with each other** on the corpus. This is a
    self-consistency result on OverRust's simulator, not a proof of correctness.
- **Harness changes.**
  - [simjson.py](../p3/simjson.py) reads `overrust simulate --json` (schema 1, phase3/main
    3bee01c, built locally as `overrust-simjson-3bee01c.exe`, sha256 b0debdfd…c393a) and
    compares globals numerically: relative tolerance 1e-5, then the game's Null/False/0
    coercion. That build judges behaviour only; all timing still uses the published rc.4.
  - [regress/test_fold.py](../p3/regress/test_fold.py) is the regression case. It checks that
    `fold.opy` still differs in the printout, that the numeric comparison reports no
    difference, and that a one-printed-unit difference is still caught.
  - **Full-precision re-check** (`selfnoise/simonly-json.jsonl`): all 24 pairs whose globals
    differed only in `simulate`'s printout were re-run with `--json`.
    - **24 pairs, all distinct:** 3 on `c4a2767c8` and 21 on other programs. All 24 ran with
      exit code 0, and none was skipped.
    - The 3 on `c4a2767c8` are OverPy's unoptimised build, OverRust's default build and
      OverRust's size build, each against OverPy's default. Each is within 32-bit rounding. The difference is about
      1.2e-7, two units in the last place.
    - The other 21 pairs are equal after coercion (False against 0).
    - No pair differs. This confirms errata E2 and E4 with full-precision values instead of
      printed ones.

## 2. E0944 on `cbd4e009b` (lead 6)

E0944 is a correct, documented refusal; details and a fresh reproduction are in
[bench/p3/followups/e0944.md](../p3/followups/e0944.md).
- OverPy compiles `Gamemode.__removed_from_ow2__` to `Game Mode(  removed from ow2  )`, which is
  not a Workshop value.
- WrightKit refuses it, and OverRust refuses it with E0944.
- One cosmetic nit remains. For `Button.__removed_from_ow2__`, which OverPy itself rejects,
  OverRust says "removed from the game" where "unknown member" would be accurate.

## 3. OSTW port with a shared loop counter (pass S4)

The baseline's `.del` workloads declared a loop counter per loop, while the OverPy and OverRust
versions share one global `i`. A new configuration, `ostw-sharedi`, generated from the same
`.del` files, adds `globalvar define i;` and writes `for (i = ...)`.

| workload | OverRust `or` | OverPy | OSTW (per-loop counters) | OSTW (shared counter) | OSTW globals: per-loop → shared |
|---|---|---|---|---|---|
| rules10 | 290 | 290 | 315 | 315 | 7 → 6 |
| rules100 | 2,510 | 2,504 | 2,724 | 2,724 | 22 → 6 |
| rules1000 | 24,710 | 24,638 | 26,808 | 26,808 | 172 → 6 |
| koth | 776 | 785 | 821 | 821 | – |

- **The variable-limit result was purely the port.** With a shared counter OSTW's `rules1000`
  uses 6 globals, and its output now passes the behaviour check ("same"). Before, it could not
  be run, because 172 globals exceed the game's 128. In-game question (b) of the baseline is
  withdrawn (erratum E5).
- **The size gap is not the loop-counter choice.** Element counts are identical with either
  port. OSTW's output is 8.1–8.6% larger than OverRust's from `rules10` up, and 5.8% larger on
  `koth`.
  - S4 rules out only the counter. The rest of each port is still the benchmark author's own
    OSTW.
  - The `rules*` workloads are one template at different sizes, so they count as one
    observation, not three.
  - Across all 23 hand-written workloads, OSTW's output is *smaller* than OverRust's on 5 (c01,
    c03, c04, c06, p04).
- Every other hand-written workload gives the same element counts and the same behaviour
  levels under both ports.

## 4. Competitor memory on corpus programs (pass S3)

Three rounds per cell, with every run's output hash checked. All 765 runs in the pass succeeded
with the verified hash; 489 of them are corpus cells, and the rest are hand-written workloads. Figures are per-program medians, in MiB.

| configuration | programs | peak commit (job), median [min–max] | peak working set, median [min–max] |
|---|---|---|---|
| OverRust `or-opy` | 48 | 9.6 [3.0–44.3] | 16.7 [12.8–45.2] |
| OverPy `opy` | 48 | 170.7 [90.0–419.4] | 129.3 [70.5–383.7] |
| OverPy `opy-size` | 48 | 171.9 [90.3–422.4] | 131.3 [70.5–386.9] |
| WrightKit `wk-nc` | 19 | 75.9 [50.0–182.5] | 28.7 [25.2–67.9] |

- **Paired ratios, competitor / OverRust, geometric mean (range):**
  - OverPy, 46 shared programs: 18.0× (3.0–32.3) by peak commit and 7.3× (2.5–12.2) by working
    set. OverRust is lower on all 46.
  - WrightKit, 18 shared programs: 16.0× (8.9–23.5) by peak commit and 2.2× (1.9–2.8) by
    working set. OverRust is lower on all 18.
- **Caveats.**
  - Peak commit covers the whole job, so WrightKit's figure includes its provider process.
  - WrightKit's working-set figure is its main process only, as in the baseline. That
    favours WrightKit on that metric.
- **How this compares with the baseline.**
  - Medians are in the baseline's generated-workload range (11–38× by commit, 2–5.5× by working
    set). The corpus spread is wider: its smallest ratio is 3.0×.
  - The working-set gap to WrightKit stays around 2×.
  - Much of the gap is fixed start-up cost (Node.js, WrightKit's provider), not memory that
    grows with program size.

## 5. Held-out corpus HO-1

**Design.** The selection rule was pre-registered in [PREREG.md](../p3/heldout/PREREG.md)
(commit 04b5642) before anything was fetched. Three deviations are recorded in it:

1. P2's verdict comes from `compare` (recorded before any fetch). As implemented, `run_ho.py`
   kept the baseline's level logic, which also needs `simulate` to agree. No result fell into
   the "differs only in `simulate`'s world" level, so no verdict changes.
2. A checkout fallback for paths Windows cannot create (recorded before the selection that was
   used).
3. Recorded after the fact, on the independent review's finding:
   - The fallback was rewritten twice more, and the selection ran five times.
   - One run started seconds before its code was committed.
   - The final fallback silently skips files whose path is invalid on Windows. The selection
     log does not record which repositories used it.

   All five runs read the same rule and differ only in how files reach the disk. The third
   item could still have excluded a candidate file.

[FROZEN.md](../p3/heldout/FROZEN.md) (dddf8af) fixed the manifest hash before the first
compile. Sources and outputs stay outside Git; only aggregates are reported, and HO-1 program
ids are hashes. No HO-1 program has been used to change OverRust, so the evaluation set is
intact. [SPENT.md](../p3/heldout/SPENT.md) lists none.

**Spent set at risk.** This document names two findings that could lead to an OverRust change:
- `McCree` (`ha166f1fd`);
- `Nearest` (`h4e91a8a1`, `h5eeff69a`, `h74cb1855`).

If either leads to a change in OverRust, those programs must be added to SPENT.md first and
reported apart from the rest. The figures here can be reproduced with
[analyse_ho.py](../p3/heldout/analyse_ho.py).

**Pool.** 1,739 candidate repositories; 157 eligible. Most were dropped for having no licence
(1,223) or no candidate files (311); 35 were dropped as development material, and 13 because a
compared tool or OverRust owns them. The result is 21 programs:

- **Stratum O:** 6 OverPy programs, all from one repository.
- **Stratum W:** 15 Workshop-text programs from 10 repositories.

The licensed OverPy pool outside the development corpus is essentially used up. That is a
finding in itself: the in-sample corpus already holds most public OverPy code.

### Stratum O: uninformative

All three tools reject all 6 programs, OverPy 9.7.21 included:

| tool | failures |
|---|---|
| OverPy | 3 unknown function name, 2 "Expected", 1 unknown token |
| OverRust (`or-opy`) | 6 E0901, a parse error at the top level |
| WrightKit (`wk-nc`) | 5 parse errors, 1 lex error |

Two explanations fit, and neither is confirmed, since the sources were not read: an older
OverPy dialect, or files the main-file rule picked that are really fragments. The stratum separates no
tool from another, and no P2 or P3 figures exist for it.

### Stratum W: Workshop text, against the original as ground truth

**P1: compile success** (Wilson 95% intervals):

| configuration | success | interval | failures |
|---|---|---|---|
| OverRust (`or-ws`) | 12/15 | 0.55–0.93 | 3 × E0700 |
| OverPy decompile → compile (`opy-rt`) | 12/15 | 0.55–0.93 | 3, each a different error |
| WrightKit (`wk-ws`) | 5/15 | 0.15–0.58 | 4 parse errors, 2 unknown values, 2 unsupported constructs, 2 unknown localised strings (classes from its diagnostics on stdout; its exit records carry no message) |

- **Paired tests** (exact McNemar, Holm-corrected over 2 comparisons):
  - OverRust against WrightKit: OverRust-only 7, WrightKit-only 0, Holm p = 0.031.
  - OverRust against OverPy round trip: 1 each way, p = 1.
- **OverRust's three failures** are not all OverRust's fault:
  - **Two are rejected by every tool** (`h1bca5729`, `h86809d04`).
    - OverRust reports E0700, its general "cannot read this" code, which `McCree` also
      produced.
    - OverPy fails while decompiling, with "Unrecognized var type" and "No match found for
      keyword".
    - WrightKit reports parse errors.
    - These may be invalid text, or legacy names none of the tools know. The failed simulator
      control is not independent evidence, because it uses OverRust's parser.
  - **One is a real OverRust gap** (`ha166f1fd`): the program names the hero `McCree`.
    OverRust's catalogue knows only the current name, Cassidy, and rejects the old one with
    E0700. OverPy's round trip accepts it. Whether today's game still accepts `McCree` in pasted
    text is an open in-game question. If it does, OverRust should accept it as an alias. This is
    reported as a held-out finding and not fixed here.
- **WrightKit writes `To Nearest` as `Nearest`** (in `Round To Integer`). Its output on 3
  programs therefore fails OverRust's parser, so those programs count as "not run" for
  behaviour. A fresh three-line reproduction confirms it (black box). Whether the game accepts
  `Nearest` is an open in-game question. Until then, this is either a WrightKit output bug or a
  gap in OverRust's parser.

**P2: behaviour** against the original (`compare`, 20 s, four scenarios). Controls are usable
on 12 of 15 programs.

| configuration | same | same up to coercion / Null-as-White | differs | not run |
|---|---|---|---|---|
| OverRust | 12 | 0 | 0 | 0 (3 failed to compile) |
| OverPy round trip | 8 | 2 | 1 | 1 (control unusable) |
| WrightKit | 2 | 0 | 0 | 3 (output not parsed by OverRust) |

- **This check is partly circular in OverRust's favour.**
  - A program counts only if its control (`compare REF REF`) runs, which needs OverRust's
    parser to read the original. So the 12 usable programs are exactly the 12 OverRust
    compiles.
  - The OverPy round trip loses `ha166f1fd` to "not run" for that reason alone.
  - OverRust's output and the reference pass through the same front end. If OverRust misread the
    original, the check would not see it for OverRust, but would report "differs" for a
    competitor.
  - "12 of 12 same" therefore tests OverRust's optimiser and printer. It does not test how
    faithfully OverRust reads Workshop text.
- **The OverPy round trip differs on `h24930ada`** (one effect). This could be OverPy's
  decompiler or compiler, or a gap in how OverRust's parser or simulator models the construct
  involved. It is not attributed.

**P3: output elements** (wsstats):

- **All configurations succeed on only 5 programs.** On that set, the ratio to the original's
  elements, as a geometric mean with a bootstrap 95% interval:
  - OverRust: 0.959 (0.883–1.025);
  - OverPy round trip: 0.969 (0.888–1.034);
  - WrightKit: 1.012 (1.000–1.037).
  - Weighting the 3 repositories equally: OverRust 0.949 (0.824–1.062), OverPy round trip 0.954
    (0.824–1.062), WrightKit 1.020 (1.000–1.062).
  - With n = 5, these intervals overlap and nothing is concluded.
- **Not pre-registered: OverRust and OverPy alone** (11 programs from 7 repositories):
  - Each tool's output against the original: OverRust 0.977 (0.937–1.008), OverPy 0.961
    (0.912–1.004).
  - OverRust's output against OverPy's: 1.016 (0.989–1.064) weighting programs equally, 1.035
    (0.995–1.106) weighting repositories equally.
  - OverRust is smaller on 6, equal on 3 and larger on 2. The two larger ones:
    - `h8f51a4a9`, 1.254: OverPy's output is smaller there but behaves only "the same up to
      coercion".
    - `h24930ada`, 1.031: OverPy's output "differs".
  - Excluding the programs where OverPy's output does not behave exactly the same gives 0.990.
    That drops both of OverRust's largest ratios, so it is not evidence for OverRust.
  - This is post hoc, and is reported because the pre-registered set is too small.
- **Consistent with the baseline.**
  - In sample, OverRust's default output was 0.991 of OverPy's default (baseline §3, 40
    programs).
  - On held-out Workshop text, OverRust's output is 1.016 of the round trip's
    (0.989–1.064).
  - Neither set shows a size advantage for either tool.
  - The inputs differ: hand-written Workshop text against OverPy source, so this is a check of
    direction, not a replication.

**S1: cold compile time.**

- **Setup.** Pinned to the P-cores, 2 warm-up and 7 measured rounds, interleaved, seed
  20261212. Session 1's builds were paused; CPU load was 2% at the start, and sampled
  background busy-ness never exceeded 4.6%. The run took 11:50:30–11:51:59. Every compile
  exited 0. Every checked output hash matched its verify run; OverPy's 84 measured decompile
  runs have no verify hash and were not checked.
- **Results.** Ratio of medians, geometric mean, with a bootstrap 95% interval:
  - OverRust against WrightKit (`wk-ws`, 5 programs): 0.419 (0.406–0.440). OverRust is faster
    on 5 of 5.
  - OverRust against OverPy compiling its own decompiled source (11 programs): 0.149
    (0.132–0.177). OverRust is faster on 11 of 11.
  - OverRust against the whole OverPy round trip, decompile plus compile: 0.066 (0.060–0.075).
- **Medians:** OverRust 16.9 ms, WrightKit 40.2 ms, OverPy compile 132.2 ms, OverPy
  decompile 155.8 ms.
- **Caveats.**
  - OverPy has no direct Workshop-text compiler, so the round trip is not the same job. The
    compile-only ratio is the fairer one.
  - Both OverPy figures include Node.js start-up, as in the baseline.
  - These are the same orders of magnitude as the baseline's in-sample cold-compile results, so
    the speed advantage holds on held-out input.

**S2: peak memory** (one run per cell, job-object peak commit and peak working set):

| configuration | programs | median peak commit | median peak working set |
|---|---|---|---|
| OverRust | 12 | 3.1 MiB | 13.0 MiB |
| WrightKit | 5 | 81.5 MiB | 47.8 MiB |
| OverPy compile | 12 | 102.9 MiB | 78.3 MiB |
| OverPy decompile | 12 | 101.0 MiB | 80.8 MiB |

OverRust is lower on both measures on every shared program: 11 of 11 against OverPy, 5 of 5
against WrightKit.

**Summary of HO-1.**
- **Confirmed on held-out input:**
  - OverRust compiles as much as the OverPy round trip, and much more than WrightKit.
  - Its output behaves the same as the original, as OverRust's own front end reads that
    original, on everything it compiles. This check is partly circular.
  - It is faster and uses less memory.
- **Not confirmed:** any output-size advantage.
- **A gap it exposed:** the legacy hero name `McCree`.
- **Limits.** The sample is small: 15 Workshop programs and an uninformative OverPy stratum.
  The behaviour oracle is OverRust's own simulator.

## 6. LSP latency on a program all three tools compile (pass S5)

The baseline timed the language servers on a file WrightKit rejects (baseline §7, a
withdrawn comparison). This supplement uses `c7af90c37`, the largest corpus program that
OverRust, OverPy and WrightKit all compile (23,548 bytes). It ran in the same quiet window.

| server | open → first diagnostics | edit that breaks (median of 15) | edit that fixes (median of 15) | peak working set |
|---|---|---|---|---|
| overrust-lsp | 22.0 ms | 126.9 ms | 126.5 ms | 19.7 MiB |
| wright-lsp (OverPy language) | 70.0 ms | 6.6 ms | 13.3 ms | 21.7 MiB |

- **On a valid file, wright-lsp answers edits 9.5–19× faster.**
- **OverRust's server opens faster, but loses on every edit.** Its edit latency sits at the
  documented 120 ms debounce plus about 7 ms of work, so the debounce is almost all of it.
- **Baseline recommendation 1 stands, and is now measured on comparable input:** publish
  parse diagnostics immediately, or make the debounce adaptive. This is OverRust's clearest
  measured loss in Phase III.
- **OSTW's server was not included** (see §7).

## 6b. LSP latency after P8 (pass S6, development build)

Session 1 changed OverRust's server on `phase3/main` (P8, merged at `30f8531`, not released).
It now checks the first change after a pause at once. Changes within a typing burst still
wait for the debounce, and a pause is at most 120 ms since the last `didChange`.

**How the pass was run.**
- One run timed the published rc.4 and a release build of `30f8531` side by side, so the two
  differ only in the binary. The build's sha256 is `e286e206…c7856`. Its `--version` still
  reads `1.0.0-rc.4`, so the evidence identifies it by hash and commit.
- wright-lsp and the OSTW language server were timed in the same run, on koth, rules1000 and
  `c7af90c37`.
- There were two rounds, the second in reverse server order, with 30 edits per server per
  round. All 22 server runs succeeded.
- Session 1 paused its builds for the run.
- The edit method is unchanged from the baseline (`lsp_latency`):
  - Each edit is a full-text change that alternately appends a syntax error and removes it.
  - It is timed from `didChange` to the first publish for that version whose error count
    shows the change.
  - There is a 300 ms pause after each answer.
- Evidence: `pass-S6/dx-lsp-p8.jsonl`, with the log and `MANIFEST.sha256`.

Medians of 60 edits per cell (30 adding the error, 30 removing it), written as add / remove.
The P10–P90 ranges are in the raw file.

| program | overrust-lsp rc.4 | overrust-lsp P8 | wright-lsp (OverPy language) | ostw-langserver (indicative) |
|---|---|---|---|---|
| koth | 121.4 / 124.9 ms | 0.4 / 4.1 ms | 1.3 / 2.5 ms | 54.7 / 60.5 ms |
| rules1000 | 124.7 / 155.9 ms | 3.3 / 40.5 ms | 15.1 / 32.7 ms | 259.8 / 240.5 ms |
| `c7af90c37` (the same `.opy` file for both OverPy-language servers) | 126.7 / 126.8 ms | 6.1 / 6.0 ms | 6.6 / 13.2 ms | — |

Time from start-up to the first diagnostics on `c7af90c37` was 21.0–21.7 ms for both
OverRust builds, against 60.2 ms for wright-lsp. In S5 the figures were 22.0 and 70.0 ms.
Peak working sets were unchanged by P8 (14.8–22.4 MiB).

**What this shows.**
- **rc.4 reproduces S5.** On `c7af90c37` it took 126.7 / 126.8 ms, against 126.9 / 126.5 ms
  in S5. wright-lsp also reproduces (6.6 / 13.2 against 6.6 / 13.3 ms).
- **P8 removes most of the loss §6 called OverRust's clearest.** On the one file both
  OverPy-language servers read, P8 matches wright-lsp when an error is added (6.1 against
  6.6 ms). It is about 2× faster when the error is removed (6.0 against 13.2 ms).
- **On the hand-written workloads the result is mixed.** P8 is faster when an error is added
  (0.4 against 1.3 ms on koth, 3.3 against 15.1 ms on rules1000). wright-lsp is faster when
  the error is removed (2.5 against 4.1 ms on koth, 32.7 against 40.5 ms on rules1000).
  These rows are not like for like: each server reads its own language's version of the
  workload.

**Caveats.**
- **The two directions measure different work.** Adding the error is a syntax error, which
  P8 answers from its syntax pass. Removing it needs a full check. What wright-lsp does per
  edit is not known, since its internals are out of scope, so equal times do not mean equal
  work.
- **Typing bursts were not measured.** The harness waits 300 ms between edits, which is
  longer than P8's pause threshold, so every edit takes the immediate path. Edits less than
  120 ms apart still wait for the debounce. A person pausing to look sees these figures; a
  person mid-word does not.
- **This is a development build.** rc.4 remains the baseline and is unchanged. Baseline
  recommendation 1 is implemented on `phase3/main` but not in any release.
- **The OSTW server ran with default initialisation options.** Those rows stay indicative
  (§7).

## 7. Items deliberately not done

- **OSTW's language server with its extension's initialisation options.** Learning those
  options would mean reading what the VS Code extension sends at start-up, which is
  implementation detail. That conflicts with the rule against inspecting competitor
  internals. The baseline's OSTW server row stays marked indicative.
- **A runtime-cost appendix.** The only available cost model is the one OverRust's optimiser
  was tuned against. Scoring competitors with it would be biased by construction.
- **In-game checks.** These need the sitting:
  - Does the game accept `McCree` in pasted text?
  - Does it accept WrightKit's `Nearest`?
  - Which of OverPy's two outputs on the 4 tick-0 disagreements (§1) matches the game?


## 8. Independent review

A separate reviewer re-derived every figure from the raw evidence without seeing program text.
It reproduced all the P1–P3 statistics, S1–S2, S3, the self-noise table and the OSTW table. It
found:

- three small slips in §6, now corrected;
- an unsupported "every hash matched" (S1, corrected);
- an ambiguous run count (§4, corrected);
- several overreaching conclusions, now narrowed:
  - the circularity of the HO-1 behaviour check;
  - the attribution of `h24930ada`;
  - the two "genuine incompatibilities";
  - the post-hoc 0.990;
  - the scope of the OSTW port result;
- the uninterpreted size-mode self-noise (now in §1 and erratum E6);
- selection changes not recorded as deviations (deviation 3);
- missing items: the repository-weighted P3 figures, a committed analysis script
  (`analyse_ho.py`) and a SPENT.md (all added).

It confirmed:

- the order of pre-registration, freeze and first compile;
- the funnel arithmetic;
- the lead-5 mechanism;
- the LSP loss.
