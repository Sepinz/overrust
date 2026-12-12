# Phase III baseline: OverRust 1.0.0-rc.4 against OverPy, OSTW and WrightKit

Date: 2026-12-12. Status: revised after independent review (section 8).

This is the immutable baseline for Phase III. Every timed number comes from two passes, A and
B, run at least an hour apart. A comparison is reported only if both passes agree.
- Method: [bench/p3/METHODOLOGY.md](../p3/METHODOLOGY.md).
- Exact commands: [bench/p3/RUNBOOK.md](../p3/RUNBOOK.md).
- Raw evidence: `C:/OverRust-durable/evidence/phase3-bench/`. It holds the JSONL samples, the
  outputs, `MANIFEST.sha256` per pass and the full generated report `report-AB.md`. It is kept
  out of Git because it contains licensed corpus programs and competitor outputs.
- Only aggregates are committed. Corpus programs are named by content-hash id (`c…`), never by
  content.

## 1. What was compared

| tool | version | how it was run |
|---|---|---|
| OverRust | 1.0.0-rc.4, `overrust.exe` sha256 `27112256…cf34c5f` (the published release) | `overrust compile`; native `.ovr` source (`or`) and OverPy source (`or-opy`) |
| OverPy | 9.7.21 | its published compiler under Node (`opy`); size mode (`opy-size`); size + strict (`opy-size-strict`) |
| OSTW (Deltinteger) | 3.5.0, win-x64 | a .NET harness over its published library (`ostw`), validated against its own `Deltinteger.exe` |
| WrightKit | wright 0.50.3 + opy-provider 0.4.19 (0.50.0 for continuity) | `wright compile --kind opy` (`wk`; `wk-nc` without its run cache) |

Competitors were studied only through public documentation and black-box runs. No
implementation source or internal data was read.

Machine: i5-13600KF (pinned to the 6 P-cores, 12 threads), 64 GB, Windows 11 26200, Defender
real-time off. Background load was sampled on every pinned CPU for 1 s before each timed round:
- median busy was 0.4–0.9% in every phase;
- each phase flagged 1–4 of 20–30 rounds;
- every verdict was recomputed on quiet rounds only, and none changed.

The `dx` and `dx-lsp` phases did not sample background load.

Workloads:
- **T0/T1**: `trivial`, and generated rule sets `rules1` to `rules1000`.
- **T2/T3**: `koth`, a small complete game mode, and 14 small probes of specific
  optimisations. Each is written in all three source languages by the benchmark's author.
- **T4**: a licensed corpus of 65 real OverPy projects. OverPy, the reference compiler,
  compiles 48 of them.

**The corpus is in-sample for OverRust.** It was collected on 2026-11-30, and OverRust's
development used it before Phase III: compatibility work, and the optimiser savings reported in
the CHANGELOG. Every corpus result for OverRust (compatibility, size and behaviour) is
therefore measured on its development corpus. For WrightKit and OverPy it is out-of-sample.
A held-out corpus chosen by a pre-registered rule is follow-up work (section 7).

## 2. Where OverRust wins

### 2.1 Cold CLI compile time: one compile per process, as build scripts call it

Ratios are OverRust/competitor, paired per round, with BCa 95% CI and a Holm-corrected Wilcoxon
test. All 368 OverRust comparisons came out "faster" in both passes. The largest Holm-adjusted
p is 0.0078, on corpus comparisons with 20 rounds.

| comparison | workloads | geometric-mean ratio, pass A / B (range of both) |
|---|---|---|
| `or` against OverPy | T0/T1 (8) | 0.124 (0.087–0.148) |
| `or` against OverPy | T2/T3 (15) | 0.144 (0.141–0.149) |
| `or-opy` against OverPy | corpus (46) | 0.162 (0.075–0.382) |
| `or` against WrightKit | T0/T1 | 0.352 / 0.350 (0.236–0.393) |
| `or` against WrightKit | T2/T3 | 0.391 (0.379–0.445) |
| `or` against OSTW (harness) | T0/T1 | 0.049 (0.032–0.065) |
| `or` against OSTW (harness) | T2/T3 | 0.061 (0.058–0.063) |

Medians, ms (pass A / pass B):

| workload | OverRust | WrightKit | OverPy | OSTW harness | OSTW `Deltinteger.exe` |
|---|---|---|---|---|---|
| trivial | 15.5 / 15.4 | 40.1 / 40.1 | 104.8 / 105.3 | 237.7 / 237.7 | 243.1 / 244.6 |
| rules100 | 17.9 / 17.6 | 49.5 / 49.1 | 149.4 / 149.3 | 374.3 / 375.0 | 345.8 / 350.3 |
| rules1000 | 32.6 / 32.4 | 136.5 / 136.5 | 370.2 / 371.3 | 1001.7 / 1001.3 | not measured |

How much of this is start-up:
- **Floors** (pass A):
  - `overrust --version` 13.8 ms;
  - `wright --version` 13.8 ms, which does not spawn WrightKit's separate provider process,
    so it understates WrightKit's floor;
  - Node 33.2 ms, or 97.5 ms with OverPy loaded;
  - .NET 28.9 ms, or 122.4 ms with OSTW's game data loaded.
- **T2/T3 and small corpus programs**: the probes are tiny, so those ratios are mostly start-up.
- **Floor-subtracted ratios on `rules1000`:**
  - against OverPy: (32.6 − 13.8) / (370.2 − 97.5) = 0.069;
  - against WrightKit: 0.153, an upper bound because WrightKit's floor is understated;
  - against OSTW: 0.021.
- So the compile itself is faster too. Start-up is a real cost to a CLI user, but it is not
  compiler speed. Section 2.2 removes it.
- **OSTW:**
  - `Deltinteger.exe` was 7.5–8.1% faster than the harness on `rules100` in both passes, and
    equal on `trivial`. Against the exe, OverRust's `rules100` ratio is about 0.051 instead of
    0.048. The table's geometric means use the harness; no verdict changes.
  - OSTW's documentation describes use through VS Code, so the CLI path is not how most OSTW
    users compile.
- **WrightKit on the corpus:**
  - The 18 programs it compiles are mostly small. 16 take OverRust 16–26 ms, and 4 of those
    produce empty output. Those ratios, around 0.40, measure start-up.
  - On the only two substantial programs both compile (`ccca95b88`, `c5b4e8b89`), the ratio is
    0.84 (OverRust 158–166 ms against 187–199 ms). This is the fairest WrightKit compile-time
    comparison in the corpus: OverRust is faster, but only by about 16%.
- **Pinning:** pinned and unpinned timing agree within 0.5% for every tool.

### 2.2 Warm compile in one process: start-up removed

Medians of consecutive compiles in one process, in ms. File reads are included for OverRust
and OSTW and excluded for OverPy, and OSTW's data load is excluded. The CIs are descriptive
only, because consecutive runs are autocorrelated.

| workload | OverRust library (`.ovr`) | OverRust library (`.opy`) | OverPy `compile()` | OSTW library |
|---|---|---|---|---|
| rules100 | 1.86 | 2.32 | 20.0 | 56.4 |
| rules1000 | 15.7 | 18.7 | 179.6 | 530.4 |
| koth | 3.19 | 3.41 | 8.21 | 27.7 |

On the corpus, OverRust against OverPy, both from `.opy`:
- On the 25 programs over 10 ms, the geometric-mean factor is 3.2×.
- The factor shrinks on the largest real programs:
  - `cd7210b34` 2.41×;
  - `cff03e651` 2.65×;
  - `c5c6d6f73` 1.43×;
  - `c222cc23a` 1.04× (73.0 against 76.2 ms).
- OverPy is faster on the four corpus programs with empty output, and on `trivial` (see 3.4).
- Pass B agrees with pass A within ±5% for OverRust and OverPy. OSTW's small workloads vary by
  up to ±15%.

WrightKit has no warm path. Its `.wright/` cache records element costs, not compiled output.

### 2.3 Memory

Peak commit of the whole process tree, in MiB:

| workload | OverRust | OSTW | WrightKit | OverPy |
|---|---|---|---|---|
| trivial | 2.6 | 35.0 | 50.1 | 90.8 |
| rules1000 | 9.5 | 126.4 | 173.8 | 195.5 |
| koth | 3.8 | 43.7 | 79.9 | 103.8 |

- On these workloads, peak commit is 11–38× lower for OverRust than for any competitor
  (`or-opy` against WrightKit on `rules1000`: 10.3×). The passes agree within ±4%.
- The metric matters. Peak commit favours a native executable over runtimes that reserve
  heaps. By peak working set on `trivial` the gap is 2–5.5×: OverRust 13.4, WrightKit 28.3
  (main process only), OSTW 72, OverPy 74.
- Competitor memory was not measured on corpus programs.
- The direction is clear on both metrics; the size of the gap depends on the metric.

### 2.4 Compatibility with real OverPy programs (in-sample for OverRust, section 1)

| compiler | compiles (all 65) | compiles (the 48 OverPy compiles) |
|---|---|---|
| OverPy | 48 | 48 |
| OverRust (`or-opy`) | 48 | 46 |
| WrightKit | 19 | 16 |

- OverRust's two misses on the OverPy-valid set:
  - `cedb9f92c` uses a JavaScript hook. OverRust refuses scripts unless `--allow-scripts` is
    given, which is a deliberate safety default; the benchmark did not pass the flag.
  - `cbd4e009b` uses OverPy's `__removed_from_ow2__` placeholder. OverRust deliberately refuses
    it (E0944), because OverPy's output for it is not a game value; WrightKit refuses it too
    (`bench/p3/followups/e0944.md`).
- WrightKit compiles one program that OverRust and OverPy both reject (`c9ca124f8`).
- Behaviour against OverPy's own output, on OverRust's simulator. Of the 69 programs (46 corpus
  plus 23 hand-written):
  - 58 are the same;
  - 2 are the same up to Null/False/0 coercion, where OverRust writes 0 for False;
  - 1 differs only in trace text;
  - 7 had nothing observable to compare;
  - 1 differs (`c4a2767c8`; section 6) in one global, in `simulate`'s default world only.
    OverPy's own unoptimised build differs from OverPy's default in exactly the same way, so
    this is within the reference's own variation, not evidence of a miscompile. The two
    coercion-level programs are the same case: OverPy's unoptimised build shows the same
    difference. Correction, 2026-12-12: see "Equivalence oracle" in section 6.
  - The simulator is OverRust's own, so this is evidence, not proof.

## 3. Where OverRust loses or ties

1. **Code size: OverPy's size mode is smaller, and its default is close.**
   - Corpus (in-sample for OverRust; 40 programs):
     - against OverPy's default: geometric mean 0.991 (24 smaller, 3 equal, 13 larger);
     - against OverPy size mode: 1.052 (8 smaller, 31 larger);
     - against size + strict (`#!optimizeStrict`): 1.051.
   - Generated rule sets: OverPy's default and WrightKit are 0.3% smaller than OverRust from
     `rules30` up (`rules1000`: 24,638 against 24,710). OverPy size mode is 7.8% smaller
     (22,776).
   - Near the element limit:
     - On `cff03e651`, OverRust emits 31,011 elements; OverPy emits 32,704 by default and 32,313
       in size mode.
     - On the other four programs near the limit, OverPy's size mode is 1,216–1,235 elements
       smaller than OverRust. Example: `caddb860d`, 30,586 against 31,807.
   - **OverRust's own size option (`or-size`) changes nothing measurable.** It is identical to
     the default on all 23 hand-written workloads, and 0.9912 against 0.9914 on the corpus.
   - OverRust's wins on the optimisation probes are narrow:
     - `p03_cse` 39 against 48–53, and `c07_helper` 94 against 97–106, but both use extra
       global variables (1 against 0, and 5 against 3);
     - `p06_temps` (35 against 39–44) is a source-language effect, since OverRust from `.opy`
       gives 39, the same as OverPy.
2. **Optimiser effectiveness.** On the corpus:
   - OverRust's optimiser removes 4.8% of elements (0.952, n=37); OverPy's removes 11.2%
     (0.888, n=42).
   - OverRust's unoptimised output is already 8% smaller than OverPy's (0.920).
   - So OverRust's size position comes from its lowering, not its optimiser. Its optimiser does
     less than OverPy's.
3. **Language-server edit latency** (koth, rules1000). Diagnostics after an edit, median ms;
   the two passes agree within 4%:

   | workload | overrust-lsp | wright-lsp | ostw-langserver (indicative) |
   |---|---|---|---|
   | koth (10 KB) | 123 | 1.8 | 60 |
   | rules1000 (200 KB) | 140 | 22.8 | 246–254 |

   - OverRust's server waits a documented 120 ms debounce after each change. What the user sees
     is what counts, so this is a loss, and the cheapest to fix (section 5).
   - OverRust opens files fastest (koth: 5.4 ms, against 9.4 for wright and 255 for OSTW).
   - The OSTW server was started without the initialisation options its VS Code extension sends
     (METHODOLOGY 4.6). It never reported an error-severity diagnostic, so its numbers are
     indicative.
   - On the largest corpus program there is no fair comparison, because WrightKit rejects that
     program (section 4).
4. **Warm compile of empty programs.** On the four corpus programs whose output is empty, and on
   `trivial`, OverPy's warm `compile()` takes 0.06–0.08 ms against OverRust's 0.10–0.11 ms. That
   is a fixed per-call cost of about 40 µs; OverRust's figure includes the file read and
   OverPy's does not.
5. **Global variables.** Over the 65 outputs both produce (42 corpus, 23 hand-written), OverRust
   uses 2,202 globals against OverPy's 2,060: more on 40 outputs and fewer on none.
   - The extras are the optimiser's `_hoist` temporaries, which buy element savings.
   - The hoister respects the limit: a probe with 127 user globals got one temporary, and with
     128 it got none.
   - Four corpus programs end at exactly 128, against OverPy's 124. The program fits, but the
     user can no longer see how much variable headroom is left.
   - Player variables and subroutines are identical.
6. **Scaling on real programs.** OverRust costs about 0.7 µs per element on `rules1000`, but 3.0–
   7.6 µs per element on corpus programs. The synthetic rule sets therefore flatter OverRust's
   scaling, and its relative advantage shrinks on large real programs (sections 2.1 and 2.2).

## 4. Where comparisons cannot reasonably be made

- **Runtime behaviour in the game.** No competitor has a simulator. Every behavioural
  comparison uses OverRust's simulator, so equivalence is evidence, not a ranking.
- **Language-server latency on the largest corpus program.** WrightKit rejects `cff03e651`.
  wright-lsp reports a parse error there, not a full analysis, so the 28.8 ms supplement figure
  (METHODOLOGY 11) is exploratory and has no verdict. OverRust's 148 ms on that program stands
  as a single-tool measurement. The comparison needs a rerun on the largest program that
  WrightKit, OverPy and OverRust all compile (section 7).
- **The OSTW size gap and its variable limit** come partly from the benchmark's port:
  - The `.del` workloads declare a loop counter per loop (`for (define i …)`), while the `.opy`
    ones share one global `i`.
  - OSTW's `rules1000` output declares 172 globals, over the game's 128. That, and part of the
    8% size difference from `rules10` up, reflect this translation choice. They are not shown
    to be a property of OSTW.
- **Element counts.** All counts use wsstats, an OverRust-side cost model:
  - The independent cross-check is weak. `wright analyze` gave a count for only 12 of 42
    OverRust and 13 of 44 OverPy corpus outputs, because `wright check` fails most corpus
    outputs of every compiler.
  - On the outputs wright could count, the two counts differ only on
    `Current Array Element.<player var>` (1.2% on koth).
  - OverPy's own element count is never lower than wsstats on OverPy's outputs (higher on 24
    of 49, by at most 79), so wsstats does not penalise OverPy.
  - Two corpus programs with fullwidth names were dropped from the size ratios. On those two,
    wright counts WrightKit's outputs and OverRust's importer counts OverRust's; each tool
    rejects the other's output.
- **The element limit with optimisation off.** OverPy wrote six corpus outputs over 32,768
  elements without a message, where OverRust stops with E0501. Unoptimised builds are not a
  basis for comparing tools (METHODOLOGY 2): in default configurations both compilers fit every
  program. This is a property of each tool, not a ranking.
- **WrightKit's warm path, and MCP servers for OSTW and WrightKit**, do not exist. OverRust's MCP
  round trip (23 ms on koth, 34 ms on rules1000) has nothing to compare against.

## 5. Improvement opportunities for OverRust (for Session 1)

1. **LSP debounce.** The 120 ms debounce is most of the edit latency. Options: an adaptive
   debounce, or publishing parse diagnostics at once and the rest after a delay. Target: under
   30 ms on rules1000, matching wright.
2. **The optimiser and size mode.**
   - The optimiser removes 4.8% against OverPy's 11.2%, and `--size` changes nothing.
   - OverPy's strict size mode keeps nearly all of its gain (1.051 against 1.052), so most of
     the 5% is reachable without OverPy's coercion rewrites.
   - The probes and the size-mode outputs show which rewrites matter.
3. **Hoisting headroom.** Report the number of spare globals, or keep a configurable margin
   below 128.
4. **Large-program compile time.** 3–7.6 µs per element on real programs, against 0.7 µs on
   generated ones. Profile the heaviest corpus programs (`cb2873206`, `ccca95b88`,
   `c5b4e8b89`) on the corpus machine.
5. **`c4a2767c8` (downgraded 2026-12-12).**
   - `compare` finds no difference in its four scenarios, at 20 s or at 40 s. One global
     differs only in `simulate`'s default world.
   - OverPy's own unoptimised build differs from OverPy's default build in that same global,
     so the difference is within the reference's own variation.
   - It is not a blind spot in `compare`'s check of globals: a pair of hand-written programs
     that differ only in a final global is reported.
   - Still open, at low priority: what makes `simulate`'s default world sensitive to how this
     program is compiled, when skirmish (also four players) is not.
6. **E0944** (`cbd4e009b`): classified as a correct, documented refusal of OverPy's
   `__removed_from_ow2__` placeholder; a fresh repro is in `bench/p3/followups/e0944.md`. At
   most a diagnostic wording nit remains.

**Withdrawn lead:** an interim note said that disabling optimisation causes three extra
failures. Those are OverRust correctly refusing outputs over the element limit.

## 6. Measurement integrity

- Determinism: all 1,175 outputs were byte-identical between passes, and every config was
  deterministic.
- Hash checks: every timed run's output hash was checked against its verified hash, warm-up
  included. No cell was invalid.
- Agreement: 370 paired comparisons ran in both passes. All 368 OverRust comparisons were
  "faster" in both. The 2 OSTW harness checks agreed: "no measurable difference" on `trivial`,
  "slower" on `rules100`.
- Statistics were reviewed independently twice: once for the harness before timing, once for
  these conclusions. No bias was found in the paired ratios, BCa, Holm, the flagged-round rule
  or the INVALID rule.
- Corrections disclosed in METHODOLOGY 11:
  - The LSP edit criterion was wrong for files that open with an error.
  - The report now shows memory, warm and DX for both passes.
  - The first pass A timing was contaminated by a stuck process from another session. It was
    discarded and kept under `pass-A/superseded/`.
  - An interim note blamed the wright-lsp timeout on wright. That was wrong; the harness was at
    fault.

### Equivalence oracle (correction, 2026-12-12)

- **Two oracles.** The equivalence harness takes its verdict from two oracles: `compare`
  (duel, skirmish, full and brawl, for the whole run) and `simulate` (one default world).
- **The action check was a prefix.** `simulate` prints only the first 200 or so actions
  ("... and 5020 more" on `c4a2767c8`). The harness's action comparison therefore covered only
  that prefix, and "the 190 actions match" meant the first 190 of about 5,210. The
  whole-run check is `compare`'s.
- **Self-noise run** (`bench/p3/selfnoise.py`, evidence `phase3-bench/selfnoise/`). It applies
  the same checks between each compiler's own variants:
  - **OverRust.** Its default output against its noopt and size outputs is the same in every
    program whose text differs: 37 and 15 programs (the rest are byte-identical).
  - **OverPy, default against noopt:**
    - 4 programs differ in `compare`: HUD text or a Bool at tick 0;
    - 4 more differ only in `simulate`'s world, the 3 programs above among them;
    - 6 cannot be compared: 5 noopt outputs over the element limit, and 1 removed placeholder.
  - **OverPy, default against size mode:** 22 differ in `compare`. These are the coercion
    rewrites of section 3.
- **What this means.** A difference that appears only in `simulate`'s world is reported as
  its own level, and it is checked against the reference's own variants before it is called
  a divergence.

## 7. Open questions and follow-up work

In-game. None changes a conclusion above, so no sitting is requested:
- (a) What does the game show for a Null colour (OverPy size mode)?
- (b) Is OSTW's 172-global output refused on paste? This is moot until the port is fixed.
- (c) Does the game accept the three OSTW outputs that `wright check` cannot parse?
- (d) What does Script Diagnostics count for `Current Array Element.<player var>`?
- (e) Does the cost model hold on competitor text style?

Benchmark follow-ups:
- a held-out corpus chosen by a pre-registered rule;
- an OSTW port variant with a shared loop counter;
- LSP latency on the largest program all three tools compile;
- OSTW's language server with its extension's initialisation options;
- competitor memory on corpus programs;
- the runtime appendix (METHODOLOGY 4.5);
- WrightKit's `--trace` spans in the report;
- first-run-in-session times in the summary.

## 8. Independent review of these conclusions

A fresh reviewer with no part in the work checked the draft. It recomputed headline numbers
from the raw JSONL and read the harness code, but no corpus programs or competitor source.

It found that these hold:
- cold CLI and warm speed against OverPy and OSTW;
- the direction of the memory advantage;
- the size-mode loss;
- the LSP debounce loss.

It found these problems in the draft, all addressed above:
- the corpus was not disclosed as in-sample;
- the WrightKit corpus ratio was mostly start-up, and two programs had been called outliers
  wrongly;
- the wright-lsp row on a program WrightKit rejects was treated as comparable;
- the element cross-check was overstated;
- the size wins were selective;
- the size-mode semantics caveat was unsupported, because strict mode is as small;
- an OSTW result was an artefact of the port;
- a win rested on unoptimised builds;
- memory depended on the metric;
- several small number errors.
