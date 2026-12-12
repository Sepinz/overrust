# Phase III competitive benchmark: methodology

Status: revision 2, 2026-12-12, after the first independent review
(`C:/OverRust-durable/evidence/phase3-bench/research/methodology-review-1.md`, section 8 below).
Nothing in this file is a result. It is frozen (committed, with the hashes of the harness
and of every workload) before the first timed run; deviations after that are logged in the
report.

## 1. Question and principles

How does the **published OverRust 1.0.0-rc.4** compare with OverPy, WrightKit and OSTW, as
Workshop compilers, on everything that can be measured fairly? The answer must name where
OverRust wins, where it loses, and where a comparison cannot reasonably be made.

Principles:

* **Immutable baseline.** The OverRust measured is the `overrust.exe` inside the published
  GitHub release zip `overrust-v1.0.0-rc.4-x86_64-pc-windows-msvc.zip` (zip sha256
  `0c7fe6a9...044746`, matching the release's `SHA256SUMS.txt`; exe sha256
  `27112256...cf34c5f`, tag `v1.0.0-rc.4` = `b28c11e`). It is never rebuilt.
* **Black box only.** Competitors are installed from their official channels, their
  downloads are verified against published hashes, and they are run through their public
  CLI or public API. No competitor source code or internal data is read.
* **Every tool at its best documented configuration, and at its default.** Where a tool
  has an optimisation switch, both settings are measured and labelled.
* **One analyser for all outputs.** Generated code is measured by `bench/wsstats.py`. It
  applies one cost model to every tool's text, and that model has matched the game's own
  editor on every calibration paste. Each tool's own count is kept as a cross-check.
* **Raw evidence first.** Every sample is stored. Reports are derived from the raw files by
  a script, so anyone can recompute them.
* **Report losses and non-comparisons with the same prominence as wins.**

## 2. Systems under test

| id | tool | version | configuration | role |
|---|---|---|---|---|
| `or` | OverRust | 1.0.0-rc.4 (published exe) | `overrust compile SRC -q` | **the only OverRust configuration in win/loss statements** |
| `or-size` | OverRust | same | `--goal size` | documented size-first option |
| `or-port` | OverRust | same | `--portable` | output other tools also read |
| `or-exp` | OverRust | same | `--experimental all` | not default, not verified in game: own section only, never in cross-tool rankings |
| `opy` | OverPy | 9.7.21 (npm), Node v24.19.0 | `node cli.js compile -i SRC` (speed optimisations, its default) | default |
| `opy-size` | OverPy | same | main file prefixed with `#!optimizeForSize` and `#!optimizeForSizeAggressive` | documented size-first directives |
| `wk` | WrightKit | wright 0.50.3 + opy-provider 0.4.19 | `wright compile --kind opy --opy-provider P SRC -o - --force` (its default: run cache on) | default |
| `wk-nc` | WrightKit | same | `+ --no-cache` | benchmark setting: every run compiles |
| `wk-size` | WrightKit | same | the `opy-size` source | size directives (opy-rs honours them) |
| `wk050` | WrightKit | wright 0.50.0 + provider 0.4.15 | as `wk-nc` | continuity with the 2026-12-02 report |
| `ostw` | OSTW | 3.5.0 win-x64, .NET 8.0.8 | `bench/ostw-harness` (apphost exe) with no settings: OSTW's default, checked to equal `optimize_output = true` | default |
| `ostw-best` | OSTW | same | `optimize_output = true`, `compile_miscellaneous_comments = false` | the configuration its docs recommend for output |

WrightKit's `--profile compat` applies only to Workshop-text input and is a usage error on
`.opy`, so it is not a configuration here. OSTW's own CLI copies the result to the clipboard
and waits for Enter. It is timed once against the harness on `trivial` and `rules100` (Enter
fed on stdin) to validate the harness (section 4.1).

Each tool's own optimiser can be turned off: OverRust `--no-opt`, OverPy
`#!disableOptimizations`, OSTW `optimize_output = false`. Those runs appear only in a
per-tool "own optimiser" section. They never form a baseline for comparing tools.

Sources: OverRust reads `.ovr` and `.opy`. OverPy and WrightKit read `.opy`, and OSTW reads
`.del`. On the real-world OverPy corpus, OverRust compiles **the same `.opy` file** as OverPy
and WrightKit (`or` on `.opy`). This is the fairest comparison available: no translation and
no rewriting by us.

## 3. Workloads

| tier | name | languages | what it isolates |
|---|---|---|---|
| T0 | `trivial` (1 rule) | ovr/opy/del | process start-up and fixed cost |
| T0 | runtime floors: `node -e 0`, empty .NET harness mode, `overrust --version` | n/a | how much start-up belongs to the runtime rather than the compiler |
| T1 | `rules{1,3,10,30,100,300,1000}` | ovr/opy/del | scaling with program size (6 rule templates, `gen_workloads.py`) |
| T2 | optimisation probes | ovr/opy/del | one opportunity each: a control with nothing to optimise; probes from OverRust's own pass list (fold, dead branches, temporaries, strings, arrays, repeated subexpressions); and at least as many from the competitors' documented optimisation lists (OverPy issues #33 and #238; OSTW's "Optimizing" wiki). Each probe is reported on its own, with no win tally |
| T3 | `koth` | ovr/opy/del | a hand-written small game mode (~20 rules) |
| T4 | real-world OverPy corpus | opy | 20 licensed projects pinned by commit (`bench/opy_corpus.tsv`), all of their main files, less the exclusions below (65 programs from 18 projects) |
| T5 | complex subset of T4 | opy | the corpus programs above 10,000 elements (OverPy's output, wsstats), reported separately |

**The real-world corpus (T4/T5) is the headline for generated code.** It is code nobody
wrote for this benchmark. Selection rule, fixed before any tool runs: every file that
`bench/opy_corpus.py main_files()` returns at the pinned commits. That function and the
manifest predate Phase III. Two exclusions, fixed before any competitor ran on the corpus:
the OverPy repository itself (`Zezombye/overpy`: the competitor's own examples and regression
tests, which would favour it and are its internal data), and byte-identical copies of a file
already included (kept once, first path in sorted order). Every tool is reported on all of them. A compile failure is
counted as a failure of that tool, and the shared set (programs every tool compiles) is
reported alongside, with its size.

Workload sources are frozen and hashed before the first timed run. Equivalence of the
hand-written workloads (T0-T3) is **checked, not assumed**. Every tool's
output for a workload is run against OverPy's (OverRust's for `.del`-only checks) with
`overrust compare` in all simulated worlds. The verdict is stated as "no difference in N simulated worlds" and is OverRust's simulator,
not proof. A mismatch goes in a published log stating which side was changed and why. A
mismatch caused by OverRust is reported as a correctness finding and is never fixed by
changing the workload. On `.del`-only questions the OverPy version is the third vote. For T4, the reference behaviour is OverPy's output, as the
language's own compiler.

## 4. Metrics and protocol

### 4.1 Compile time: two headlines of equal weight

**(A) Cold command line**, what a build script or a CLI user waits for. This is the wall time
from process creation to exit, timed with `perf_counter_ns` around `subprocess.run`, with
output to stdout (discarded); a separate untimed run writes the analysed file. Every number
is shown next to the runtime floor (below) and the remainder, "compile work excluding runtime
start-up".

**(B) Warm, in the editor or through an API**, what an OverPy or OSTW user mostly sees, since
their extensions keep a runtime alive:

| tool | warm path | what the timer includes |
|---|---|---|
| OverRust | `bench/p3/or-inproc`: rc.4's compiler library (built from the tag's `crates/`, tree 533de4c, workspace lockfile and release profile) compiling the file in a loop in one process; its output is checked byte for byte against the published exe's on every workload | file read and the whole pipeline (as `overrust compile`) |
| OverPy | `compile()` of the npm package, inside one Node process, after warm-up | the compile call only (the source is read beforehand) |
| OSTW | `new DeltinScript(...)` in the harness after warm-up | the compile including file read, without the data load |
| WrightKit | none through its CLI (see below); its `--trace=json` spans are reported instead: the provider request and the provider's own `provider.compile` span, measured per run of `wk-nc` and `wk` | the provider's compile, including its per-process compiler set-up (`provider.compiler.init`) |

The boundaries differ, so (B) is compared only within a factor-of-two view (ratio and CI),
never to the decimal place. The first (cold) in-process compile is also reported for every
tool. OverRust's `stats` self-timer is kept as a third, labelled number. It is never the
only OverRust figure.

WrightKit's run cache (`.wright/`, ADR-0027) was expected to give it a warm CLI path.
Black-box: the cache file holds only the previous run's element cost (for its comparison
report), and the trace shows a `provider.compile` span on every run with the cache on or
off. So `wk` and `wk-nc` both compile every time; `wk` stays the default configuration.

`overrust mcp` was the planned OverRust warm path. Black-box testing showed its
`overrust_compile` tool starts a new `overrust compile` process per request, so it is not a
warm path; its round trip is reported under 4.6 instead.

**Runtime floors** (T0) split start-up from compile work:
- `node -e 0`;
- `node -e "require('<overpy entry>')"`, which loads OverPy's code without compiling;
- the OSTW harness `noop` (the .NET runtime only) and a `noop` after `LoadData` (OSTW's data
  loaded, no compile);
- `wright --version`;
- `overrust --version`, plus `overrust compile` of an empty file.

**Harness validation.** OSTW's own `Deltinteger.exe FILE` is timed on `trivial` and
`rules100`, with Enter on stdin and the clipboard write included. Its difference from the
harness is reported. The harness runs as its apphost (`OstwHarness.exe`), not as
`dotnet x.dll`. Its source and build settings are in `bench/ostw-harness`.

**Same work in every timed run.** Every timed run's exit code is checked and its stdout is
hashed (streamed to a hash, not stored). A run whose hash differs from the analysed output,
or that fails, invalidates the cell. A tool whose output is not deterministic shows this as a
finding, and the cell is reported as "varies". Time must rise with program size within a
series; a reversal is investigated and explained in the report before publication.
`wk-nc` is checked to compile on every run: its `--trace` must show a provider span on each
run.

**Order, noise and environment.**
- **Interleaved rounds.** In each round, every (configuration, workload) cell runs once, in an
  order shuffled by a recorded seed. The 5 warm-up rounds are timed and kept: warm-up round 1
  is reported as "first run in this session", the closest available to cold.
- **Rounds per tier.** 30 timed rounds for T0-T3, 20 for T4 (labelled "indicative" where the
  CI is wider than 10%).
- **Pinning.** The harness pins itself and its children to the P-cores, computed from
  `GetLogicalProcessorInformationEx`. One unpinned pass covers every T0 and T1 workload for
  every tool. Where a tool's pinned/unpinned ratio moves by more than 5%, that tool's
  headline uses the unpinned number.
- **Background load.** System-wide CPU load is sampled before each round. Rounds with more
  than 15% busy time are kept and flagged. The headline is computed both with and without
  them, and a conclusion that changes between the two is reported as not robust.
- **OS cold not measured.** A cold OS file cache (reboot or standby-list purge) would need
  administrator rights and a system change, so it is not measured.
- **Antivirus.** Defender's real-time state is recorded per pass. Defender scans per file
  loaded, which costs a tool that loads many files more than one that loads a single exe;
  the `require` and `LoadData` floors show that part. No exclusion is added without the
  owner's decision.

**Statistics.**
- Each cell reports its median with a 95% CI from the exact order statistics of the median
  (distribution-free), plus its minimum.
- Pairwise comparisons pair samples by round: the ratio is taken within each round, and the
  report gives the median of those ratios with a 95% CI (round bootstrap, 10,000 resamples,
  BCa).
- A win or loss is declared only if, **in both passes**, the CI excludes 1.0, the difference
  is above 5% and above 1 ms (time) or 1 MB (memory), and its two-sided Wilcoxon signed-rank
  p on the per-round log ratios survives Holm correction across
  all comparisons of that table. Otherwise the report says "no measurable difference".
- **Passes.** Two full passes, A and B, run at least one hour apart. Both are published, and
  a conclusion needs both to agree.

### 4.2 Memory

The peak committed memory of the whole process tree (a job object) is the cross-tool figure,
because WrightKit's work happens in a child process. The main process's peak working set is
shown only per tool. There are 5 runs per cell; the median and the maximum are reported. The
warm path's memory is reported as each server's or process's peak working set after the
measured requests.

### 4.3 Generated code

Measured for every output:
- elements;
- rules, conditions and actions;
- global and player variables used;
- subroutines;
- maximum expression and block depth;
- bytes;
- **headroom** against the game limits (elements 32,768; variables per scope; subroutines),
  with a "pasteable" yes/no.

Element counts come from `bench/wsstats.py`, which is OverRust's analyser. It was checked in
game on OverRust's text and agrees with OverPy's own counter on OverPy's text. Next to it
every table shows two independent counts: `wright analyze` and the tool's own count (OverPy
`nbElements`; OSTW's, known to be inaccurate, #375). Any cell where wsstats and
`wright analyze` differ by more than 1% is flagged, and the cause is identified before
publication. The cost model has been confirmed in game only for OverRust's text style. Until
competitor outputs are pasted in game, element tables say so. A short sitting that pastes
two outputs per competitor and reads Script Diagnostics would close that gap; it is
requested only if a conclusion depends on it.

Cross-tool tables show absolute numbers and the ratio to the best tool on that workload.

### 4.4 Validity and compatibility

- Output validity is checked by `wright check --kind workshop` (independent) and by OverRust's
  importer (`overrust stats FILE.ow --no-opt`, not independent, labelled).
- Corpus compile success is reported for `opy`, `wk` and `or`. Each failure is classified from
  the tool's own message: unsupported syntax, JavaScript `__script__`/hooks (OverRust needs
  `--allow-scripts`; reported both ways), element limit, crash, timeout (120 s). Failures are
  counted against the tool.
- Behaviour is compared with OverPy's output by `overrust compare` in every simulated world,
  reported as "no difference seen in N worlds", with the share of programs the simulator
  could run.
- Cross-ingest: whether each tool reads the others' Workshop text (OverRust `.ow` import,
  `wright --kind workshop`).

### 4.5 Runtime behaviour (appendix, OverRust's model)

Server cost cannot be measured outside the game. As an appendix, never beside the element
tables:
- simulated work from `overrust cost --scenario full` (actions and values per second) for each
  output;
- the number of fidelity-ledger entries each run relies on;
- the number of constructs the simulator does not support.

The OverRust optimiser was tuned against this model, so the appendix says the model favours
OverRust by construction. No server-load conclusion is drawn.

### 4.6 Developer experience (requested by Session 1)

- Cold `overrust check` time and peak memory on `rules1000`, `koth`, and the largest corpus
  program (`.opy`).
- LSP diagnostics latency with one scripted stdio client:
  - `initialize`, then `didOpen` to the first `publishDiagnostics`;
  - a meaningful edit (a numeric literal changed) to the next `publishDiagnostics`, median of
    30 edits;
  - the server's peak working set.
- The servers measured are OverRust (`overrust lsp`), WrightKit (`wright-lsp`, labelled
  "WrightKit LSP (OverPy language)", not OverPy) and OSTW's language server, started with the
  initialisation options its extension documents. A server that cannot be driven headless is
  reported as "not measured", not as a loss.
- OverRust's server waits a fixed 120 ms after a document's last change before it compiles
  for diagnostics (a documented debounce for typists). Its edit latency therefore includes
  that wait; the others' scheduling is not documented and is included as it is.
- The `overrust mcp` `overrust_compile` round trip on the same files.

## 5. What cannot be compared, decided in advance

- OSTW does not read OverPy, and the corpus has no OSTW projects. OSTW is measured on T0-T3
  only.
- Language-feature parity. A program that one language cannot express idiomatically is not
  forced into the others. Workarounds are listed (for example OverPy's declared loop counter
  and its globals in place of locals).
- In-game server load for any tool. Editor UX beyond latency and memory.
- Whole-project features (packages, tests, debugger, simulator, decompiler, locales) appear as
  a feature matrix from documentation and `--help`, not scored.

## 6. Evidence and reproduction

- Code: `bench/p3/` and `bench/ostw-harness/` on branch `phase3/bench`.
- Raw data, under `C:/OverRust-durable/evidence/phase3-bench/<pass>/`:
  - one JSONL file per phase (`verify`, `equiv`, `time-*`, `mem`, `warm`, `dx`): every
    sample, including warm-up, with exit code, output hash and round load;
  - `env.json`:
    - machine: CPU, OS, power plan, Defender state;
    - SHA-256 of every binary, DLL and `node_modules` tree measured, and npm integrity;
    - the release queries proving each version was the latest on the day;
  - `outputs/`: every generated `.ow`;
  - `MANIFEST.sha256`, which seals the folder.
- Competitor outputs on the corpus stay out of Git.
- Reproduce:
  - `python bench/p3/setup3.py` (verified downloads);
  - `python bench/p3/bench3.py PHASE --pass A` for `env`, `verify --corpus`, `equiv --corpus`,
    `time --tier T0,T1`, `time --tier T2,T3`, `time --tier T0,T1 --unpinned`, `corpus-time`,
    `mem`, `warm --corpus`, `dx`, then `seal` (the order used is in `RUNBOOK.md`);
  - `python bench/p3/report3.py --pass A --pass B`.

## 7. Pre-registered decisions

- Headline configurations are `or`, `opy`, `wk` and `ostw` (defaults); the best-effort
  configurations are `or-size`, `opy-size`, `wk-size` and `ostw-best`. Both sets are shown.
- Headline workloads: T4/T5 for code size; T1/T3 and T4 for time; T0 for start-up.
- Win, loss and no difference follow 4.1. They are stated per workload family, never as a
  single overall score.
- Flagged rounds: 4.1. Pass disagreement: no conclusion.

## 8. Changes after the first independent review

The review found 4 critical, 7 high, 9 medium and 4 low issues. Every critical and high
issue is addressed above:
- C1: independent counts and checkers are shown in every table, and "equivalent" became
  "no difference seen";
- C2: in-game confirmation is limited to OverRust's text, and the tables say so;
- C3: probes now include the competitors' own documented optimisations, the corpus is the
  headline, and there is no tally;
- C4: a warm headline of equal weight, runtime floors, and harness validation through the
  apphost;
- H1: only `or` is ranked;
- H2: an options appendix with citations;
- H3: workloads frozen, and a mismatch log;
- H4: a fixed selection rule, and failures count;
- H5: timer boundaries listed, with external measures;
- H6: output hashed and exit codes checked on every timed run, plus monotonicity and cache
  checks;
- H7: methodology frozen before the first run, and two passes must agree.

Medium items: M1, paired BCa and Holm; M2, floors and Defender state; M3, unpinned control on
every T0/T1 workload; M4, `--no-opt` kept per tool; M5, headroom and "pasteable"; M6, "not
measured" labels; M7, lockfile and hashes; M8, WrightKit's default is its cached run; M9,
timed warm-up.

## 9. Changes made while building the harness (before the first timed run)

- T4 exclusions (section 3): OverPy's own repository and byte-identical duplicates, 121 main
  files becoming 65. OverRust's own corpus compile results (17 of the 65 fail without
  `--allow-scripts`) were seen while validating `or-inproc`, after this rule was written; no
  competitor had run on the corpus.
- OverRust's warm path is the in-process library harness, not `overrust mcp` (4.1).
- Holm correction uses Wilcoxon signed-rank p-values (4.1).
- WrightKit has no warm CLI path: its run cache stores element costs, not output (4.1).
- `wright analyze` and `wright check` take no `--no-cache` flag; they run with WrightKit's
  defaults.
- OverPy's size mode was found to use type coercions (documented) and Null for White colours
  (seen). Two code-size-only configurations are added: `opy-size-strict` and `wk-size-strict`,
  the size directives plus `#!optimizeStrict`. Behaviour is reported in four levels: `same`,
  `same up to Null/False/0 coercion`, `same up to coercion and Null for White`, and `differs`.
- Every output is checked against the game's limits (32,768 elements, 128 global and 128
  player variables, 128 subroutines) and marked "not pasteable" when over. OSTW's `rules1000`
  output uses 172 global variables.
- `wright check` cannot parse three OSTW outputs, because of its own parser limits (its
  messages are logged). Those are reported as "not checked independently", not as invalid.
- wsstats and `wright analyze` differ on one construct only: `Current Array Element.<player
  variable>` (2 elements against 1). Cells affected by more than 1% are flagged with this
  cause. Which count is right is an open in-game question (evidence
  `research/harness-findings.md`).

## 10. Changes after the independent review of the harness code (before the first timed run)

The review (no statistics defects found; 3 high, 6 medium, 2 low findings) led to:
- Equivalence: every level is decided in all four `compare` worlds. The coercion levels compare
  both outputs after the same rewrite (Null and False to 0, True to 1, and for the last level
  White to 0), applied only to standalone values outside strings. "Not run" is reported when
  the simulator cannot run an output. "Same in compare; trace text differs" is its own level.
  Player variables are not compared (stated in the table).
- Run validity: a timed cell with any failed run or any output-hash mismatch, warm-up
  included, is shown as INVALID and gets no verdict. A timing phase refuses to start if any
  cell lacks a verified hash, and refuses to append to an earlier file.
- Every timed run is in a kill-on-close job, so a timeout ends the whole process tree. The job
  peak commit was validated: a 200 MB parent plus a 300 MB child gives 516 MB.
- Background load is measured per logical CPU in the pinned set, over 1 s before each round.
  A round is flagged when the mean is above 15% or any one CPU is above 50%.
- Seeds differ per pass and phase (CRC-32 of "pass:phase"), and each is recorded.
- The report labels a cell indicative (`~`) when its CI is wider than 10% of the median. It
  lists monotonicity reversals and applies the unpinned rule (section "Pinning control").
- LSP: edits alternate between adding a syntax error at the end of the file and removing it.
  Each edit is timed to the first `publishDiagnostics` for that document (version-checked when
  the server sends one) whose error count shows the change, with stale messages drained
  first. OSTW's server reports no diagnostic at error severity, even for a syntax error, so
  for OSTW the criterion is the first publish after the change (recorded per row).
- `overrust check` and MCP get 3 warm-up runs, and failed runs are reported, not timed.
- OSTW harness validation (`hval` phase) is implemented. A first look showed OSTW's own exe
  about 8% faster than the harness on `rules100` and about equal on `trivial`. Where the exe is
  faster by more than 5% in both passes, OSTW's cold CLI headline uses the exe's time, which is
  the more favourable number for OSTW.
- Warm-path CIs come from consecutive runs in one process. They are descriptive only (the
  runs are autocorrelated), and the warm comparison stays a factor-of-two view (4.1).
- Corpus failures are classified from each tool's own message. WrightKit writes its
  diagnostics to stdout, so they are read from the saved output. Compile success is reported
  on all 65 programs and on the 48 that OverPy, the language's reference compiler, compiles.
  The other 17 are mostly modules that need a parent file or a missing include.

## 11. Changes after both timed passes (2026-12-12)

- Both passes produced byte-identical outputs (1175 of 1175 verify hashes equal, all
  deterministic), so code size, variables and behaviour are reported once, from pass A. Every
  measurement (time, memory, warm, developer experience) is reported for each pass.
- LSP edit criterion. In both passes `wright-lsp` on the largest corpus program was reported as
  "not measured" after a 60 s timeout. An untimed probe showed the cause was the harness, not
  the server: `wright-lsp` reports one syntax error at a time, the program opens with one error,
  so appending a second never raised the error count the probe waited for (the count stays 1;
  only the error's line moves). The probe now uses the error count only for files that open
  without errors. Otherwise it waits for the first publish for the edited document version
  (criterion `version`), which is exact when the server sends versions. Without versions it
  reports "not measured". The criterion is shown per row.
- Rows were not rewritten. The language-server measurement on that program alone was rerun
  twice after the passes (`dx-lsp` phase, runs `S1` and `S2`, on the same idle machine, pinned
  as in `dx`), for both OverRust and WrightKit. The report shows the rerun beside the original
  rows. The other LSP rows opened without errors and are unaffected.
- LSP rows are labelled by workload name (the corpus program's id), not by directory.
- OSTW harness validation held in both passes (`rules100`: the exe is 7.5% and 8.1% faster;
  `trivial`: no measurable difference). As section 10 says, OSTW's cold CLI headline uses the
  exe's time where measured; no OverRust-against-OSTW verdict changes.
