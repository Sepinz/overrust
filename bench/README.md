# OverRust benchmark suite

Compares OverRust with the three existing Overwatch Workshop compilers:

| tool | version | how it is run |
|---|---|---|
| OverRust | `target/release/overrust.exe` (snapshot per run) | `overrust compile in.ovr -o out.ow -q` |
| OverPy | 9.7.21 (npm `overpy`), Node | `node cli.js compile -i in.opy -o out.ow`; in-process via the JS API (`bench/overpy_inproc.js`) |
| WrightKit | `wright` 0.50.0 + `opy-provider` 0.4.15 (Rust) | `wright compile --kind opy --opy-provider opy-provider.exe in.opy -o out.ow --force` (same `.opy` source as OverPy) |
| OSTW | v3.5.0 win-x64, .NET 8 | `bench/ostw-harness` (C# driver over the released `Deltinteger.dll`) |

Two kinds of results are produced and kept apart:

* **(a) compiler performance**: wall time per CLI invocation (start-up vs per-rule cost),
  in-process compile time, peak memory;
* **(b) generated-code efficiency**: element count, rules/conditions/actions, variables,
  nesting depth and size of the emitted Workshop text, all measured by one independent
  analyser (`bench/wsstats.py`) applied identically to every tool's output.

Latest results: [`results/`](results/).

## Reproduce

Prerequisites (Windows 11 x64): Python 3.10+, Node.js + npm, the .NET SDK (8 or newer) with
the .NET 8 runtime, Rust (to build OverRust).

```sh
cargo build --release -p overrust-cli          # OverRust
python bench/setup_competitors.py              # OverPy, WrightKit, OSTW -> bench/competitors/
python bench/gen_workloads.py                  # bench/gen/{trivial,rules10,rules100,rules1000}
python bench/run.py                            # -> bench/results/<date>.md, bench/out/results.json
```

`python bench/validate_wsstats.py` checks the analyser against `overrust stats` (it must print
`all match`). `python bench/run.py --report-only` rebuilds the Markdown report from
`bench/out/results.json`; a hand-written `results/<date>.notes.md`, if present, is included as
its "Analysis" section. `python bench/run.py --quick` does a 3-run smoke test; `--tools` and `--workloads` select a
subset (`--tools overrust,overpy --workloads koth`). Generated sources are in `bench/gen/`
and all compiler outputs in `bench/out/<tool>/<workload>.ow` (both git-ignored).

`setup_competitors.py` installs only from official sources: the npm registry (`overpy`), the
GitHub releases of `wrightkit/wright`, `wrightkit/opy-rs` and
`ItsDeltin/Overwatch-Script-To-Workshop`. Archives are verified by SHA-256 (WrightKit
publishes `.sha256` files; for OSTW, which publishes none, the sum recorded at first download
is in `ostw-harness/ostw-v3.5.0-win-x64.sha256`). No competitor source code is in this
repository; the competitors are used as black-box binaries.

Notes on running the competitors headless:

* **OverPy**: `overpy -V` crashes in 9.7.21 (`Cannot find module '../package.json'`), so
  the version is read from the package's `package.json`.
* **WrightKit**: without `--opy-provider`, `wright` downloads the provider into
  `%APPDATA%\wright\providers` on first use. The harness passes the pinned provider from
  `bench/competitors/` explicitly. `cargo install opy-cli` (the standalone Rust OverPy CLI)
  fails to build on this machine (a dependency needs libclang), so `wright` + the released
  provider binary is used instead; it is the same opy-rs compiler.
* **OSTW**: `Deltinteger.exe file.del` prints diagnostics, waits for Enter and writes the
  result to the clipboard. `bench/ostw-harness` instead calls the public API
  (`LoadData.LoadFromFileSystem()`, `new DeltinScript(new TranslateSettings(uri))`,
  `.WorkshopCode`) and writes the text to a file. Its `bench` mode times warm in-process
  compiles. Build: `dotnet build -c Release bench/ostw-harness` (outputs to
  `bench/competitors/ostw-harness-bin/`).

Timing note: in timed runs every tool writes the program to stdout, which is discarded. The
analysed `.ow` file comes from a separate, untimed run. Writing a fresh small output file
added 10-35 ms of content-dependent file-system/antivirus latency on the reference machine,
which would have distorted the start-up numbers. OverRust is benchmarked as a snapshot copy
(`bench/out/tools/overrust.exe`), and it runs with default flags and with
`--experimental all` (every optimisation still waiting on an in-game measurement:
`outline` and `condition-order`, whose behaviour holds but whose server cost is not yet
priced).

## Files

| file | purpose |
|---|---|
| `gen_workloads.py` | emits equivalent `.ovr` / `.opy` / `.del` programs at 10, 100, 1000 rules, plus a one-rule `trivial` program for start-up cost |
| `modes/koth/koth.{ovr,opy,del}` | hand-written King of the Hill mode (moving hill, capture progress, scoring, HUDs, effects, icons, kill streaks, leaderboard, overtime) in all three languages |
| `wsstats.py` | independent Workshop-text analyser (element cost model, counts, variables, depth) |
| `run.py` | runs everything, writes `results/<date>.md` and `out/results.json` |
| `validate_wsstats.py` | compares wsstats with `overrust stats` on all OverRust outputs |
| `simbench_report.py` | summarises a simulator benchmark TSV (the ignored test `crates/overrust-cli/tests/sim_bench.rs`: every corpus program in every standard scenario, timed, with an outcome fingerprint) as `results/sim-<date>.md`, optionally against a baseline TSV; exits 1 if any outcome differs |
| `wright_check.py` | runs `wright check` on every test and benchmark program compiled with `--portable` |
| `overpy_inproc.js` | OverPy JS-API timing loop |
| `ostw-harness/` | C# driver for OSTW |
| `setup_competitors.py` | installs competitors into `competitors/` |

## Workloads

`rules<N>` contains N rules, rule k using template `k % 6`, plus 4 shared subroutines:

| # | template | covers |
|---|---|---|
| 0 | Score | global rule, 2 conditions, if / else if / else, `+=`/`-=`, wait |
| 1 | Kills | player rule, 2 conditions, string formatting with 2 values, wait |
| 2 | Rank | filtered array with a two-part predicate, sorted array, first element, write to another player's variable |
| 3 | Loop | counted `for` writing array elements, `while` with wait |
| 4 | Respawn | player-died rule, subroutine call (1 of 4), `max()` |
| 5 | Hurt | took-damage rule, event-value condition, if/else with `!` button check, heal |

`koth` is about 300 lines per language, 20 rules, 2 subroutines.

### Equivalence and deviations

The programs express the same rules, conditions and actions in each language's idiomatic
form. Unavoidable deviations:

* OverPy needs a declared global for a `for` loop counter (`globalvar i`); OverRust and OSTW
  allocate one. In `koth`, OverPy also iterates the leaderboard with
  `for i in range(len(iter))` over a declared array variable because it has no
  `for x in array` (OverPy issue #483); OverRust (`for p in arr`) and OSTW (`foreach`)
  generate the equivalent loop themselves.
* Subroutines write the event player's variables: OverRust infers the scope
  (`#[subroutine(player)]`), OverPy and OSTW use `eventPlayer.x` / `EventPlayer().x`.
* No variable has an initialiser, so no tool emits initialisation rules.
* Helper functions: OverRust inlines `fn`s, OverPy uses `#!define` macros, OSTW uses macros
  (`Number TeamNumber(Player p): ...;`). All three inline the expression.
* OSTW's `foreach` re-evaluates the filtered array at each use instead of storing it; this
  is OSTW's normal lowering and is equivalent here (the loop does not wait).
* At 1000 rules every template appears ~167 times; the element total exceeds the Workshop's
  32,768 limit for some tools. It is a compiler stress test, not a pasteable mode.

Semantic equivalence was checked by reading the emitted Workshop text of every template and
of `koth` side by side, not by running it in game.

## The analyser (`wsstats.py`)

`wsstats.py` parses Workshop text in both dialects the tools emit: C-style
(`Global.x += 1`, `a && b`, `c ? a : b`, `x[i]`) as written by OverRust, and the function
form (`Modify Global Variable(x, Add, 1)`, `Compare(a, >, b)`, `Global Variable(x)`,
`Value In Array(a, i)`, `Player Variable(p, x)`) as written by OverPy, WrightKit and OSTW.
Both are normalised to one tree, so equivalent code costs the same in either form. It skips
`settings`, `//` and `/* */` comments and comment strings before actions. Disabled rules,
conditions and actions count in full, as the game counts them.

Cost model: docs/research/workshop.md section 2.1 (rule, action, value = 1; number = 2;
custom string = value + text + 3 argument slots; `Global.x` = 2; `p.x` = 2 + p;
`Array`/`Evaluate Once` +1; a game `String(..)` +1; Workshop Setting Integer/Real -3, Combo -2; each top-level
argument of an action or condition costs 1 less). Two refinements were needed and are
documented in the docstring: a `Compare` *value* counts its operator (like the `Add` operation
in `Modify ... Variable`), and the bare team constants `All Teams` / `Team 1` / `Team 2` count
as a Team value plus a constant (2), like `Hero(Ana)`. The rule "each pair of hero literals
adds 1" is not modelled: `overrust stats` models it (check E1), so on a program with several hero
constants in one action `overrust stats` is higher (0.196% over the 222 OverPy-corpus outputs and
the 222 OverRust outputs of the same programs, by the same share for both tools).

**Validation.** On every OverRust output (the compiler test cases, each generated template,
`koth`, `rules10..1000`) the wsstats total equals `overrust stats` (and, since Phase III, `overrust stats` of
the compiled `.ow` itself, which reports the text as written: before that fix a `.ow` was recompiled and
counted again, see `docs/qualification/errata-stats-as-written.md`). Before the two
refinements above there were differences of 1-3 elements per rule, traced to exactly those
two points. On OverPy outputs wsstats equals OverPy's self-reported `nbElements`. OSTW's
self-reported count is higher than wsstats (it is known to be inaccurate, OSTW issue #375),
and `wright analyze` uses its own, slightly different model; both are shown in the results
only as cross-checks. `wright check --kind workshop` (an independent parser) is also run on
every output.

The model has been checked against the game's own editor: all six calibration pastes and
all 15 golden outputs counted exactly what it predicts (`verify/observed.txt`). The benchmark
workloads contain no disabled code. Comparisons between tools are meaningful because the
same model is applied to all of them.

Result folders under `bench/out/` are not backed up by Git. Copy any a report
cites into the evidence store on the day: `python bench/backup.py --evidence DIR`
(see [docs/backups.md](../docs/backups.md)).
