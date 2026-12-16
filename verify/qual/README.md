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
| `--baseline PATH` | the released build, for what it accepted. Default: `rc4.exe` beside `--exe`. Without one `sweep` is listed as not run, and the run fails |
| `--sim PATH` | the build whose simulator runs the compiled text. Default: `--exe`. Use one fixed, newer build to compare old ones: rc.4's simulator has no dummy bots, so its `left` rules never run |
| `--out DIR` | `summary.json`, `summary.txt` and a folder for each of the first 10 findings of a kind; nothing is kept of what passed. Default: under the temp folder |
| `--flags="..."` | compiler flags put last on every compile, test, check, stats and explain of `--exe` and the baseline (the compiler takes the last one given), e.g. `--flags="--experimental all"`. Write it with `=`. Checks that compare flag sets of one build (`carry`'s optimised against `--no-opt`, `known` probes with their own flags) compare less under it |
| `--check`, `--seeds`, `--start`, `--case`, `--workers`, `--no-reduce` | narrow or vary a run |

The exit code is 0 only when every check ran, none found anything and the harness itself had no error.
A finding's folder has `program/`, `minimised/` when the line reducer got anywhere, `detail.txt` and
`finding.json` with the command that repeats it. Entries marked `note` are recorded and do not fail a
build: LOW findings still open, and refusals the release notes accept.

## The checks

**known** tries every finding of the three rounds and of this harness (`corpus.py`).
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

## The detection matrix

`X`: the build has the finding and the harness reports it. `.`: the build is right. Every old build is simulated
with the newest simulator. `(note)` rows do not fail a build.

| Finding | | rc.4 | c6af4016 | 87f20f3c | 478ed004 | e9b7832f | 8ceda13a | 27445ad3 | f478721f |
|---|---|---|---|---|---|---|---|---|---|
| REL-a | a left rule keeps its loop counter and temporaries on the leaver | X | . | . | . | . | . | . | . |
| REL-b | a noticed call's number replaces an unnoticed call's argument | X | X | X | . | . | . | . | . |
| R1-1 | a live HUD argument becomes one global for all players | . | X | . | . | . | . | . | . |
| R1-2a | a left rule's local named like a subroutine moves it to globals | . | X | . | . | . | . | . | . |
| R1-2b | a left rule's method named like a subroutine moves it to globals | . | X | . | . | . | . | . | . |
| R1-2c | an unrelated type's method of the same name moves it to globals | . | X | . | . | . | . | . | . |
| R1-3 | a subroutine a left rule reaches through a default keeps its result on the leaver | X | X | . | . | . | . | . | . |
| R1-4a | no W0113 for the leaver's variable through an alias | X | X | . | . | . | . | . | . |
| R1-4b | no W0113 for the leaver's variable through a helper | X | X | . | . | . | . | . | . |
| R1-4c | no W0113 for the leaver's variable through a loop over it | X | X | . | . | . | . | . | . |
| R1-4d | no W0113 for the leaver's variable through set_player_var | X | X | . | . | . | . | . | . |
| R1-4e | no W0113 for the leaver's variable through a chase | X | X | . | . | . | . | . | . |
| R1-4f | no W0113 for the leaver's variable through a subroutine | X | X | . | . | . | . | . | . |
| R1-5 | a subroutine a global and a left rule share loses E0407 | . | X | . | . | . | . | . | . |
| R1-6a (note) | 118 globals and a shared subroutine with 12 locals no longer fit | . | X | X | X | X | X | X | X |
| R1-6b (note) | a local chased as a player variable in a shared subroutine is refused | . | X | X | X | X | X | X | X |
| R1-7a (note) | W0112 for a parameter not read after the wait | . | X | . | . | . | . | . | . |
| R1-7b (note) | W0112 for a parameter only the wait reads | . | X | . | . | . | . | . | . |
| R1-8 (note) | W0112 for a local of the other branch | . | X | X | X | X | X | X | X |
| R1-9 (note) | W0112 does not say which rule makes the subroutine a left one | X | X | X | X | X | X | X | X |
| R1-10 (note) | a null destroy leaves an empty `If` | . | X | X | X | X | X | X | X |
| R1-11 | a subroutine method only player rules run keeps its locals in globals | X | X | . | . | . | . | . | . |
| R1-12 | a left rule that shares a waiting subroutine breaks its other callers | . | X | . | . | . | . | . | . |
| R1-13 (note) | W0112 for a counter after a wait that always leaves the loop | . | X | X | X | X | X | X | X |
| R2-1a | a subroutine method a test also calls does not compile | . | . | X | . | . | . | . | . |
| R2-1b | a subroutine method a global rule runs through a method does not compile | . | . | X | . | . | . | . | . |
| R2-1c | a subroutine method a global initialiser runs does not compile | . | . | X | . | . | . | . | . |
| R2-2 | a player initialiser is not counted as a caller | . | X | X | . | . | . | . | . |
| R2-3 | a copy of a subroutine that keeps nothing: E0309 at 128 | . | . | X | . | . | . | . | . |
| R2-5 | no W0113 for an alias of the leaver that is kept | X | X | X | . | . | . | . | . |
| R2-6 | a false W0106 from a method of the same name | . | . | X | . | . | . | . | . |
| R2-7 (note) | W0112 for a radius the effect does not read again | . | . | X | X | X | X | X | X |
| R2-8 (note) | another argument of the left rule's changes the other rules' text | X | X | X | X | X | X | X | X |
| R2-9 | an initialiser's argument is lost, with a left rule calling with a number | X | X | X | . | . | . | . | . |
| R3-1a | endless: a test runs a subroutine that reads a bare player variable | . | . | . | X | . | . | . | . |
| R3-1b | endless: an initialiser reaches it through a function | . | . | . | X | . | . | . | . |
| R3-2a | a test changes the shipped HUD | . | . | . | X | . | . | . | . |
| R3-2b | a test makes a waiting subroutine miscount | . | . | . | X | . | . | . | . |
| R3-3 | a tested subroutine that reads a bare player variable is refused | . | . | . | X | . | . | . | . |
| R3-5 (note) | `add(v, 1)` of a vector is refused | . | . | . | X | X | X | X | X |
| R3-6 (note) | W0112 for a counter before a wait that breaks | . | X | X | X | X | X | X | X |
| R4-1a | what a test proves of an expression is taken as proven in the mode | X | X | X | X | X | . | . | . |
| R4-1b | a small test changes which pieces `--goal size` shares first, and so their names | . | X | X | X | X | . | . | . |
| R4-2a | a library only a test uses puts its rules and variables in the mode | X | X | X | X | X | . | . | . |
| R4-2b | a library's own test puts the test helpers in every mode that uses the library | X | X | X | X | X | . | . | . |
| R4-3 | a test and an initialiser overlap in one shared copy, and nothing warns | X | X | X | . | X | X | . | . |
| R5-1 | falsepass: a test passes on a mode other than the one that ships | . | . | . | . | . | X | . | . |
| R5-2 | a function declared `-> [Bool]` makes `!!x` into `x` for a value that is no Bool | X | X | X | X | X | X | . | . |
| R5-3 | leak-b: a test that uses `std::vec` changes how the mode's vectors are folded | X | X | X | X | X | X | . | . |
| R5-4 | leak-c: a function nobody calls changes how the mode's vectors are folded | X | X | X | X | X | X | . | . |
| R6-1 | under `--experimental inspector-off` every test is refused as not testing what ships | . | . | . | . | . | . | X | . |
| R6-2 | a test that calls a subroutine with dead recursive calls after a `return` is "does not compile", with no message | . | . | . | . | . | . | X | . |
| N1 | a provided trait method cannot assign its own local | X | X | X | X | X | X | X | X |
| N2 | a struct named like a type parameter hides it | X | X | X | X | X | X | X | X |
| N3 | a function nobody calls changes the mode: its local's name is enough | X | X | X | X | X | X | . | . |
| N3b | a plain function only a test would call changes the mode's slots (27445ad3, --experimental all) | X | X | X | X | X | X | X | . |
| N3c | with default flags, a function nobody calls changes how the mode's loop is compiled | X | X | X | X | X | X | X | X |
| N4 | `stats --by-function` lists tests and counts their calls | no option | X | X | X | X | . | . | . |
| N5 | a global initialiser reaches a bare player variable through a subroutine, and nothing is said | X | X | X | X | X | X | . | . |
| N5b | N5 with a `left` rule: the initialiser reads a bare player variable through the shared copy, unsaid | X | X | X | X | X | X | X | . |
| N6 | a subroutine's default argument runs before the arguments given before it are read | X | X | X | X | X | X | . | . |
| N6b | a given argument is read after a missing default that comes before it in the parameters | X | X | X | X | X | X | X | . |
| R7-1 | under `--experimental const-tables` a test is refused as not testing what ships | . | . | . | . | . | . | X | X |
| R7-2 | under `--goal size` an empty test is refused as not testing what ships | . | . | . | . | . | . | X | X |
| R7-3 | with default flags, a test that writes a global the mode reads is refused as not testing what ships | . | . | . | . | . | . | X | X |

R2-4 is R1-6. `REL` are the two faults released in rc.4, `N` those this harness found. R6-2 is reported to a test as "does not compile", with no message. The R5-1 probe
simulates the file with its test in it, which on rc.4 to e9b7832f carries the same leak (R4-1a), so test and
simulation agree there; the generated form (`tested`) compiles the mode alone and finds it on every build but
27445ad3.

What the generated programs found without being given one, in findings of a fast run:

| Check | | rc.4 | c6af4016 | 87f20f3c | 478ed004 | e9b7832f | 8ceda13a | 27445ad3 | f478721f |
|---|---|---|---|---|---|---|---|---|---|
| budgets | a program within the limits is refused: E0309 | . | . | 8 | . | . | . | . | . |
| budgets | a program within the limits is refused: E0500 | . | . | . | 4 | . | . | . | . |
| budgets | leaver storage | 4 | . | . | . | . | . | . | . |
| budgets | no player to hold it | 1 | . | . | . | . | . | . | . |
| budgets | wrong result | 2 | . | . | . | . | . | . | . |
| carry | a test changes stats --by-function --variables | . | 5 | 5 | 5 | 5 | . | . | . |
| carry | a test changes the text, not what it does | 8 | 8 | 8 | 8 | 8 | . | . | . |
| carry | a test changes what the mode does | 4 | 4 | 4 | 4 | 4 | . | . | . |
| carry | the optimiser changes what the mode does | 6 | 6 | 6 | 6 | 6 | 6 | . | . |
| determinism | hang: compile | . | . | . | 2 | . | . | . | . |
| equivalence | Event Player where there is none | 5 | 6 | 7 | . | 7 | 7 | 3 | . |
| equivalence | hang: compile | . | . | . | 3 | . | . | . | . |
| equivalence | leaver storage | 114 | . | . | . | . | . | . | . |
| equivalence | no player to hold it | 10 | 7 | 10 | . | . | . | . | . |
| equivalence | refused E0407 | 4 | 2 | . | . | . | . | . | . |
| equivalence | refused E0504 | 12 | 8 | 24 | . | . | . | . | . |
| equivalence | wrong result | 100 | 16 | 9 | . | . | . | . | . |
| isolation | a function only tests use changes the compiled mode | 1 | 1 | 1 | . | 1 | 1 | . | . |
| isolation | a right test fails | 5 | 2 | 6 | . | . | . | 9 | . |
| isolation | a test adds warnings about code only tests reach (note) | 10 | 10 | 12 | 1 | . | . | . | . |
| isolation | a test changes stats --by-function --variables | . | 19 | 17 | 15 | 20 | . | . | . |
| isolation | a test changes the compiled mode | 33 | 33 | 33 | 62 | . | . | . | . |
| isolation | a test changes the messages about the mode | 6 | 2 | 4 | . | . | . | . | . |
| isolation | a test makes the mode refused: E0407 | . | . | . | 11 | . | . | . | . |
| isolation | hang: compile | . | . | . | 10 | . | . | . | . |
| isolation | refused E0407 | 2 | 1 | . | . | . | . | . | . |
| isolation | refused E0504 | 3 | 3 | 8 | . | . | . | . | . |
| left | a left rule changes another rule's text | . | 29 | . | . | . | . | . | . |
| left | a left rule leaves a dead store in another rule, or takes one away (note) | . | . | . | . | 1 | 1 | 1 | 1 |
| left | leaver storage | 145 | . | . | . | . | . | . | . |
| left | no player to hold it | 1 | . | 1 | . | . | . | . | . |
| left | refused E0504 | 18 | 14 | 37 | . | . | . | . | . |
| left | wrong result | 121 | 21 | 5 | . | . | . | . | . |
| live | a chase follows another player's value | 22 | 36 | . | . | . | . | . | . |
| live | leaver storage | 17 | . | . | . | . | . | . | . |
| live | live argument shared | 22 | 36 | . | . | . | . | . | . |
| packages | a dependency's tests change the app's text | 6 | 6 | 6 | 6 | 6 | . | . | . |
| packages | tests everywhere change the app's text | 12 | 12 | 12 | 12 | 12 | . | . | . |
| packages | the app's own tests change the app's text | 12 | 12 | 12 | 12 | 12 | . | . | . |
| released | a number is lost | 30 | 30 | 30 | . | . | . | . | . |
| released | leaver storage | 78 | . | . | . | . | . | . | . |
| released | no player to hold it | 1 | . | 1 | . | . | . | . | . |
| released | refused E0504 | 21 | 17 | 33 | . | . | . | . | . |
| released | wrong result | 70 | 10 | 6 | . | . | . | . | . |
| sweep | changed text without a known reason (2 on 27445ad3 were a false alarm, fixed) | . | . | . | . | . | . | . | . |
| termination | hang: check | . | . | . | 16 | . | . | . | . |
| termination | hang: lsp | . | . | . | 9 | . | . | . | . |
| tested | a test sees a mode other than the one that ships | 2 | 2 | 2 | 2 | 2 | 2 | . | . |
| order | arguments and defaults are not evaluated in the agreed order | 6 | 6 | 6 | 6 | 6 | 6 | 1 | . |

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

The fast times are from the 16 December evening run (seven builds one after another, the old ones simulated
with 27445ad3's simulator); the busier machine explains rc.4 and 478ed004.

`--self-test`: 52 tests, 15 s, no compiler needed.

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
* Evaluation order is judged only where the evaluator and the program agree on it: N6 was found only by deep
  `solo` callers, so similar faults elsewhere may need deep mode.

