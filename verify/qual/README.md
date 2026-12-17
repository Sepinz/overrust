# Qualifying a build

A black-box harness for a compiler binary. It judges what compiled programs say and do, against the
docs and against results worked out beforehand, never against how the compiler is built. It exists
because three review rounds of the `left` rule work each found, by hand, faults the test suite passed.

    python -I verify/qual/run.py --exe PATH                 # fast, under 2 minutes for a sound build
    python -I verify/qual/run.py --exe PATH --deep          # see "Run times"
    python -I verify/qual/run.py --exe PATH --check left --seeds 300 --start 1000
    python -I verify/qual/run.py --exe PATH --check left --case run/player/25      # one case again
    python -I verify/qual/run.py --self-test                # the harness's own tests, no compiler

Python's standard library only. At most 6 processes at once, each with a time limit (6 s fast, 20 s
deep; a command that runs out is tried once more with three times as long before it counts). On Windows
a process that ran out of time but computed for less than a tenth of it is not called endless: it waited,
for a busy disk or in a deadlock, and the run fails with a harness error that says so.

## Processes

An endless compile must not outlive the run (`proc.py`, tested in `test_proc.py`). On Windows each child is
started suspended, put in a Job Object of its own that kills its whole tree, and resumed; the harness is in an
outer job, so the system kills everything when the harness dies in any way. On other systems each child
leads a session that is killed as a group, and a watchdog process does it when the harness is gone. That
half has not been run: these tests ran on Windows only. At the end a run lists what it started; a process of
a tested build still alive is killed and reported, and the exit code is 3.

A run has a time limit (`--budget`, 15 minutes fast, 2 hours deep) and so has each case (2 and 10 minutes).
One out of time ends the run: its children are killed, the stack of every busy case is written to the
summary as a harness error, the checks not reached are listed as not run, and the process exits. It prints
how far it is every minute.

| Option | |
|---|---|
| `--baseline PATH` | the released build, for what it accepted. Default: `rc5.exe` beside `--exe` (1.0.0-rc.5, since 17 December; before, `rc4.exe`). `--baseline .../rc4.exe` still compares with rc.4. Without one `sweep` is listed as not run, and the run fails |
| `--sim PATH` | the build whose simulator runs the compiled text. Default: `--exe`. Use one fixed, newer build to compare old ones: rc.4's simulator has no dummy bots, so its `left` rules never run |
| `--out DIR` | `summary.json`, `summary.txt` and a folder for each of the first 10 findings of a kind; nothing is kept of what passed. Default: under the temp folder |
| `--flags="..."` | compiler flags put last on every compile, test, check, stats and explain of `--exe` and the baseline (the compiler takes the last one given), e.g. `--flags="--experimental all"`. Write it with `=`. Checks that compare flag sets of one build (`carry`'s optimised against `--no-opt`, `known` probes with their own flags) compare less under it |
| `--check`, `--seeds`, `--start`, `--case`, `--workers`, `--no-reduce` | narrow or vary a run |
| `--memory MB` | each child's memory cap (default 2048): a Job Object limit on Windows, `RLIMIT_AS` elsewhere; a child over it fails, and that is a finding of the case |
| `--min-disk GB` | free disk wanted before the run and every 2 minutes during it (default 5): below it the run stops cleanly, as at the end of its budget |
| `--resume DIR` | go on with an interrupted run: `DIR/checkpoint.jsonl` holds every finished case (flushed every 20); those are not run again, and their findings join the report |

The exit code is 0 only when every check ran, none found anything and the harness itself had no error.
The summary keeps three things apart: new findings, known findings (a defect of `corpus.py` or a label from
`verdicts`' ablation: `KNOWN <id>`) and harness errors; notes do not fail a build.
A finding's folder has `program/`, `minimised/` when the line reducer got anywhere, `detail.txt` and
`finding.json` with the command that repeats it. Entries marked `note` are recorded and do not fail a
build: LOW findings still open, and refusals the release notes accept.

## The checks

**known** tries every finding of the three rounds and of this harness (`corpus.py`), and the guard probes P1 to P5
(each kills a compiler-source mutant nothing else did; P3 is M16's and M18's program, P4 M21's, P5 M26's). P3 to P5
hold on rc.4, rc.5, 2526f6b0 and the round builds a0489e1d, 0508e56b and 9752708e; P5 is "not run" on 27445ad3 to dec9ee20.
Cannot see: anything else.

**isolation** (1). A mode, and the same mode with tests: one, all, reversed, repeated, ignored, with other
bodies and arguments, in a file of their own, with generics, closures, traits, constants and texts the mode
does not use, and running subroutines no rule runs. The compiled text must be the same bytes, and so must
the messages about the mode, `stats`, `explain`, `cost` and the source map. Tests with one right answer must pass.
Cannot see: a test changing a mode in the same way as the mode without it (both are the build's own output);
a message about a test that should not be there.

**carry** (1). What a test says of an expression must not be taken as known in the mode. The mode asks about `Any`
values that are no Bools or numbers; the tests pass the same expressions through functions with typed results,
in `assert`, `!`, conditions and arguments. A second family has repeated pieces of equal worth, where a choice
between ties shows anything a test shifts. Every set of flags. Where the text differs, both are simulated, so
a finding says whether the mode also *does* something else.
Without tests, each mode is also run optimised and with `--no-opt`: a function that declares an `Any` a Bool
must not let `!!x` become `x` (R5-2).
Cannot see: other things a pass might learn from a test (a range, a constant, a purity) unless the text moves.

**tested** (1). A test passes or fails on the mode that ships. The mode of `carry` is compiled alone and
simulated; a test asserts its settled numbers after saying things of the mode's own expressions through
typed functions, and a control test asserts them without. The control must pass (or the case is a note: the
test world is not the simulator's), and then so must the other (R5-1, falsepass).
Cannot see: values that are not numbers; tests with their own players, events or seeds.

**packages** (1). Trees of an app, a library, a library of the library and a package of test helpers, with
tests in each alone and in all. Text, messages, reports and source map of the app stay the same.
Cannot see: Git dependencies, versions, more than three levels.

**termination** (2). `check`, `compile`, `test`, `simulate`, `cost`, `stats`, `analyze`, `explain` and the
language server (open, edit, symbols, hover, close, shut down) on programs round the endless compile of
round 3. A refusal is fine here.
Cannot see: slow but finite work under the limit; an editor session of more than one edit and one file.

**equivalence** (3). Random subroutines (free, methods, associated, trait, generic, closures, recursion,
waits, two files) called from every kind of caller. The expected numbers come from a small evaluator
(`lang.py`), written into the program, which counts right and wrong itself. The inlined form must be right
too. The text is searched for storage on a leaver, player variables where there is no player, live arguments
shared between players, undeclared names and limits.
Cannot see: returns inside loops; subroutines that return structs, options or arrays; `#[each]` rules as
callers; vectors and strings as values; anything where the simulator and the game differ.

**live**. HUD, effect and chase arguments that keep being read, by text, and a chase by its final value.
Cannot see: what a HUD shows; that is judged from the text only.

**order**. Calls with three or four parameters, one or two of them required and the rest defaulted to a
constant, to `acc` or to `tick(c)` (which adds to `acc` and returns it); arguments given by position, then by
name in a random order, as `acc`, `acc * 2 + c` or `tick(c)`. Plain functions, subroutines and associated
functions. A Python model applies the agreed rule (given arguments left to right as written, then the missing
defaults in parameter order; a default changes no value taken before it) and the simulator's values of every
parameter and of `acc` must match (N6, N6b).
Cannot see: defaults that read other parameters, methods on values, calls in conditions, texts or player rules.

**left** (4). The programs of `equivalence` with a `left` rule, run with bots that leave, and every other
rule's text with and without the `left` rule. Compiler-made names are blanked, scope and arithmetic are not.
Cannot see: a wrong slot shared by two compiler-made names in the text comparison (the results would show it);
`--goal size` and outlining, whose shared pieces may rightly change; number arguments, kept out because the
docs let them specialise a subroutine.

**released** (5). One odd call in 24 places among noticed calls with another number, and `left` rules with
loops and locals of their own.

**budgets** (6). Programs at and beyond 128 globals, player variables and subroutines, with locals, with the
copies `left` rules, initialisers and tests need; 32,768 elements, 1,000 array elements, 64 copies, titles of
128. Random programs filled to exactly 128 must compile and still be right. What rc.4 accepted and the build
refuses is listed with the build's reason.
Cannot see: the element count is the build's own (`stats`), not the game's.

**determinism** (7). The same bytes, messages and source map, again, in another folder, from another working
directory and by an absolute path. Cannot see: another machine or system.

**sweep** (8). Every tracked `.ovr` and docs block, rc.4 against the build. New refusals and changed texts need
a documented reason (`REFUSED`, `why_changed`); a change by the optimiser counts only if the texts without it
agree and both end with the same values. The lists are in `summary.json` under `notes`.
A text that differs before the optimiser too is accepted only when both end with the same values, and is listed
as "lowered otherwise".
Cannot see: programs outside the repository. The reasons are patterns: one may excuse a second change beside it.

What the docs leave open is recorded, not judged: a `#[subroutine]`, global or player variable that only tests
use is in the compiled mode, in every build tried.

**pkggraph** (I1 over package graphs, `pkggraph.py`). Projects of 2 to 4 packages: a chain app -> tk -> kit, a
diamond, one package two others depend on, a single dependency, packages importing std. Each package draws from
globals with and without initial values, player variables, subroutines, rules, structs, traits, inherent impls and
`impl Trait for X` with X Number, Vector, a std struct (`std::round::Round`), its own struct or another package's, methods on `self` or `&mut self`
named like the mode's (`get`) or not. The mode names a seeded subset of its dependencies, none to all. Oracle:
`compile` with the unused dependencies taken out of `overrust.toml` and their folders deleted, then with them
declared: the same bytes; an error on one side only is a finding. Each finding is tried on rc.4: one rc.4 has too is
known (N8b for text, N10 for E0303, else `rc.4 too`), one it lacks is new. The three round-10 repros (`fails`,
`differs`, `std-type`) and `visible-costly` (a visible impl that names its package's global and subroutine,
mutant M17) are seeded cases. A program both sides refuse is counted by the code of the
side without the unused packages (`pkggraph: both refuse E0xxx`, one example kept under `out/pkggraph/refused/`);
since 17 December the generator gives a shared method name on a built-in or std type to one reached package only,
so none is refused both ways (it was 17 of 159, all E0303, the language's own rule); then pairwise rows in fast (33), 3-wise in deep. Cannot see: Git dependencies,
more than four packages, the order of dependencies in `overrust.toml`.

A second oracle in `pkggraph` (since 17 December, for gaps G-M16 and G-M18): the dimension `calls` gives an unused
direct dependency (or, when the mode uses them all, one more declared for it, `tu`) a trait impl for Number,
`fn {name}u(self) -> Number { return self + K; }`, and a second form of the mode calls it by method syntax
(`p = 3.tku();`, also on a local and on `(1 + 2)`). I1 cannot judge that: without the package the mode does not
compile. So the declared project is judged alone: it must compile, and simulated (1 s, default world) `p` must be
3 + K, worked out in Python. A refusal the baseline has too is labelled `<baseline> too`; one it lacks, or a wrong
value, is new. The seeded case `fixed/calls-unused` is M16's program. Not judged (counted) when the declared
project is refused without the call too (an N10 clash). Fast: 16 of 33 rows have `calls`, 15 judged on rc.5.

**verdicts** and E0476 (since 0508e56b): a test that "does not fit on the mode" is accepted when it is true: N
needed, M left, N > M, M equal to 128 less the slots of that kind in the mode's compiled text (in the row's flags),
and `compile --test NAME --message-format json` gives E0476 with its span inside the test function. Wrong numbers,
no E0476 or a span outside are findings; "not run" still is.

## Feature programs, covering arrays and oracles

Since round 8 (a right test that uses a package the mode does not use is "not run" when that package has an
initialised global, or a rule while the mode has a subroutine) the harness also builds programs from feature
dimensions combined by a seeded covering array, not one feature at a time (`forge.py`, `cover.py`,
`forgework.py`). Every combination of two levels appears in some program (fast: 53 programs), and every
combination of three in deep, where each `--experimental` pass alone is one more level of the flags
(`cover.check` proves no combination is left out; tested in `test_qual.py`).

| Dimension | Levels |
|---|---|
| packages | none, test-only (`tk`), mode-only (`kit`), shared, nested (`kit` uses `base`) |
| what a package has | an initialised global, a rule, a `#[subroutine]`, a player variable with an initial value, a trait |
| initial values | none, global, player, through a helper function, both |
| traits | none, a provided method, a required one, a generic impl, an impl on Number |
| subroutines | none, plain, player, run by a `left` rule, by a `died` rule |
| pressure | none, or the mode filled to 0 to 3 (the margin) below the most globals, player variables, subroutines or elements it compiles with: found per program by bisection on the build under test |
| test shape | plain, waits, writes a mode global, reads one, calls a function, calls a subroutine, `element_count!()`, failing on purpose |
| shared method names | none; the mode's struct has `stop(self)` and a test names `std::timer` (whose `Countdown::stop` is `&mut self`); or the test-only package has a `&mut self` method of that name. What may write a struct local must not be decided from code only tests reach |
| flags | default, `--goal size`, `--no-opt`, `--experimental all`; deep adds each experimental pass alone |

Each program comes with what it must compute: the values of its outputs worked out in Python from the
source (`forge.py`), never from the compiler. Its tests are `right_*` (assert those values) and `wrong_*`
(off by one, or `assert(false)` for the failing shape). The oracles are checks of their own:

**verdicts** (b). Every right test passes and every wrong one fails; a right test must never be "not run".
A package with a rule has `{name}seen()`, what its rule did, and a right test reads it after `wait(1)`
(`right_tk_rule` for the test-only package, a helper whose rules only a test's build has, gap G-M21;
`right_kit_rule` for a package the mode and the tests share). Fast: 5 programs have a helper rule a test relies on.
A test-only package with an initialised player variable has `tkmarks()`, the sum over all players, read by
`right_tk_player` in a test of 2 players: 2 × (initial + 1), its `each_player` rule adding 1 (gap G-M26; 8 fast programs).
At a limit a test's build may be refused when the message says so (E0306, E0309, E0500 to E0503: round 8 accepts
it); one that says only "does not compile" is a note. A failure is labelled with a known defect by taking one
feature away at a time (packages, pressure, flags, test shape): the label is the feature whose removal makes it go
(R8-1 or R8-2 for packages, R8-3 for pressure, R7-1/R7-2 for flags, R7-3 for a test that writes, R6-3 for a std
method name; in `frozen`: R4-2a for packages, R5-3 and N8 for method names). Each of these is a right test "not
run", so only a "not run" is labelled (since 17 December): a right test that runs and fails is always new, never R8-x
because taking the packages away also takes the test away. A failure no single
feature explains is a new finding. Cannot see: a wrong label when two features together cause it (then it is
reported as new, never hidden).

**frozen** (a). `compile` gives the same bytes with and without every test, the helper and the test-only
package (also taken out of `overrust.toml`). The tests deciding whether the mode compiles at all is its own finding.
Cannot see: other reports (`isolation` compares those).

**vsrc4** (c). The mode alone, simulated in the default world (4 players) and the `bots` world (players join and
leave), gives the source's values, and the same user globals as rc.4 where rc.4 compiles it. Package globals are
compared where both builds name them alike. Cannot see: players' own variables, texts, effects.

**noopt** (d). The same, optimised against `--no-opt`. A program that fits only optimised is counted, not judged.

**diag** (e). One of: nothing, an error in the mode, an error in a test, a warning. The language server's
diagnostics for `main.ovr` (code and line) equal `check --message-format json`'s; MCP's `overrust_check` text says
the same codes and lines as `check`; MCP's `overrust_test` the same verdicts as `test` (`mcp.py` is the client).
Cannot see: hovers, quick fixes, message wording.

**repeat** (f). Three compiles of a program with its tests give the same bytes; two `test` runs the same verdicts.
Cannot see: differences that need another machine, folder or thread count.

**mutants**. Mutation of the mode, for false passes like R5-1. Each program gets a probe test that waits and
asserts every output. A mutant changes one number, operator or statement of the mode (never a test). If the
shipped mutant, simulated alone, gives the same outputs it is equivalent and skipped; otherwise the probe must fail.
A probe that still passes is a test that does not test what ships. Counts per run: killed, equivalent, stillborn.
Cannot see: mutants in packages or player rules; a probe that is itself "not run" (then `verdicts` has it).

A failing generated case is reduced before it is saved: delta debugging over top-level items (attributes stay
with their item, `overrust.toml` stays whole), then over lines (`reduce.py`).

### Compiler-source mutation

`mutate_src.py --tree DIR [--baseline rc5.exe]` makes 27 targeted faults in the test-build and isolation code of a
scratch worktree (`lower/testing.rs`, `lower/scan.rs`, `lib.rs` `optimize_ir`, the mode tree and E0476's place,
`packages.rs` `prune` and its visible impls, the not-run comparison `mode_differs` and its caller, `stitch.rs`),
builds each with `-j 4` (release, no LTO, incremental) and runs `known`, `verdicts`, `frozen`, `vsrc4`, `pkggraph`
and `packages`. A mutant is killed when some case has a finding the unmutated build does not have there; a case the
harness itself crashes on is listed apart (never a kill). Each build and run is one process tree, killed whole at
its time limit, and no mutant starts with less than 5 GB free. `--unit SECONDS` also runs the workspace's own tests
(`cargo test --release -j 4 --workspace`) on the unmutated tree and each mutant; `--no-harness` runs only those.
The baseline defaults to rc.5 (`C:/OverRust-durable/bin/left-rounds/rc5.exe`).

On 2526f6b0 (the 1.0.0-rc.5 release code), 17 December, `--seeds 30`, baseline rc.5: **18 of 27 killed** (M26 once
`right_tk_player` and P5 were added, see below). The unmutated reference has 7 finding kinds, all known: N2, R8-3c
and N8b in `known`; N8b (`fixed/differs`) and N10 in three generated rows (0/7, 0/9, 0/13) in `pkggraph`. rc.5's run
had N10 in one row: the `calls` dimension reshuffled the covering array. Rows 0/9 and 0/13 are N10's class with
one of the two packages used (both give a built-in type `get`: E0303); rc.4 refuses them the same way.
Evidence: `phase3-qual/gaps-2026-12-17/` in the durable evidence folder (rc.5's: `phase3-sim/rc5-final/mutants/`).

| | Mutant | 9752708e (rc.5 run) | 2526f6b0 (17 Dec, 30 seeds) | workspace tests |
|---|---|---|---|---|
| M1 | the not-run comparison ignores a test build with fewer rules | survived (guard only) | survived (guard only) | killed: `untested.rs` `mode_differs_catches_every_planted_difference` |
| M2 | the not-run comparison compares only the number of rules | survived (guard only) | survived (guard only) | killed: the same, and the CLI's `testing::tests::a_build_that_changes_the_mode_is_not_run` |
| M3 | the not-run guard off | survived (guard only) | survived (guard only) | killed: the CLI's `a_build_that_changes_the_mode_is_not_run` |
| M4 | the first test-only package shapes the mode | survived (equivalent since 56bfc568) | survived (equivalent) | pass |
| M5 | tests' bodies count in the mode's decisions in a test build | survived (equivalent since 56bfc568) | survived (equivalent) | pass |
| M6 | test bodies scanned with the mode's | survived (equivalent since 56bfc568) | survived (equivalent; see below) | pass |
| M7 | the test rule optimised with the mode (`mode_rules` not set) | killed: known R7-1..R7-4, verdicts | killed (22): known, verdicts | |
| M8 | `optimize_ir` keeps the test's rules in the mode's passes for a mode of one rule | survived (equivalent since 56bfc568) | survived (equivalent) | pass |
| M9 | `compile`'s mode keeps the test-only packages | killed: frozen, known, verdicts | killed (23): frozen, known, verdicts | |
| M10 | `compile`'s mode keeps the tests | killed: frozen, known, packages, verdicts | killed (69): frozen, known, packages, verdicts | |
| M11 | `prune` keeps unused package subroutines | killed: packages | killed (38): packages, pkggraph | |
| M12 | tests checked in `compile` leave their rules | survived (equivalent) | survived (equivalent) | pass |
| M13 | the not-run comparison ignores the mode's variables and subroutines | survived (guard only) | survived (guard only) | killed: `mode_differs_catches_every_planted_difference` |
| M14 | a visible impl whatever its type (`can_have` always true) | killed: known R10-1, R10-2, pkggraph | killed (7): known, pkggraph | |
| M15 | `used[q]` dropped: an impl for another unused package's type is visible | killed: known R10-1, R10-2, pkggraph | killed (7): known, pkggraph | |
| M16 | an impl for a built-in type is not visible | survived: **gap** | **killed (17): known P3, pkggraph `calls` (15 generated rows and `fixed/calls-unused`)** | |
| M17 | globals, variables, rules, subroutines kept through a visible impl | killed: pkggraph `fixed/visible-costly` | killed (1): pkggraph `fixed/visible-costly` | |
| M18 | visible impls not kept at all | survived: **gap** | **killed (18): known P3, pkggraph `calls`** | |
| M19 | an unused package keeps its functions, types and impls (N8's class) | killed: frozen, known, pkggraph | killed (13): frozen, known, pkggraph | |
| M20 | E0476 at `Span::DUMMY`, not at the test | killed: verdicts (`fit span`) | killed (4): verdicts `fit span` | |
| M21 | a test's build leaves out the rules of packages only tests use | survived: **gap** | **killed (4): known P4, verdicts `right_tk_rule` (3 rows)** | |
| M22 | a test's declared variables never the mode's | killed: known, verdicts | killed (13): known, verdicts | |
| M23 | `stitch`: a test's own variables get the mode's taken slots, not its free ones | (new) | killed (37): known, verdicts | |
| M24 | `stitch`: a test that needs exactly the slots the mode leaves does not fit (off by one) | (new) | killed (6): known, verdicts | |
| M25 | `stitch`: initial values of globals only the test has are not moved into it | (new) | killed (3): known R8-1, verdicts | |
| M26 | `stitch`: a player variable only the test has is not seen as set (`Set Player Variable` form): its initial value is not moved | (new) | survived, a **gap**; then **killed (4): known P5, verdicts `right_tk_player` (3 rows)** | |
| M27 | `stitch`: a call of the test's copy of a subroutine goes to the mode's subroutine of that number | (new) | killed (6): known R2-1a, R4-3, R6-2, R8-3b, verdicts | |

Workspace tests (`--unit 1200 --no-harness`, release profile as the build, about 5 minutes a run): the
unmutated tree passes; they kill all four guard-only mutants (the compiler's own tests plant differences in
`mode_differs` and run the guard on hand-made builds, which no black-box program can) and none of the five
equivalent ones. Every mutant of the 27 is thus killed by the harness or by the workspace tests, except M4, M5, M6,
M8 and M12, which are equivalent.

Guard only (M1 to M3, M13): since 56bfc568 a test's build *is* the mode's text with the test's rules after it
(`stitch`), so `mode_differs` never fires on a right build; a fault in it shows only together with a fault in
`stitch` or the mode tree. Not killable by one mutant.

M4, M5, M6 and M8 change the mode's decisions *inside a test's build* (`tests_count()` is false there). On
dec9ee20 that build's mode was what the test ran, so M4 (18 `verdicts` cases), M5 and M6 were killed. Since
56bfc568 that part of the build is thrown away and the frozen `compile` text is used, so what is left is the
test's own rules, whose text never ships. M9 is now killed on its own: `compile` with the test-only packages in its
tree fails or differs (`frozen`: the tests decide whether the mode compiles). M12 stays equivalent, for the same
reason as before.

M6 came out "killed" once in the full run, by one `packages` case (`tree/17`, "tests everywhere: refused": an
`overrust.lock` with no `version = 1`) and 5 harness errors, all "waiting" (other sessions' `cargo` builds shared
the machine). Run again alone it survives with no harness error: the refusal was a lock file left half written by a
compile killed while it waited, not the mutant. M10's 35 harness errors in the same run are of the same kind; its kill
(69 finding kinds) does not depend on them.

The gaps of rc.5, closed (each program behaves rightly on rc.4, rc.5 and every round build since; the mutants get
it wrong):
- M16, M18: an unused dependency `tk` with `pub trait KT { fn zz(self) -> Number; } impl KT for Number { fn
  zz(self) -> Number { return self + 1; } }` and the mode `global o: Number; rule "r" { o = 3.zz(); }`: `Global.o = 4;`;
  the mutants refuse it (E0444). Now `known` P3 and `pkggraph`'s `calls` dimension (judged by compiling and
  simulating the declared project, against a value worked out in Python and against the baseline).
- M21: a dependency `th` with `global seen: Number; rule "th set" { seen = 7; } pub fn get() -> Number { return
  seen; }`, named only in a test: `#[test] fn t() { wait(0.5); assert_eq(th::get(), 7); }` passes; the mutant fails
  it. Now `known` P4 and `verdicts`' generated `right_tk_rule` (forge: every package with a rule has `{name}seen()`).
  `verdicts` labels only "not run" failures, so M21's failures are new findings, not R8-2.
- M26 (found by the new `stitch` mutants): a dependency `th` with `player mark: Number = 5;` and `marks()`, the sum
  over all players, named only in `#[test(players: 2)] fn t() { wait(0.5); assert_eq(th::marks(), 10); }`: passes on
  rc.4, rc.5 and 2526f6b0; the mutant gives 0. Now `known` P5 and `verdicts`' generated `right_tk_player` (forge's
  test-only package with an initialised player variable and its `each_player` rule: 2 × (initial + 1)).

### Open gaps (tracked until closed)

None. G-M16, G-M18 and G-M21, accepted for 1.0.0-rc.5 (2026-12-17), are closed on phase3/qual (17 December) by the
checks above, each shown by `mutate_src.py --only Mxx` on 2526f6b0 and by the full 30-seed run. G-M26, found the
same day, is closed the same way. A gap found later goes here: its program, the mutant, and the check it needs.

| Gap | What was unguarded | Closed by | Mutant run |
|---|---|---|---|
| G-M16 | a method of an unused package's impl for a built-in type, called in the mode | `known` P3; `pkggraph` `calls` | killed, 17 cases |
| G-M18 | visible impls of an unused package kept at all | the same | killed, 18 cases |
| G-M21 | the rules of a package only tests use, which a test relies on | `known` P4; `verdicts` `right_tk_rule` | killed, 4 cases |
| G-M26 | the initial value of a player variable only a test's package has | `known` P5; `verdicts` `right_tk_player` | killed, 4 cases |

## The release gate

    python -I verify/qual/run.py --candidate --exe PATH [--baseline rc4.exe] --out DIR

Every check, deep, four times: default flags, `--experimental all`, `--goal size`, `--no-opt` (one folder each,
rc.4 the baseline in all). Then `DIR/verdict.json` and `verdict.txt`: for each oracle what it covers and, per
mode, its cases, new findings and known defects; every new finding with its repeat command; and for every
regression entry of `corpus.py` whether it held in each mode. PASS (exit 0) is nothing found, KNOWN (1) only
known defects, which it lists, FAIL (2) anything new, a harness error or a check not run. The verdict holds no
timing. `--check` and `--seeds` narrow it for trying out, and the verdict then says NARROWED. `diag` asks the CLI
without the mode's flags, as neither server takes any.

## The detection matrix

`X`: the build has the finding and the harness reports it. `.`: the build is right. Every old build is simulated
with the newest simulator. `(note)` rows do not fail a build.

| Finding | | rc.4 | c6af4016 | 87f20f3c | 478ed004 | e9b7832f | 8ceda13a | 27445ad3 | f478721f | dec9ee20 |
|---|---|---|---|---|---|---|---|---|---|---|
| REL-a | a left rule keeps its loop counter and temporaries on the leaver | X | . | . | . | . | . | . | . | . |
| REL-b | a noticed call's number replaces an unnoticed call's argument | X | X | X | . | . | . | . | . | . |
| R1-1 | a live HUD argument becomes one global for all players | . | X | . | . | . | . | . | . | . |
| R1-2a | a left rule's local named like a subroutine moves it to globals | . | X | . | . | . | . | . | . | . |
| R1-2b | a left rule's method named like a subroutine moves it to globals | . | X | . | . | . | . | . | . | . |
| R1-2c | an unrelated type's method of the same name moves it to globals | . | X | . | . | . | . | . | . | . |
| R1-3 | a subroutine a left rule reaches through a default keeps its result on the leaver | X | X | . | . | . | . | . | . | . |
| R1-4a | no W0113 for the leaver's variable through an alias | X | X | . | . | . | . | . | . | . |
| R1-4b | no W0113 for the leaver's variable through a helper | X | X | . | . | . | . | . | . | . |
| R1-4c | no W0113 for the leaver's variable through a loop over it | X | X | . | . | . | . | . | . | . |
| R1-4d | no W0113 for the leaver's variable through set_player_var | X | X | . | . | . | . | . | . | . |
| R1-4e | no W0113 for the leaver's variable through a chase | X | X | . | . | . | . | . | . | . |
| R1-4f | no W0113 for the leaver's variable through a subroutine | X | X | . | . | . | . | . | . | . |
| R1-5 | a subroutine a global and a left rule share loses E0407 | . | X | . | . | . | . | . | . | . |
| R1-6a (note) | 118 globals and a shared subroutine with 12 locals no longer fit | . | X | X | X | X | X | X | X | X |
| R1-6b (note) | a local chased as a player variable in a shared subroutine is refused | . | X | X | X | X | X | X | X | X |
| R1-7a (note) | W0112 for a parameter not read after the wait | . | X | . | . | . | . | . | . | . |
| R1-7b (note) | W0112 for a parameter only the wait reads | . | X | . | . | . | . | . | . | . |
| R1-8 (note) | W0112 for a local of the other branch | . | X | X | X | X | X | X | X | X |
| R1-9 (note) | W0112 does not say which rule makes the subroutine a left one | X | X | X | X | X | X | X | X | X |
| R1-10 (note) | a null destroy leaves an empty `If` | . | X | X | X | X | X | X | X | X |
| R1-11 | a subroutine method only player rules run keeps its locals in globals | X | X | . | . | . | . | . | . | . |
| R1-12 | a left rule that shares a waiting subroutine breaks its other callers | . | X | . | . | . | . | . | . | . |
| R1-13 (note) | W0112 for a counter after a wait that always leaves the loop | . | X | X | X | X | X | X | X | X |
| R2-1a | a subroutine method a test also calls does not compile | . | . | X | . | . | . | . | . | . |
| R2-1b | a subroutine method a global rule runs through a method does not compile | . | . | X | . | . | . | . | . | . |
| R2-1c | a subroutine method a global initialiser runs does not compile | . | . | X | . | . | . | . | . | . |
| R2-2 | a player initialiser is not counted as a caller | . | X | X | . | . | . | . | . | . |
| R2-3 | a copy of a subroutine that keeps nothing: E0309 at 128 | . | . | X | . | . | . | . | . | . |
| R2-5 | no W0113 for an alias of the leaver that is kept | X | X | X | . | . | . | . | . | . |
| R2-6 | a false W0106 from a method of the same name | . | . | X | . | . | . | . | . | . |
| R2-7 (note) | W0112 for a radius the effect does not read again | . | . | X | X | X | X | X | X | X |
| R2-8 (note) | another argument of the left rule's changes the other rules' text | X | X | X | X | X | X | X | X | X |
| R2-9 | an initialiser's argument is lost, with a left rule calling with a number | X | X | X | . | . | . | . | . | . |
| R3-1a | endless: a test runs a subroutine that reads a bare player variable | . | . | . | X | . | . | . | . | . |
| R3-1b | endless: an initialiser reaches it through a function | . | . | . | X | . | . | . | . | . |
| R3-2a | a test changes the shipped HUD | . | . | . | X | . | . | . | . | . |
| R3-2b | a test makes a waiting subroutine miscount | . | . | . | X | . | . | . | . | . |
| R3-3 | a tested subroutine that reads a bare player variable is refused | . | . | . | X | . | . | . | . | . |
| R3-5 (note) | `add(v, 1)` of a vector is refused | . | . | . | X | X | X | X | X | X |
| R3-6 (note) | W0112 for a counter before a wait that breaks | . | X | X | X | X | X | X | X | X |
| R4-1a | what a test proves of an expression is taken as proven in the mode | X | X | X | X | X | . | . | . | . |
| R4-1b | a small test changes which pieces `--goal size` shares first, and so their names | . | X | X | X | X | . | . | . | . |
| R4-2a | a library only a test uses puts its rules and variables in the mode | X | X | X | X | X | . | . | . | . |
| R4-2b | a library's own test puts the test helpers in every mode that uses the library | X | X | X | X | X | . | . | . | . |
| R4-3 | a test and an initialiser overlap in one shared copy, and nothing warns | X | X | X | . | X | X | . | . | . |
| R5-1 | falsepass: a test passes on a mode other than the one that ships | . | . | . | . | . | X | . | . | . |
| R5-2 | a function declared `-> [Bool]` makes `!!x` into `x` for a value that is no Bool | X | X | X | X | X | X | . | . | . |
| R5-3 | leak-b: a test that uses `std::vec` changes how the mode's vectors are folded | X | X | X | X | X | X | . | . | . |
| R5-4 | leak-c: a function nobody calls changes how the mode's vectors are folded | X | X | X | X | X | X | . | . | . |
| R6-1 | under `--experimental inspector-off` every test is refused as not testing what ships | . | . | . | . | . | . | X | . | . |
| R6-2 | a test that calls a subroutine with dead recursive calls after a `return` is "does not compile", with no message | . | . | . | . | . | . | X | . | . |
| N1 | a provided trait method cannot assign its own local | X | X | X | X | X | X | X | X | . |
| N2 | a struct named like a type parameter hides it | X | X | X | X | X | X | X | X | X |
| N3 | a function nobody calls changes the mode: its local's name is enough | X | X | X | X | X | X | . | . | . |
| N3b | a plain function only a test would call changes the mode's slots (27445ad3, --experimental all) | X | X | X | X | X | X | X | . | . |
| N3c | with default flags, a function nobody calls changes how the mode's loop is compiled | X | X | X | X | X | X | X | X | . |
| N4 | `stats --by-function` lists tests and counts their calls | no option | X | X | X | X | . | . | . | . |
| N5 | a global initialiser reaches a bare player variable through a subroutine, and nothing is said | X | X | X | X | X | X | . | . | . |
| N5b | N5 with a `left` rule: the initialiser reads a bare player variable through the shared copy, unsaid | X | X | X | X | X | X | X | . | . |
| N6 | a subroutine's default argument runs before the arguments given before it are read | X | X | X | X | X | X | . | . | . |
| N6b | a given argument is read after a missing default that comes before it in the parameters | X | X | X | X | X | X | X | . | . |
| R7-1 | under `--experimental const-tables` a test is refused as not testing what ships | . | . | . | . | . | . | X | X | . |
| R7-2 | under `--goal size` an empty test is refused as not testing what ships | . | . | . | . | . | . | X | X | . |
| R7-3 | with default flags, a test that writes a global the mode reads is refused as not testing what ships | . | . | . | . | . | . | X | X | . |
| N5c | n5-left: a `left` rule hides N5's E0407 for an initialiser that calls the subroutine | X | X | . | . | X | X | X | . | . |
| R6-3 | notrun3: a test that names `std::vec` makes another right test "not run" | . | . | . | . | . | . | X | . | . |
| N3d | unused-body: two functions nobody calls change how a struct mode is compiled | X | X | X | X | X | X | X | . | . |
| R7-4 | a test's own constant array under `--experimental const-tables` is "not run" (std array.ovr) | . | . | . | . | . | . | X | X | . |
| R8-1 | pkg-init: a test that uses a package with an initialised global is "not run" (HIGH) | . | . | . | . | . | . | X | X | X |
| R8-2 | pkg-rule: a test that uses a package with a rule is "not run" when the mode has a subroutine (HIGH) | . | . | . | . | . | . | X | X | X |
| R8-3a | notrun-plain122: with 122 globals a plain right test is "not run" | . | . | . | . | . | . | X | X | X |
| R8-3b | notrun-globals118: with 118 globals a test calling a subroutine is "not run" (rc.4 to 87f20f3c: "does not compile", unsaid) | X | X | X | . | . | . | X | X | X |
| R8-3c | notrun-subs126: with 126 subroutines and `--goal size` a right test is "not run" | . | . | . | . | . | . | X | X | X |
| N7 | a package only tests use counts against the mode's 128 globals in `compile` | X | X | X | X | X | X | X | X | X |
| P1 | guard probe, no fault: a test-only package's uncalled vector function must not shape the test's build | . | . | . | . | . | . | . | . | . |
| N8 | a dependency's `&mut self` method named like the mode's stops a struct local being folded | X | X | X | X | X | X | X | X | X |
| P2 | guard probe for M4: a std method only a test reaches must not shape the test's build | . | . | . | . | . | . | X | . | . |
| P3 | guard probe for M16, M18: a method of an unused dependency's impl for Number, called in the mode, is found | . | . | . | . | . | . | . | . | . |
| P4 | guard probe for M21: a rule of a package only tests use runs in the test's build | . | . | . | . | . | . | . | . | . |
| P5 | guard probe for M26: a player variable of a package only tests use has its initial value in a test (27445ad3 to dec9ee20: "not run", R8's class) | . | . | . | . | . | . | X | X | X |

R2-4 is R1-6. `REL` are the two faults released in rc.4, `N` those this harness found. R6-2 is reported to a test as "does not compile", with no message. The R5-1 probe
simulates the file with its test in it, which on rc.4 to e9b7832f carries the same leak (R4-1a), so test and
simulation agree there; the generated form (`tested`) compiles the mode alone and finds it on every build but
27445ad3.

What the generated programs found without being given one, in findings of a fast run:

| Check | | rc.4 | c6af4016 | 87f20f3c | 478ed004 | e9b7832f | 8ceda13a | 27445ad3 | f478721f | dec9ee20 |
|---|---|---|---|---|---|---|---|---|---|---|
| budgets | a program within the limits is refused: E0309 | . | . | 8 | . | . | . | . | . | . |
| budgets | a program within the limits is refused: E0500 | . | . | . | 4 | . | . | . | . | . |
| budgets | leaver storage | 4 | . | . | . | . | . | . | . | . |
| budgets | no player to hold it | 1 | . | . | . | . | . | . | . | . |
| budgets | wrong result | 2 | . | . | . | . | . | . | . | . |
| carry | a test changes stats --by-function --variables | . | 5 | 5 | 5 | 5 | . | . | . | . |
| carry | a test changes the text, not what it does | 8 | 8 | 8 | 8 | 8 | . | . | . | . |
| carry | a test changes what the mode does | 4 | 4 | 4 | 4 | 4 | . | . | . | . |
| carry | the optimiser changes what the mode does | 6 | 6 | 6 | 6 | 6 | 6 | . | . | . |
| determinism | hang: compile | . | . | . | 2 | . | . | . | . | . |
| equivalence | Event Player where there is none | 5 | 6 | 7 | . | 7 | 7 | 3 | . | . |
| equivalence | hang: compile | . | . | . | 3 | . | . | . | . | . |
| equivalence | leaver storage | 114 | . | . | . | . | . | . | . | . |
| equivalence | no player to hold it | 10 | 7 | 10 | . | . | . | . | . | . |
| equivalence | refused E0407 | 4 | 2 | . | . | . | . | . | . | . |
| equivalence | refused E0504 | 12 | 8 | 24 | . | . | . | . | . | . |
| equivalence | wrong result | 100 | 16 | 9 | . | . | . | . | . | . |
| isolation | a function only tests use changes the compiled mode | 1 | 1 | 1 | . | 1 | 1 | . | . | . |
| isolation | a right test fails | 5 | 2 | 6 | . | . | . | 9 | . | . |
| isolation | a test adds warnings about code only tests reach (note) | 10 | 10 | 12 | 1 | . | . | . | . | . |
| isolation | a test changes stats --by-function --variables | . | 19 | 17 | 15 | 20 | . | . | . | . |
| isolation | a test changes the compiled mode | 33 | 33 | 33 | 62 | . | . | . | . | . |
| isolation | a test changes the messages about the mode | 6 | 2 | 4 | . | . | . | . | . | . |
| isolation | a test makes the mode refused: E0407 | . | . | . | 11 | . | . | . | . | . |
| isolation | hang: compile | . | . | . | 10 | . | . | . | . | . |
| isolation | refused E0407 | 2 | 1 | . | . | . | . | . | . | . |
| isolation | refused E0504 | 3 | 3 | 8 | . | . | . | . | . | . |
| left | a left rule changes another rule's text | . | 29 | . | . | . | . | . | . | . |
| left | a left rule leaves a dead store in another rule, or takes one away (note) | . | . | . | . | 1 | 1 | 1 | 1 | 1 |
| left | leaver storage | 145 | . | . | . | . | . | . | . | . |
| left | no player to hold it | 1 | . | 1 | . | . | . | . | . | . |
| left | refused E0504 | 18 | 14 | 37 | . | . | . | . | . | . |
| left | wrong result | 121 | 21 | 5 | . | . | . | . | . | . |
| live | a chase follows another player's value | 22 | 36 | . | . | . | . | . | . | . |
| live | leaver storage | 17 | . | . | . | . | . | . | . | . |
| live | live argument shared | 22 | 36 | . | . | . | . | . | . | . |
| packages | a dependency's tests change the app's text | 6 | 6 | 6 | 6 | 6 | . | . | . | . |
| packages | tests everywhere change the app's text | 12 | 12 | 12 | 12 | 12 | . | . | . | . |
| packages | the app's own tests change the app's text | 12 | 12 | 12 | 12 | 12 | . | . | . | . |
| released | a number is lost | 30 | 30 | 30 | . | . | . | . | . | . |
| released | leaver storage | 78 | . | . | . | . | . | . | . | . |
| released | no player to hold it | 1 | . | 1 | . | . | . | . | . | . |
| released | refused E0504 | 21 | 17 | 33 | . | . | . | . | . | . |
| released | wrong result | 70 | 10 | 6 | . | . | . | . | . | . |
| sweep | changed text without a known reason (2 on 27445ad3 were a false alarm, fixed) | . | . | . | . | . | . | . | . | . |
| termination | hang: check | . | . | . | 16 | . | . | . | . | . |
| termination | hang: lsp | . | . | . | 9 | . | . | . | . | . |
| tested | a test sees a mode other than the one that ships | 2 | 2 | 2 | 2 | 2 | 2 | . | . | . |
| order | arguments and defaults are not evaluated in the agreed order | 6 | 6 | 6 | 6 | 6 | 6 | 1 | . | . |

The feature generators (fast, the same 53 programs on each build; rc.4 and e9b7832f with the newest simulator):

| Check | | rc.4 | e9b7832f | 8ceda13a | 27445ad3 | f478721f | dec9ee20 |
|---|---|---|---|---|---|---|---|
| verdicts | a right test is not run, labelled R8-1 | . | . | . | 3 | 5 | 5 |
| verdicts | a right test is not run, labelled R8-2 | . | . | . | 4 | 5 | 5 |
| verdicts | a right test is not run, labelled R8-3 (pressure) | . | . | . | . | 1 | 1 |
| verdicts | a right test is not run, labelled R7-1 (flags) | . | . | . | 10 | . | . |
| verdicts | a right test is not run, no single feature explains it | . | . | . | 7 | . | . |
| verdicts | near a limit a test's build "does not compile" and says not why (note) | 11 | 10 | 11 | 10 | . | . |
| frozen | a test-only package changes the compiled mode (R4-2a) | 20 | 12 | . | . | . | . |
| frozen | a test or helper changes the compiled mode (slot names) | 2 | . | . | . | . | . |
| frozen | the tests decide whether the mode compiles (N7) | 1 | 2 | 1 | 1 | 1 | 1 |
| frozen | a test-only package's `&mut self` method of a shared name changes the mode (N8, since the names dimension) | 7 | 9 | 15 | 15 | 15 | 15 |
| frozen | a test naming `std::timer` changes the mode (R5-3) | 11 | | 21 | . | . | . |
| verdicts | a right test is not run, labelled R6-3 (std method name) | . | | . | 8 | . | . |
| vsrc4, noopt, repeat, diag, mutants | | . | . | . | . | . | . |

The package HIGH of round 8 is found on 27445ad3, f478721f and dec9ee20 and not on 8ceda13a, by `verdicts`
(and on rc.4 and e9b7832f as round 4's leak, by `frozen`). The mode mutants killed 71 of 71 judged on rc.4, e9b7832f and 8ceda13a, 27 of 27
on 27445ad3 and 50 of 50 on f478721f and dec9ee20 (one more not judged there: its probe was "not run"); the rest
were equivalent, or the probe failed on the unmutated program (a limit, or a known "not run"). No surviving mode mutant on any build: no false pass of R5-1's kind in these programs.

Rounds 1 to 3 are found again by generated programs wherever they concern behaviour. Before `carry` and
`packages` were written (14 December), this harness had caught neither fault of round 4: `isolation` had no `Any` read through
a typed result and no pieces of equal worth, and packages were listed under what it could not see.

## New faults this harness found

All are in rc.4 too, so none is a regression. N4 is fixed in 8ceda13a; the rest are open there.

| | Severity | Repro |
|---|---|---|
| N1 | MEDIUM | `trait V { fn f0(self) -> Number { let mut t = 0; t += 1; return t; } } impl V for Number { }`: a provided method cannot assign its own local (E0475) |
| N2 | LOW | a `struct T` hides a type parameter `T`: `T::mk(n)` is E0440 until the struct is renamed |
| N3 | LOW | a function nobody calls, or only a test, stops a local of the same name elsewhere from being folded: one more variable and store, same meaning |
| N4 | LOW | `stats --by-function` lists tests and counts their calls |
| N5 | HIGH | a global initialiser runs a subroutine that reads `kills`: where a player rule runs it too, `Event Player.kills` is read with no player and nothing is said; without the player rule it is E0407 |
| N5b | MEDIUM | as N5, with a `left` rule in place of the player rule: the initialiser reaches `Event Player.kills` through the copy it shares with the `left` rule; W0113 is said of the `left` rule only. Open in 27445ad3 |
| R6-1 | MEDIUM | 27445ad3 only: under `--experimental inspector-off`, `#[test] fn t() { }` beside any rule is "not run: ... not compiled as `overrust compile` compiles it" |
| R7-1 | MEDIUM | 27445ad3 and f478721f: under `--experimental const-tables`, a right test is refused ("not run: ... not compiled as `overrust compile` compiles it"). Repro: `fn f(n: Number) -> Number { let w = [2]; for x in w { wait(0.1); } return n; }` called by a player variable's initial value, a `left` rule and a test |
| R7-2 | MEDIUM | 27445ad3 and f478721f: under `--goal size`, an empty test is refused the same way. 33 lines (a trait's provided method, a subroutine with a default, a player initial value), in corpus.py |
| R7-3 | MEDIUM | 27445ad3 and f478721f, default flags: a test that only does `cfg = 5;` is refused ("not run: ... rule 2 of the mode is not compiled as `overrust compile` compiles it") when the mode reads `cfg` through struct methods and a trait's provided method; 8ceda13a runs it. 34 lines, in corpus.py. Deep isolation on f478721f finds 15 such tests, 7 of them with default flags |
| N3c | MEDIUM | open in f478721f, default flags: a helper only tests call turns a mode's `For Player Variable` loop into an array (5 deep isolation cases); text only |
| R6-2 | MEDIUM | 27445ad3 only: a test calling a subroutine whose dead code (after a `return`) recurses is failed as "does not compile", with no message; 8ceda13a passes it. 26 lines, in corpus.py |
| N3b | MEDIUM | open in 27445ad3: with `--experimental all`, a plain function nobody calls (`fn only_tests() { let mut r = 0; r += 1; }`) renames the mode's slots (`f2_self_v` becomes `_tmp0`); text only |
| N6 | HIGH | `#[subroutine] fn f2(n: Number, m: Number = bump()) -> Number { return n + m; }` where `bump` adds 10 to `acc`: `f2(n: acc)` gives 11, the inlined form and `f2(acc, bump())` give 1. The default runs before `n` is read, against the documented left-to-right order. Found by `equivalence` in deep mode only (its `solo` callers) |
| N7 | MEDIUM | found by `frozen` on dec9ee20, in every build since rc.4: a package only tests use counts against the mode's 128 globals in `compile`. 128 globals of the mode, `tk = { path = "tk" }` with `global tkticks: Number;` and a `pub fn` that writes it, one test calling it: E0306 "too many global variables"; without the test and the dependency it compiles. Loud, never wrong code |
| N8 | LOW | found while writing the shape for M4, in every build since rc.4: packages are not isolated for method names. A path dependency, unused or used only by a test, with `impl TkC { fn get(&mut self) ... }` stops the app's `let a = S { n: 3 }; o = a.get() + a.n;` (`get(self)`) being folded: `Global.o = 9;` becomes a `_tmp0` and the sum. Text only, same meaning; with a test that uses the package, `compile` differs with and without it. In corpus.py; `frozen` finds it 7 to 15 times a fast run |
| N10 | LOW | found by `pkggraph`, in rc.4 and every build since: two declared packages, both unused, that give a built-in type (Vector) methods of one name through two traits make `compile` fail with E0303 "defined more than once"; without them it compiles |
| R10-1 | HIGH (round 10, a0489e1d and 0508e56b) | `fails`: an unused dependency `tk` with `impl KT for KitS`, KitS a struct of its own dependency `kit`, makes `compile` fail with E0330; rc.4 and dec9ee20 compile it. `pkggraph` finds it in its seeded case and in 2 of 30 generated graphs on 0508e56b, none on rc.4 |
| R10-2 | HIGH (round 10, 0508e56b) | `std-type`: an unused dependency with `impl KT for std::round::Round`, the mode not naming `std::round`, makes `compile` fail with E0330; rc.4 compiles it. Seeded in `pkggraph`, and `trait_for` draws a std struct |

## False alarms, fixed

* Copies renamed `_global` or `_left`, and packed storage, taken for a leaver's storage or another rule's text.
* Helper functions in tests that the docs rightly refuse in a global rule; subroutines no rule ran.
* rc.4 without `--all-diagnostics`: its messages were silently not compared.
* Optimiser changes in `sweep` read as changed behaviour; docs blocks compiled twice; a program that prints its own size.
* Limits in `budgets` that rc.4 never had.
* The temp folder's name in a dependency's source map and messages, taken for a change.
* `hang: compile` while other builds kept the disk busy: see processor time, above.
* Renamed copies: with a `left` rule, the initialiser shares `X_left` with it in place of `X_global`, and
  keeps a store of the result that the global copy drops. Compared by text, and differing only in stores, it is
  a note.
* Programs the generator made over 32,768 elements: E0501 is right there, and is a note.
* Warnings a test adds about code only tests reach (a generic instantiated by a test): the docs say nothing,
  so they are notes. A message a test removes, or an error, still fails.
* Changes made by a plain helper function that only tests call: they were notes; only a helper that names a
  package is accepted now, so they are findings again (N3b).
* Under `--flags`: `left` compared a mode with and without its `left` rule while outlining shared actions
  across rules (now not compared, and counted); `sweep` read `const-forms` writing 1 as True as a change
  without a reason (now a listed reason, only when `--flags` name experimental passes).
* `sweep`: 27445ad3 lowers some locals differently before the optimiser; a change with the same final values
  is listed as "lowered otherwise".
* Each process that ran out of time used to survive when the harness was killed.
* A deep run that never ended: `isolation` drew calls for program 90 of `player` until one fitted its
  evaluator's limit, and none ever did. It now draws at most 50, and every case has a time limit.

## The candidate, f478721f

Fixes R6-1, R6-2, N3b, N5b and N6b (and the generated `order`). Open: N1, N2, R7-1 and R7-2 (fast runs
under `--flags="--experimental all"` and `--flags="--goal size"` find right tests refused), R7-3 (the deep
run finds the same with default flags) and N3c. Nothing found is BLOCKER or HIGH.

## The candidate, 27445ad3

Fixes N3 (the small form), N5 (player rules), N6, R4-3 and all of round 5; the sweep's 818 repository programs end with
the same values. Open: N1, N2, N3b, N5b, and two new faults in its new test guard, R6-1 and R6-2, which
make right tests fail (191 of 1601 deep isolation cases). Nothing found is BLOCKER or HIGH.

## The candidate, 8ceda13a

Fast: fails on known N1, N2, N3, N5, N6 and R4-3, and on `equivalence`'s generated form of N5. Both test leaks
of round 4 are gone: `carry` and `packages` find nothing, here alone of the six builds. Deep (25,000 cases):
nothing new beyond N6 and N5; the other findings were notes or the false alarms above. No harness error.
None of its findings is a regression: each is in rc.4 too.

## Run times

Six workers, 16 December, Windows 11, other builds sometimes compiling on the same machine (two to three
`cargo` processes).

| Build | Fast | Deep |
|---|---|---|
| rc.4 | 119 s | |
| c6af4016 | 67 s | |
| 87f20f3c | 66 s | |
| 478ed004 | 203 s (its endless compiles wait out their limits) | |
| e9b7832f | 81 s | |
| 8ceda13a | 50 s | 1,400 s: isolation 824, equivalence 153, carry 135 |
| 27445ad3 | 42 s | 1,510 s: isolation 891, equivalence 154, carry 120 |
| f478721f | 46 s; 47 s with `--experimental all`, 58 s with `--goal size` | 1,569 s: isolation 1,042, equivalence 132, carry 115 |
| dec9ee20 | 129 s, all 21 checks, during two `cargo` builds (the 7 feature checks: 35 s of it; alone on r5 to r8, 25 to 35 s) | 2,268 s: isolation 1,355, equivalence 230, carry 175; the 7 feature checks 140 (verdicts 57) |

The fast times are from the 16 December evening run (seven builds one after another, the old ones simulated
with 27445ad3's simulator); the busier machine explains rc.4 and 478ed004.

`--self-test`: 70 tests, 17 s, no compiler needed.

The dec9ee20 runs (17 December) are not measurements: other sessions' builds shared the machine. On a quieter
machine later that day fast took 71 s with every oracle at its full fast size, so nothing was moved to deep.

## What it cannot see

- `tested` judges settled numbers of generated modes only; a test with its own players, events or seeds is not
  compared with what ships.
- R6-2 was found by isolation's "a right test fails" and reduced by hand; nothing generates dead code after a
  `return` on purpose.

* Anything where the simulator and the game differ: every result is the simulator's.
* Element counts are the build's own; HUDs and effects are judged from the text, not from what they show.
* The process guard on Linux and macOS has never been run (there is no such machine here).
* A build that is slow but ends under its limit; a deadlock is reported as "waiting", not told apart from a busy disk.
* Generated programs cover a subset of the language: returns in loops, subroutines that return structs,
  options or arrays, vectors and strings as values, `#[each]` rules as callers, more than three levels of packages,
  Git dependencies.
* A test changing the mode in the same way it changes the mode alone: both texts are the build's.
* The feature generators: packages are path dependencies at most two deep, one test-only package, traits with
  one method; no player-built worlds in tests; pressure only from the mode's side (fillers), never from a package.
* `verdicts` labels by single-feature ablation; a fault that needs two features is reported as new, and a new
  fault that happens to vanish with one feature taken away gets that feature's known label. The labels say which
  feature, not which commit.
* Compiler-source mutation (2526f6b0): 18 of 27 killed by the harness; the four guard-only survivors are killed by
  the workspace's own tests, the five others are equivalent (see above). No open gap. `stitch.rs` is mutated in its
  allocation, moving of initial values and renumbering (M21 to M27), not in its source map (`src`) or names.
* Evaluation order is judged only where the evaluator and the program agree on it: N6 was found only by deep
  `solo` callers, so similar faults elsewhere may need deep mode.

