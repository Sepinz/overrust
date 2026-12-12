# Errata: `overrust stats` of Workshop text was not an as-written count

Found by the independent review of the M1 qualification (2026-12-12);
fixed on `phase3/stats-as-written`. This file corrects nothing in place: the
published baseline and the reports it names stay as they were, and each
correction is here.

## What `stats` did before

`overrust stats X.ow` (also `.txt`, `.workshop`, and stdin that is Workshop
text) read the text into the IR and then compiled the IR (`compile_program`),
counting the program that came out:

| | default | `--no-opt` |
|---|---|---|
| optimiser passes | all of them | none |
| nesting pass, long-number split | yes | yes |
| a trailing `End` the text has | dropped (the writer omits it) | dropped |
| a disabled condition | dropped by the reader (W0700), not counted | dropped |
| a stray `End`, the actions a lone `Else` jumps over | dropped | dropped |
| global variables | the names of the output (declared and unused ones are kept) | the same |
| player variables | always `0` (the figure was never filled for text) | always `0` |
| declared or used, subroutines, strings | not reported | not reported |

So `--no-opt` still read the text through lowering and re-emission, and its
figures differ from the text's whenever the text has an explicit trailing
`End` (one action and one element fewer for each such rule), a disabled
condition or a stray `End`. The default also let the optimiser fold and remove
code. The reviewer's "drops the variable declarations" is exact only for the
player variables (reported as 0); in every case tried the optimiser kept a
declared variable nothing uses, and added or removed only its own temporaries.

## What it does now

Workshop text is counted as written (`mode        as written`), with
nothing optimised or re-lowered; `--optimise` gives the old default
(`mode        after optimisation`; it equals the old default's figures on
all 386 outputs of the re-measurement below that give a figure); OverRust and OverPy source is
unchanged (`mode        compiled`). `cost` takes the same rule. See the
CHANGELOG and `overrust help stats`.

## How the figures were re-measured

Black box. The OverPy corpus programs were compiled by path (OverPy's own
`opy_reference.js`, and OverRust) into scratch files; the old binary
(`phase3/main` at `4976a09`, which is rc.4's `stats`) and the new one were run
on those files, and only the element counts were read. No corpus source and
no compiled output was opened, printed, copied or diffed; only sums, counts
and ratios are kept here. The pinned clone has since grown to 316 main files
(244 that OverPy compiles, 232 of those readable by both counters), so the
published program sets (42, 92, 99, 100 programs) cannot be reproduced
exactly; where a published set cannot be rebuilt the figure is compared on
the largest set that can, and said so. The held-out sets were not touched.

An independent oracle, `bench/wsstats.py` with the one refinement it lacks
(each second hero constant in an action adds an element, check E1), agrees
with the new `stats` on all 232 OverPy outputs and 222 OverRust outputs,
and, without that refinement, on 167 of the 171 committed `.ow` files it can
read (the other four are exactly the pairs of hero constants; a fifth, `legacy-export.ow`,
differed by the bare legacy constants `White` and `Interact` the reader wraps as
`Color(White)` and `Button(Interact)`: it is now counted as written, 1 element
each, and agrees; whether the game charges the wrapped value is not measured). `bench/validate_wsstats.py` now also checks `stats` of each
compiled `.ow` against the stats of its source (32 of 32).

## The audit

"Input" is what `stats` was given. "Flags" are those of the run.

| # | Figure | Where | Input | Flags | Old | New (as written) | Holds? |
|---|---|---|---|---|---|---|---|
| 1 | OverPy size mode -3.8% (`size`), -3.7% (`size` + strict) against our default, on the 42 corpus programs both compile (ours 527,202) | `docs/research/phase3/size-study.md`, "Against OverPy on the corpus: limits" | OverPy's output, a `.ow` | `--no-opt` | -3.76%, -3.71% (ours 527,185 here) | -3.72%, -3.66% | **Yes**: moves by 0.04 to 0.05 points. The old default would have given -4.69% and -4.64%, but the study used `--no-opt` |
| 2 | OverPy size mode 34,312 elements (34,426 strict) against our default 37,249, on the 23 workloads | the same file, C12 and "What OverPy's size mode does on our 23 workloads" | OverPy's outputs, `.ow` | `--no-opt` | 34,312; 34,426 | 34,312; 34,426 (and our own outputs 37,249) | **Yes**: unchanged, and the old default's 34,289 / 34,401 are what the old default alone gave |
| 3 | Elements, all programs: OverPy 1,002,868, OverRust 990,856, ratio 0.988 | `docs/overpy.md` ("Speed, memory, size and work"), the v0.9 qualification report | OverPy's output (W1) and OverRust's (W3), both `.ow` | `--no-opt` | W1 old 2,439,330; W3 2,423,006 (222 programs); ratio 0.9933 | W1 2,441,175 (+0.076%); W3 2,423,006 (unchanged, 0 of 222 differ); ratio 0.9926 | **Yes**, the direction and size: the published OverPy total was about 0.08% low, so the ratio is about 0.987 instead of 0.988 (not re-measured on the 92-program set: `bench/out/opy_bench.json` is unavailable and the clone has grown) |
| 4 | OverRust's count of OverPy's output against OverPy's own count: equal on 39 of 99 programs, OverRust 0.22% fewer (1,032,050 against 1,034,275); "the rest is not yet isolated" | `docs/qualification/v0.6.0.md`, "Element counter" | OverPy's output (the `ours` column of `opy_diff.py`) | `--no-opt` | equal on 87 of 232; total 2,561,965 against OverPy's own 2,564,009 (-0.08%) | equal on 139 of 232; 2,563,904 (-0.004%) | **The explanation changes, not the standing of the counter.** About 95% of the gap on today's clone (1,939 of 2,044 elements) was the recompilation (trailing `End`, dropped disabled conditions), together with the hero pairs the v0.6 counter did not yet count. As written, the counter agrees with OverPy's own to 0.004% over 232 programs (on today's clone and counter, not v0.6's) |
| 5 | Long strings: 390,698 to 387,388 elements over the 16 changed corpus programs; 812,095 to 805,439 on OverRust inputs; "OverPy's output is 7,151 by OverRust's counter" | `docs/qualification/phase2-long-strings.md`, "Elements" | OverRust's outputs, `.ow`; the last figure OverPy's | `--no-opt` | OverRust outputs: 0 of 44 corpus outputs and 0 of 23 workload outputs differ between old `--no-opt` and as written | the same | **Yes** for every OverRust figure (the writer already omits the trailing `End`, and nothing else differs). The OverPy figure 7,151 may move by a few dozen elements (OverPy outputs gain 1 to 70 each, 144 of 232 programs); not re-measured, the evidence run's outputs are not kept |
| 6 | M1 qualification: elements of rc.4 and M1 outputs; "stats on the two outputs gives 2683 for both" | `bench/results/2026-12-12-m1-qualification.md`, `bench/p3/m1/qualify.py`, `recheck.py` (read only) | OverRust's outputs, `.ow` | default | the report's own: recompiled, re-optimised | as written; the report already replaced them with `bench/wsstats.py` figures | **Yes**: the corrected figures stand (wsstats counts 0.196% under the new `stats` on these programs, from the hero pairs, equally for every tool). The T1 figure is registered on `stats` of the source and is unchanged |
| 7 | The rc.1 and rc.4 baselines: competitor element tables, "OverPy size mode 3.9% / 5.1%", "0.7% smaller" | `bench/results/2026-12-02.md` and the rc.4 baseline, `docs/design/phase3-work-packages.md`, `docs/research/phase3/size-study.md` (Session 2, "as written") | all tools' outputs | counted by `bench/wsstats.py` and `wright analyze`, not by `overrust stats` (METHODOLOGY 4.3; I did not re-derive those tables) | | | **Not affected.** `wsstats` counts hero pairs as 0: all tools under-count by the same 0.196% (OverPy 2,441,175 against 2,436,389; ours 2,423,006 against 2,418,250), so the ratio is 0.9926 either way |
| 8 | `bench3.py` `overrust_import`: "OverRust's importer accepts the output" | `bench/p3/bench3.py`, METHODOLOGY 4.4, `report3.py` | competitors' outputs, `.ow` | `--no-opt` | pass/fail only is reported (the element field is not) | the same on the 389 outputs re-run: the same 3 give no figure in either build | **Yes** |
| 9 | `opy_bench.py` work columns (actions, values, conditions per second, `cost --no-opt --scenario full`) | `docs/overpy.md`, v0.6 and v0.9 reports | OverPy's and OverRust's outputs, `.ow` | `--no-opt` | `cost` recompiled the text | `cost` runs the text as written | **Yes**: identical to the last digit on 48 of 48 OverPy outputs sampled (5 s, full scenario) |
| 10 | Wsstats validation, "identical totals on every OverRust output" | `bench/results/2026-11-28.md` to `2026-12-02.md`, `bench/README.md` | `stats` of `.ovr` sources | default | | | **Yes**: source input is unchanged. `bench/README.md` said a `.ow` was "recompiled"; corrected |
| 11 | Compile times from `stats -q` | `bench/run.py` and its reports | `.ovr` sources | default | | | **Not affected** (source input) |
| 12 | Corpus and example sums for OverRust (`--goal size`, T1, the size study; `bench/measure.py`, `bench/size-study/measure.py`, `outline_step1.py`, `bench/packages.py`) | `docs/research/phase3/size-study.md`, `docs/design/phase3-work-packages.md` | `.ovr` / `.opy` sources and examples | default, `--goal size` | | | **Not affected** (source input: `mode        compiled`, same figures) |

Nothing published used `stats` on Workshop text without `--no-opt`, except
what row 6 names, which the report already corrected itself.

## Other commands that shared the path

| Command | Before | Now |
|---|---|---|
| `stats` | recompiled | as written; `--optimise` |
| `cost` | profiled the recompiled (optimised) text: its element line and its work | profiles the text as written; `--optimise`; `mode:` line and `"mode"` in `--json` |
| `simulate` | ran the optimised text | **unchanged**: it reports behaviour, not resources, and `compare` already runs Workshop text as it is. Its work totals are those of the optimised text unless `--no-opt` |
| `check`, `analyze`, `explain`, `compile` | optimise, as intended: they are about the optimiser or the diagnostics | unchanged |
| MCP `overrust_stats`, `overrust_cost` | the same path | take `optimise`; descriptions say Workshop text is counted as written |
| LSP hovers, the playground | source only (`main.ovr`) | unchanged; the playground's explain tab now starts with `mode        compiled` |
| `compare` | already ran Workshop text as it is | extension-less Workshop text is now recognised there too |

Every command now reads a file whose extension does not tell (none, or
`.bak`) as Workshop text when its text is, as standard input already was.

## Work in load_corpus.py

`bench/load_corpus.py` counted the work of both builds with `overrust cost
OUT.ow` and no `--no-opt`, so before d5097a5 `cost` re-optimised each build
with the default passes before running it. A pass the base build turned off
(`--base=--no-opt=...`) could be put back before the count. The behaviour
verdicts are not affected: `compare` ran the text as it is.

**Re-measured** with `bench/load_errata.py`, the same black-box procedure:
compiled by path into a temporary directory under `C:/Projects/` (removed
afterwards), only the numbers `cost` prints and the exit status of `compare`
read. The corpus is the one in `bench/out/opy_diff` of the main checkout at
60 simulated seconds, with work over 20 s in each scenario, as at the time.
That corpus was rebuilt on 2026-12-02 and now has 192 inputs (92 migrated
sources, not 91), so the program counts differ by one. Builds: row A used
`78b1e76`, whose crates match the v0.9 merge `439d3cf` (the promotion the row
reports). Row B used `213d1fb`, the original report's build. Each was built
from a `git archive` export. Work is actions plus values in actions and in
conditions a second, summed over the scenarios and the changed programs,
counted three ways:

* **old**: that build's `cost`, no flags (what the doc did);
* **as written**: d5097a5's `cost` (a newer simulator, so only the deltas
  compare);
* **v0.9 `--no-opt`**: that build's `cost --no-opt`, which compares with the
  old way on the same simulator.

| # | Figure | Where | Old work delta | As written (d5097a5) | v0.9 `--no-opt` | Holds? |
|---|---|---|---|---|---|---|
| A | "Simulated work of the three: unchanged" (default against `--no-opt=living-players,loop-builtins`; 3 changed, 0 differ, 1 does not compile) | `docs/qualification/v0.9.0.md`, "Promotion to defaults" table and the "Not measured" bullet ("the simulator does not price the rewrite either") | 0 (237,432.8 both); 3 changed, 0 differ, 1 error, reproduced | 0 (no program moves) | **-8.42%** (259,269.2 to 237,432.8): 61 and 77 each -11.6% (94,435.0 to 83,516.8, all in values in actions); 33 unchanged | **No.** "Unchanged" was an artefact: the old `cost` re-applied `living-players` to the base build (its old count equals `--no-opt` of the flagged build to the digit). v0.9's simulator did price the rewrite in two of the three programs. d5097a5's simulator shows no change, but on 61 and 77 it gives the same 2,584,000 actions a second in all three scenarios on both builds, which looks like a ceiling, so it cannot show a difference there. Behaviour (0 differ) holds |
| B | "all eight flags: -0.02% in actions and values" (190 changed) | `docs/qualification/v0.9.0.md`, "Corpus"; `docs/research/simulator/inventory-docs.md` D7 | -0.031% (191 changed, 0 differ, 1 error) | +0.034% (175 of 191 give a figure) | -0.015% | **Yes, as "hardly moves" and "not evidence either way".** The total stays within 0.04% by every way, but its sign is not stable. The total is dominated by a few heavy programs, and single programs move from -11.4% to +12.5% (old), and up to +45.8% (`--no-opt`, as written) |

The corpus table in v0.9.0.md has no work column per flag; A and B are the
only work figures load_corpus.py produced. The golden-program figures
("work values unchanged", `tests/perf/baseline.txt`) are compiled from
source and are not affected. **Docs that repeat A:** only v0.9.0.md (the
table row and the "Not measured" bullet). `docs/optimisation.md`, the
CHANGELOG, the README and the site do not repeat it. B is repeated in
inventory-docs.md D7, and it holds.

`load_corpus.py` now exits unless `cost` reports `mode: as written`, so it
needs a build of d5097a5 or later.
