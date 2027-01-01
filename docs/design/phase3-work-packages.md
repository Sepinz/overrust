# Phase III work packages

_2026-12-12. The work after M0, broken into packages a session can pick up
cold. The plan and its reasons are in [phase3.md](phase3.md); the
competitive baseline is `bench/results/2026-12-12-phase3-baseline.md` on
`phase3/bench` (`2cccb6b`)._

Rules for every package:

- Work on a branch from `phase3/main`; merge into `phase3/main` only after
  its qualification; nothing goes to `main` or is published without the
  owner's approval.
- The baseline is immutable. Comparisons with it are new runs, built with
  the **release** profile, never `ci`.
- The licensed corpus is a black box: run tools on its paths and read only
  their reports; never open a corpus program or any tool's output for one.
  Regression tests are written fresh.
- Code-generation changes are qualified like Phase II: generator and
  differential suites in every mode, `perf_baseline`, an independent
  review, and an in-game sheet for any new action shape.

## M0 (done)

| Package | State |
|---|---|
| C: fast CI (`ci` profile, nextest, parallel seeds, release reuses CI) | implemented. First run (`48962655086`, 377c4d7): test jobs 19.1 min (Windows), 9.7 (Linux), 12.9 (macOS), against 143, 69 and 117 on PR #15's run. Same tests: every test name of the previous Linux run ran again, the 5 ignored ones are skipped as before, 33 are new. Planted-fault proof: serial and parallel reports identical. Exit criterion still open: p90 over ten runs |
| B: quick wins (template, guide, menu, grammar, snippets) | implemented |
| B: editor latency, `compile --copy`, `watch`, grouped diagnostics, Workshop/OverPy names | implemented and reviewed. Syntax errors reach the editor in 0.4 ms (koth) and 4.2 ms (rules1000), from 123 and 140 ms (release build, median). A semantic edit still takes 35 ms (koth) and 157 ms (rules1000): the debounce, at least 100 ms for a large program, plus a full check (P8) |
| F0: c4a2767c8 | explained: not a miscompile. OverPy's optimiser folds a constant product to a decimal literal one 32-bit step from the game's result; the harness compared two-decimal text. Fix in the harness (Session 2) and `overrust simulate --json` (P0.1) |
| F0: E0944 on cbd4e009b | correct, documented refusal of OverPy's `__removed_from_ow2__` placeholder; the message now says "unknown member" on enums where OverPy has no placeholder |
| A2/A3: design partners, first-hour test | needs the owner: recruiting means posting in outside communities |
| A1: Marketplace | waits on the owner's publisher accounts |

## M1 (integrated on `phase3/main`, 2026-12-12)

Every package below was reviewed independently and its findings fixed
before the merge. Numbers are local, on a machine that was not always
quiet; Session 2's qualification of the combined build is the official
measure.

| Package | Merge | Result |
|---|---|---|
| P8 semantic diagnostics | `30f8531` | Session 2, quiet machine: rules1000 add/remove an error 3.3 / 40.5 ms (rc.4 124.7 / 155.9; wright-lsp 15.1 / 32.7) |
| P2 hoist temporaries | `2576a9a` | corpus globals 2,418 to 2,391; the four 128-global programs end at 127 (+7 elements each, a recorded deviation) |
| P1 size study | `3b9ecd9` | [size-study.md](../research/phase3/size-study.md); `const-forms`, `pack-strings`, `skip-if` experimental, default output unchanged |
| P3 hoisting profile | `b77c598` | corpus compile time 2,489 to 1,652 ms; median 4.00 to 2.24 us per element on programs of 1,000+ elements; **target 1.5 not reached**: hot loops still simulate, by design |
| P1b step 1: `--goal size` outlines | `c1c7de8` | -3.00% elements against the default goal (HO-1: -2.91%, Session 2), work +0.395%; **T1 (3.5%) missed** by keeping calls within two levels (cap 3: -3.62%, none: -3.67%; in-game G9); `Call Subroutine` load unpriced in the work units (in-game bound about 0.03 per 1,000 calls a second); OverPy's size mode still 0.7% smaller (rc.4: 3.9%); compile time 1.27x the default goal's when measured; against 1.0.0-rc.4 on the 48 corpus programs, 2.2x (median program 1.38x, slowest 4.1x; Session 2, round 9) |
| P3b simulator memo | `052224c` | identical output on 92 programs; corpus compile time a further -13% |
| P4 compile-speed | none | already in rc.4 |

Open from M1: P3's target (the rest of the simulation cost; condition
evaluation that cannot be kept), T1 (G9 answered 2026-12-12: T1 not met: 3.00% after the review narrowed the relaxation; 3.62% if Event Player may take the third level, G11), P1b steps 2 to 4 (the
in-game questions F1 to F5 in the size study; G1 to G10 answered), and the
re-pastes below (items 5 and 6).

## P0.1 `overrust simulate --json` (M0, small)

Full-precision final globals and player variables, effects and work, as
JSON, so tools (the benchmark harness, CI, editors) compare values, not
two-decimal text. Done when: documented, tested against the text output,
and Session 2's harness can use it.

## P1 Size study (F4, M1)

Question: how many elements can `--goal size` remove beyond the default,
and at what server cost?

1. Per pass: elements removed and work added on the 23 workloads and the
   65 corpus programs (`overrust stats`, `simulate` work), default against
   `--goal size`, release build.
2. Candidates, each measured as a prototype behind an experimental flag:
   - rewrites the default goal declines for speed (list them from the
     passes' `Goal` checks);
   - `_hoist` temporaries the size goal drops (also P2);
   - techniques visible in OverPy's size-mode output on the **hand-written
     workloads only** (ours, not licensed), studied from output, never from
     its source;
   - common sub-expressions, repeated action sequences (the experimental
     `outline` pass), shorter equivalent value forms.
3. A held-out set: 10–20 programs written for the study and not used for
   tuning.

Deliverable: `docs/research/phase3/size-study.md` with the table, the
registered target, and the order of implementation. OverPy's size mode
is not a safe reference: in Session 2's follow-ups it behaves differently
from OverPy's default on 23 of 48 corpus programs, strict or not
(`bench/results/2026-12-12-phase3-followups.md`, erratum E6). Its
reduction is a reference only for what is reachable; the target counts
only reductions that keep behaviour identical in every check. The final
evaluation is on Session 2's held-out corpus (HO-1), release build,
reported by Session 2; the study never tunes against it. Reviewed independently before P1b starts.

**P1b Size implementation (M1–M3)**: per rewrite, a soundness argument
reviewed independently, generator suites in every mode plus a size-goal
sweep, held-out results, in-game sheet for new action shapes.

## P2 Hoist temporaries (F5, M1)

Four corpus programs end at exactly 128 globals because of `_hoist`
temporaries (OverPy: 124). Make hoisting variable-aware: reuse the
temporary pool where lifetimes allow; do not hoist when the program is
near the variable limit; report what was hoisted in `stats`. Done when the
four programs end below 128 with element counts no worse, all suites pass,
and `perf_baseline` is unchanged or better.

**Implemented** on `phase3/hoist` (`cb32ea3` and after). A temporary is
free again after its last read (nested blocks see what is live across the
enclosing statement), a move may share the slot of a temporary that ends
in the same statement, and the pass keeps one global slot free
(`RESERVE`). `overrust stats` reports `global vars N / 128 (S shared
temporaries, H hoisted)`. A chain of temporaries does not always fit one
slot: the larger expression moves first, so only a smaller one moved later
and read just before the larger one's assignment shares its slot.

Over the 71 programs OverRust compiles (48 corpus, 23 workloads; the other
17 corpus programs are documented refusals), release builds:

| | before | after |
|---|---|---|
| global variables | 2,418 | 2,391 |
| hoisted temporaries | 158 | 131 |
| elements | 620,731 | 620,709 |

No program has more globals, and none has more elements except the four
below; 23 corpus programs use fewer globals, the 23 workloads are
unchanged. `perf_baseline` improves (verify: 2,713 to 2,702 elements).

**Deviation from the target.** The four programs that ended at 128 globals
(`c86754b49`, `cb0b9f20e`, `cc4f43ee3`, `cd91d6a6c`) end at **127 with 7
more elements each** (23,643 to 23,650, 0.03%), not "no worse". Each has
four loop-invariant temporaries read in one loop, all live at once: the
fourth saves 12 elements, and the reserve withholds the slot it needs
(reuse elsewhere in the program wins back 5). Accepted by the owner: one
global of headroom for 7 elements.

Not done: `wants_profile` is unchanged (24 of 48 corpus programs, before
and after); deciding it statically is P3's. Equal copies of an expression
in several statements are rebuilt as distinct nodes after a move, which
hides chains from later moves; sharing them (a memo in `replace`) lowers
corpus elements by 342 more but raises globals on three programs, so it is
left for a decision.

## P3 Large-program scaling (F6, M1 profile, M3 fixes)

Cost per element is 3–7.6 µs on the three slowest corpus programs against
0.7 µs on rules1000. Profile them with the `bench` profile (sampling
profiler, black-box: the tool reads the program, we read the profile),
list the super-linear work, fix it. Target: within 2× of rules1000.
Check against the baseline method (release build, two passes).
**The owner retired this target on 2026-12-26**: the performance regression
tests stay, and the memory case below is followed up on its own.

**Profile done (M1)**, in
[scaling-profile.md](../research/phase3/scaling-profile.md):
- 63% of the corpus's compile time is the simulation profile behind
  hoisting (`profile_all`, 313 ticks per scenario), on the 24 programs
  where a hoist would cost elements.
- On programs of 1,000+ elements, the median cost per element is 4.14 µs
  with it and 1.45 µs without it; `rules1000` is 0.75 µs.

The fix (deciding moves without simulating the whole program) follows P2,
which changes the same code.

**Fixed in part** on `phase3/scaling`, see the Fix section of the profile
note. Hoisting's profile keeps only the counts it reads (identical
decisions, -26% total compile time), and is skipped when the moves out of
loops that cost elements cost at most 1% of the program and none is hot
(two loops deep or more, or a constant-bound loop that saves 20
evaluations per entry). Corpus compile time 2,489 to 1,652 ms; median 4.00
to 2.24 us per element on programs of 1,000+ elements (target 1.5, not
reached: 18 of 24 corpus programs still profile); 69 of 71 programs
unchanged. Option e in the note reaches 1.36 and changes 20 programs.

**Fixed: nested calls that repeat their argument** (accepted for rc.9 on
2026-12-25; the owner approved the fix on 2026-12-31). `fn dbl(x: Number) ->
Number { x + x }` nested 24 deep took 3.2 GB in rc.9. An earlier note here
said that inlining doubles the program at every level. It does not: equal
expressions are one node, so 20 levels are 26 nodes. Three things followed the
written-out size, which does double, and not the nodes:

* the hoister listed every occurrence of every expression, 56 bytes each: this
  was the memory. It counts them over the nodes now;
* `hoist::replace` made a new copy of a shared expression at each use, so later
  moves no longer saw one expression. It keeps shared what was shared;
* `unnest` rebuilt an array function in another's closure at each use, and gave
  each copy a global variable. One is one now;
* some thirty other walks (counting, pricing, the lints, value ranges)
  entered a shared node once per use: this was the time. `graph::Memo` and
  `graph::any` enter it once.

A program more than 32 times over the element limit is refused (E0501)
without being profiled or written out.

**Nesting is not unlimited.** The hoister has at most 8 temporaries
(`MAX_TEMPS`), so from about 25 levels the output doubles every four:

| Depth of `o = f(f(..))` | 24 | 30 | 36 | 42 | 43 | 60 |
|---|---|---|---|---|---|---|
| Text, bytes | 3,293 | 8,499 | 21,067 | 60,435 | 79,891 | refused (E0501) |

A valid program can so be refused though a smaller form of it exists. The limit
stays (owner, 2026-12-31) until there is a reason beyond such nests.

One `ci` build, `o = f(f(..))`, default goal, one run each:

| Depth | Before: memory, text | After: memory, text |
|---|---|---|
| 10 | 15 MiB, 1,095 bytes | 15 MiB, 719 bytes |
| 24 | 1,614 MiB, 79,579 bytes | 15 to 18 MiB, 3,293 bytes |
| 60 | not run | 15 to 18 MiB |

The first and last change nothing in the output of the 238 programs of this
repository, at any goal. The second and third change 16 at the default goal, 6 at
`--goal speed` and 9 at `--goal size`; each has fewer elements, and their work
together is 0.05%, 0.14% and 0.01% less (simulator, 12 players; single programs
go up by 0.8% at most). Compile time of the 238 is the same.
`tests/nested_calls.rs` compiles 60 levels in 13 kinds of place.

**Still slow:** at `--goal speed`, some array functions nested in each other's
closures. It does not follow depth alone: one form took 3 s at 12 levels and
over 8 s at 14; another 5.9 s at 8 and under 0.1 s from 12. The base took as
long before it refused them (E0500). Probably the profile, which evaluates a
closure for each element at each level; the step was not measured.

Not changed: `v = f(f(v))` is not hoisted, because the statement writes `v`, so
a deep one is refused for its size.

## P4 `p2/compile-speed` (M1)

`6167e57`: rules1000 19.87 → 18.11 ms, identical output.

**Closed:** `6167e57` is already in rc.4 (an ancestor of `v1.0.0-rc.4` and
of `phase3/main`), so the sealed baseline measured it. Nothing is left to
rebase or merge.

## P5 Default-goal optimiser (F7, M3)

From P1: the rewrites that also pay off without `--goal size`. Same
qualification as P1b.

## P6 koth on existing std and the library design note (D0, M2)

Port `examples/koth` onto `Countdown`, `Circle::holders` and `Round`; log
every friction point; write the design note on how libraries own state
and rules (packages, hooks, or relaxing std's rule). Then the `entity` and
`ui` RFCs for design partners.

## M4 Wave B: work order

Started 2026-12-26 on the owner's word, before the next in-game sitting.
The ranking follows what our two modes on std had to work around
([koth](../research/phase3/koth-port-friction.md),
[Lightline](../research/phase3/flagship-friction.md)) and how many of the 18
surveyed projects build the thing by hand. No design partner has ranked it
yet; their word goes before this order.

1. **Match flow** (koth F1 and F2, Lightline L4), on `phase3/lib-flow`:
   - `std::timer::Clock`, a countdown that can pause, in one variable;
   - `std::round::Stage`, with overtime and the end of a match, in one
     variable, "is it being played" being one comparison.

   Added as new types: `Countdown` and `Round` keep their fields and
   costs. No type for best-of-N: Lightline keeps its round wins with each
   team's other state, and a type would add variables, not save them.
2. **A shared scoreboard** in `std::ui` over an array the mode sorts
   (Lightline L2: three `score_row`s sort the lobby in every row, 19,122
   reevaluations a second).
3. **`stats`** (13 projects): counters, streaks, top N. Built on 2.
4. **`modifiers`** (14 projects), on `phase3/lib-modifiers`: `Stack`, the
   effects on one setting in one array variable, multiplied when one
   changes. A running product would take one number, but an effect of 0 %
   could not be taken out of it again. E21 read that damage dealt and
   received multiply, so each has its own `Stack` and nothing combines
   them. Healing Received changes the Heal action, Healing Dealt does not
   (sitting of 2026-12-31); weapon healing is not read.
   Time limits stay with `std::timer`. Effects that add up instead of
   multiplying are left out until a mode needs them.
5. **The gaps Lightline measured**, put before `spawn` on 2026-12-26: a
   `Group` for entities without an owner (L5, done), then a
   zone of constant radius that can move (L3, koth F3, done), cheaper
   checked text creation (L6, done), then live colours in
   the shape helpers (L8, L9, koth F4, done).
6. **`spawn`** (13 projects). The survey counts who has spawn code, not what
   the code is for, and our own two modes need only `Set Respawn Max Time`.
   To be designed once a mode or a design partner shows the need.

Each keeps Principle 3's checklist, ships marked unstable, and leaves
"unstable" only after two outside modes use it. The tutorial is
written ([tutorial.md](../tutorial.md), a cut-down Lightline in five steps); its timing by three newcomers and the first-hour test need
people from outside: the owner's to arrange.

## P7 Variable and element accounting (F measurements, M2)

`overrust stats` reports declared, pooled, struct-field and hoisted
variables, and elements per function, report-only, on migrated programs
and the flagship mode.

**State (implemented on `phase3/accounting`).** `stats --variables`,
`--by-function` and `--json`; the std cost table (D0.3) is
[std-costs.md](../std-costs.md), generated and checked in CI. The
measurements on our own programs are in
[resource-accounting.md](../research/phase3/resource-accounting.md). The
migrated corpus projects and design partners' modes are still to run.

## P8 Semantic diagnostics in under 50 ms on large programs (M1)

After M0 a semantic edit on rules1000 still takes 157 ms: a debounce of
at least 100 ms (so typing does not start a full compile per key) plus a
full check of about 40 ms. Options, measured before choosing: check only
the edited rule and what depends on it (incremental name resolution and
typing per item); cancel a running check when a newer edit arrives, so
the debounce can shrink; cache per-file results keyed on content. Target:
first semantic diagnostics under 50 ms on rules1000 without more CPU per
keystroke than today. Measured with Session 2's LSP harness, release
build.

**State (implemented on `phase3/lsp-incremental`).** Where the time goes on
rules1000 (release, median): a check that finds an error is parse 2.0 ms and
lowering 6.5-6.9 ms (the compile stops there); a valid program continues to
19-20 ms (optimise 0.8, the rest IR passes, analysis and emission). The
157 ms was the debounce (120 ms, 100 ms at least for a large program) plus a
check of 9-14 ms and the syntax parse, not a 40 ms check. Options measured:

- *Cancelling a running check*: a check (9-20 ms) is shorter than the gap
  between keystrokes (30-100 ms), so a newer edit almost never finds one
  running; it would only help programs several times larger, and it costs a
  worker thread and a non-`Rc` cache. Not taken.
- *Caching per file*: parsing is 2 ms of the 9; the cache by content exists
  already for whole programs. A per-file parse cache saves at most 2 ms on a
  multi-file program. Not taken.
- *Incremental checking*: lowering (7 ms) is the part it would save. Not
  needed to reach the target.
- *Shrinking the debounce*: with 50 ms between keys any debounce under 50 ms
  checks at every key (20 checks, not 1). Not taken.
- *Checking the first change after a pause at once* (taken): a change that
  follows a pause as long as the debounce starts a burst, so it is checked
  immediately; the rest of the burst keeps the debounce. An isolated edit
  costs the same one check as before without the wait; a burst of typing
  costs one check more (the first key's) while a check is faster than the
  debounce; after a slower one nothing is checked at once until one is fast.

`examples/edit_latency.rs` measures it over stdio against `overrust lsp`
(see its header); `examples/profile.rs` gives the compiler's phases.

## Open qualification gaps (tracked until closed)

Faults the rc.5 mutation run planted that no qualification check caught
([v1.0.0-rc.5.md](../qualification/v1.0.0-rc.5.md#mutation-of-the-compiler)).
On 1.0.0-rc.5 itself each program behaves correctly; the gap is in the
checks. Accepted for rc.5 by the owner on 2026-12-17, to be closed in
Phase III: a case in the named check that the mutant fails, then the
mutant run again.

| Gap | Fault | The program a check must hold | Check to extend | State |
|---|---|---|---|---|
| M16 | the built-in-type fallback of an unused package's visible impls is false | an unused dependency's `impl KT for Number { fn zz(self) -> Number { return self + 1; } }`, called as `3.zz()` by the mode, compiles (`Global.o = 4;`, as rc.4) | `known` (a compile-succeeds case) and `pkggraph` (a dimension "the mode calls an unused package's impl", against rc.4) | closed 2026-12-17 (0b77cbd2): `known` P3 and `pkggraph` `calls`; the mutant fails 17 cases |
| M18 | an unused package's visible impls are not kept at all | the same program | as M16 | closed 2026-12-17 (0b77cbd2): the same checks; the mutant fails 18 cases |
| M21 | a test's build leaves out a helper package's rules | a test that waits and reads a value a helper package's own rule set (`assert_eq(th::get(), 7)`) passes | `verdicts` (a helper package whose rule a test depends on) | closed 2026-12-17 (0b77cbd2): `known` P4 and `verdicts` `right_tk_rule`; the mutant fails 4 cases |
| M17 | costly items kept through a visible impl | an unused package's impl naming its global and subroutine ships neither | `pkggraph` `fixed/visible-costly` | closed during rc.5 qualification |

Not mutated in that run: `stitch.rs`'s allocation, initial-value moving
and subroutine renumbering; the workspace tests were not run per mutant.

**Before the next release, in VS Code itself:** the extension watches
`**/{*.ovr,overrust.toml,overrust.lock}` since `5a01cdaf`. With a program
open and no lockfile, `overrust fetch` in a terminal must clear E0519 without
a key press, and an edit in a package's file must reach the open program. The
server's side is tested and qualified; the watcher was only checked for syntax.
Done 2027-01-01, in VS Code 1.151 on Windows (`npm run test:vscode:packages` in
`editors/vscode`): `overrust fetch` in the integrated terminal cleared E0519 in
0.9 to 1.6 s, and an edit of the package's file, on disk or unsaved in the editor,
reached the open program in at most 0.5 s, with nothing typed in the program.
With the old watcher (`**/*.ovr` only) the same run fails: E0519 stays. Not run
on Linux or macOS.

## Open correctness work after 1.0.0-rc.7

Accepted for rc.7 by the owner on 2026-12-22 as documented limits, to be
followed up in Phase III. C7-1 and C7-2 give a wrong result without a message;
what is said of their values is the simulator's, not read in game. C7-3 to C7-5
were found while the later fixes were checked, 2026-12-23.

| Id | Fault | Done when | State |
|---|---|---|---|
| C7-1 | A subroutine that a global rule runs, directly, with `start_rule` or through others, reads 0 where it uses `event_player()` or another event value itself, or a `player` variable by its bare name; a write to one is lost. E0504 covers only what the compiler keeps on the player, and event values in the rule itself. | each such use is refused or warned of, naming the rule; no new report where no global rule reaches it, or the rule or call is disabled; refused programs and ways out are documented | fixed on phase3/dev after rc.7 (W0115), qualified 2026-12-23; not in rc.7 |
| C7-2 | Runs of one subroutine that overlap across a wait share its parameters, locals and saved values, and rc.7 names only some: 672 of 6,000 made-up programs, written to provoke it, went wrong with no warning. phase3/dev already warned of all 672 (W0109 on locals); what was left was W0110, recursion that waits, which counted callers and not runs. | the 672 are sorted by cause; each cause is warned of or documented with a reason; false warnings are counted on the repository's programs and do not grow without one | fixed on phase3/dev after rc.7 (W0109, W0110), qualified 2026-12-23; not in rc.7 |
| C7-3 | The debugger shows a caller's local with the value of a called function's local that reuses its Workshop variable; a real `#[subroutine]`'s too (Session 2, 40 of 300 programs with the first fix). Seen in rc.7; 4 of 500 made-up programs. | the caller's frame shows the right value or "not live"; the 500 programs show none wrong | fixed (4e368e59) |
| C7-4 | A watchpoint can stop on the `End` of an `if`, shown at the line of the `if`; a local that ended before it then shows what the body put in its reused variable, with `--no-opt` too. 5 of 600 made-up programs. | as C7-3, for watchpoint stops | fixed (4e368e59) |
| C7-5 | The result of a function is written into an assignment to several players, so it can come out different for each: if it reads the variable (`gs.n = f()`), or is random (`gs.n = roll()`); one that adds to the group's own variable can become a `+=`. Every goal and `--no-opt`; confirmed in the compiled text of rc.6, rc.7, the rc.8 candidate and phase3/dev. The Workshop form was read in game, a compiled program was not. Public in the rc.6 and rc.7 notes since 2026-12-23. A result kept in a declared `global` first is right in all of them; a `let` is from rc.8 on. | `gs.n = f()` gives one value for all at every goal, with `.opy` and `migrate` unchanged | fixed, qualified 2026-12-24 (822e8ce8) |
| C7-6 | Under `--goal size`, a statement moved into `_outline0` keeps the source position of one copy: at the others the debugger shows that copy's line, call stack and locals. | each copy shows its own, or none | fixed (6a445fd9) |
| C7-7 | A parameter of a `#[subroutine]` that nothing reads shows `null` in the debugger. | `<never read>` | fixed (29b9f552) |
| C7-8 | The debug adapter reads `optimize` but no goal: an editor debugs the default build whatever `overrust.goal` says. | the adapter takes a goal, or the documentation says so | fixed (43f5395a) |
| C7-9 | A recursive `#[subroutine]`, in the debugger; two causes, in rc.8 too (Session 2). R1: a saved value is shown wrong when the recursive call is not the first call of the body. R2: a local or parameter that is not needed after the call is not saved, and shows the inner call's value. | recmin.py and rec.py show none wrong and no fewer right values | fixed (a0b13c93) |
| C7-10 | The debugger shows an earlier local's value for a local whose assignment the optimizer dropped (both uses hoisted, `let v = give(); w = v + 2; x = v + 2;`). 2 of 120 made-up programs at the default goal; older than C7-3's fix. | the local shows its own value or `<not live here>` | fixed (799f2653) |
| C7-11 | Under `--goal size`, the debugger shows a caller's wrong values for one step after a recursive call in another's argument returns (`fa(n - 1, g(..), fa(n - 1, ..))`, `g` a `#[subroutine]` written in place); found by Session 2, 1 of 300 made-up programs. The two calls save different sets on `_stack`, matched by the number of the call; with `g` written in place its call is gone and the second took the first's. | the caller's own values | fixed (1c1ad0cb) |
| C7-12 | Under `--goal size`, a `#[subroutine]` written in place at its one call shows as the only frame: the stack lists neither its caller nor the rule. The values are right (Session 2). docs/debugging.md says that subroutines are frames. | the callers are listed, or the documentation says so | fixed (1c1ad0cb) |

`overrust.lock` written whole (`9207c96e`), which is not in rc.7, has had its
macOS run: CI run 51179112878 on `2379f499`, 2,429 passed on macOS and Linux,
the Unix tests of the write among them.

## In-game questions G1 to G10: answered 2026-12-12

Game 2.26.0.0 (build 155905.1); `outline.ow` of `phase3/bench`, 21 of 21
rows passed and each equal to the simulator (evidence:
`C:/OverRust-durable/evidence/sitting-2026-12-12/NOTES.md`). What each
answer lifted is in [size study 9.1](../research/phase3/size-study.md).

| question | answered | result |
|---|---|---|
| G1, G6 | 2026-12-12, 2.26.0.0 | `Last Created Entity` and `Last Text ID` cross a call both ways (rows used `Create Effect` and `Create HUD Text` only): lifted for programs that create them with those, kept for other creating actions and other `Last ...` kinds |
| G2 | 2026-12-12, 2.26.0.0 | a waiting callee keeps `Event Player` for both callers: lifted for a callee that waits itself with `Ignore Condition`, from an each-player rule that reads nothing; kept for the rest |
| G3, G7 | 2026-12-12, 2.26.0.0 | a subroutine sees its caller's `Victim`, `Attacker`, `Event Damage` in damage dealt, damage taken, death and elimination rules: shared between taken, death and elimination; dealt shared with its own kind; other values kept |
| G11 | read 2026-12-17 (G11a-d, 4 PASS); lifted in M3 for `Event Player` alone where every chain of calls starts at an each-player or damage-taken rule, and `Last Created Entity` alone (made by `Create Effect`) where every chain starts at a global rule, the events G11 and G9 read them from: nothing a `Start Rule` reaches; corpus -0.56% at `--goal size`; the rest stays open | the third level for other values and events, `Last ...` across other creating actions, conditional and `Wait Until` waits, other callers of a waiting callee, reads after the call; see size study 9.1 |
| G4 | not asked | nesting beyond 1,001 untested; recursion stays untouched |
| G5 | 2026-12-12, 2.26.0.0 | condition actions test the calling rule's conditions, return one level: the guard stays (one call level tested) |
| G8 | 2026-12-12, 2.26.0.0 | a global rule's call reads `Event Player` as Null: not shared with global rules |
| G9 | 2026-12-12, 2.26.0.0 | `Event Player`, `Victim`, `Event Damage` and `Last Text ID` three levels down, in one rule for damage taken: depth 3 for what was read, else 2 |
| G10 | 2026-12-12, 2.26.0.0 | visual, consistent with a pass (moderate confidence) |

## Questions for the next in-game sitting

From Session 2's follow-ups; each decides whether OverRust changes.
Programs behind a change move to the held-out set's `SPENT.md` first.

1. Does the game accept the hero name `McCree` (OverRust refuses it,
   OverPy accepts it)? **Answered 2026-12-12 (game 2.26.0.0): no.** The
   import is refused ("Expected a hero name after 'Hero(' ", row 2v).
2. Does the game accept `Nearest` where OverRust writes `To Nearest`?
   **Answered 2026-12-12: no.** `Round To Integer` needs the full option
   name (row 2w).
3. Does OverPy's size mode change behaviour, as `compare` reports on 23 of
   48 corpus programs?
4. On the 4 programs where OverPy's default and unoptimised outputs
   disagree at tick 0, which is right?
5. P2 renumbered or dropped `_hoist` temporaries in 13 `verify/*.ow`
   pastes that were checked in game before. Paste them again and check
   that each still loads and behaves as its sheet says.
6. P3 changed `verify/audit.ow` (renumbered temporaries),
   `verify/compressed.ow` and `verify/struct-arrays.ow` (a `For` stop,
   `Count Of(...)`, is no longer held in a temporary). Same check as 5.
   Session 2's qualification of M1 (d6e1813) found 14 of 28 verify outputs
   changed against rc.4, all `compare` same except the expected I5
   self-count in `verify.ovr` (2713 to 2702); `promo-o6` and `promo-o9`
   also changed and join this re-paste list.
   **Added by `phase3/sim-evidence`:** `verify/arrays.ow` changed (R4:
   `rows.index_of(row)` on an array of arrays compiled to the game's
   `Index Of Array Value`, which searches the flattened rows and gave 2, not
   1, in the games of 2026-12-09 and 2026-12-12; it is now compiled to a
   search of each row with `Array Contains`). Paste it again: R4 should
   pass. No other `verify/*.ow` changed. One OverPy corpus program's output
   changed through the simulator's profile (a Bool in an ordered
   comparison, F1q), a different condition order, not a fix; no verify
   paste is affected.
7. Old exports wrote `White` for `Color(White)` and `Interact` for
   `Button(Interact)`. Paste `crates/overrust-compiler/tests/workshop/legacy-export.ow`
   and read Script Diagnostics: does the game charge the bare word (1
   element, as `overrust stats` now counts it as written: 29 for that
   file) or the wrapped value it reads it as (2 each: 33)?
8. In a `Player Left Match` rule, can the leaving player's player
   variables still be read (and are entities it created still alive)?
   Create an effect per player, keep its handle in a player variable,
   then have one player leave: does `destroy_effect(event_player().fx)`
   on `player_left` destroy it, and does the entity count fall? Decides
   whether `entity` cleanup on leave can read the mode's own handles or
   needs a global registry of owners
   ([library-architecture.md](library-architecture.md)).
9. **Rule size (RS1, read 2026-12-12; RS3 open).** What does Script
   Diagnostics' "size of largest rule" measure? The compiler never
   estimated it, and the figure it was compared against (the rule's text)
   was 2.5x too low. The probes by kind (`verify/rulesize/k-*.ow`, manifest
   hash 6991d378) were read 2026-12-12: references were 40% to 3x
   under-costed (a player-read probe read 63 KB against the model's 40, the
   global-read probes were refused), actions were over-costed 3x (13 and 27
   KB against 40 and 85), strings, deep nesting and comments were close.
   `rule_size` is refitted per kind to 22 readings, within 2%, and warns
   (W0503) at 1.05 times the estimate. Still open (RS3), the pastes
   `verify/rulesize/k2-*.ow` (`MANIFEST-k2.tsv`), nothing in them runs:
   - `k2-refg-a/b/c`: 12, 31 and 62 actions of 20 global reads (model 9.7,
     25.1 and 50.2 KB). The global-read probes of the first set were
     refused, so the cost of a global read rests on large rules: the slope
     and its intercept are measured here.
   - `k2-refp-a/b`: 20 and 40 actions of 20 player reads (model 20.0 and
     40.0 KB; the first set read 63 KB for 64 actions).
   - `k2-refs-a/b`: 455 and 1,136 `Call Subroutine(sub)` (model 20.0 and
     50.0 KB): the cost of a bare subroutine name, which no reading
     isolates.
   Import `verify/rulesize/k-empty.ow` between pastes: after a "CUSTOM GAME
   SETTINGS TOO LARGE" the next import fails the same way, however small
   (`verify/rulesize/README.md`). Record each reading, and a refusal, in
   `verify/rulesize/READINGS.tsv`; refit only when they are in.

## Answered in game, 2026-12-12 (game 2.26.0.0)

From `C:/OverRust-durable/evidence/sitting-2026-12-12/NOTES.md`; the
simulator's ledger records each as measured (`docs/fidelity.md`).

- **F1q, F1r:** a False does not order as 0 (`False < 0` True, `-1 <
  False` False; `False == 0` True); Null orders as 0 in every row.
  `num.order-false`. `const-forms` never writes False or True in an ordered
  comparison or a `For` bound.
- **F5a:** `Is Alive(Null)` True, `Is Dead(Null)` False; `Is Alive ==
  !Is Dead` held for Null, the host at hero select (a destroyed bot's reading was low confidence). `world.alive-null`. The skip-if rewrite of
  `Is Alive` as `Is Dead` is safe on this evidence, not enabled.
- **N3:** `asin(2)` is `asin(1)`, not 90 (-183.11 millionths); `acos(-2)`
  -167.85 below 180. `num.trig-domain`.
- **N4:** `3e38 * 10`, `3e38`, `1e30` act as one ceiling M, printed
  100000000. `num.overflow`; M itself is open (`num.ceiling-value`). The
  ceiling begins somewhere in (1e8, 1e30]; the folder no longer folds an operand or result above 1e8.
- **R4:** `Index Of Array Value` searches the flattened haystack for the
  needle's first element; `Array Contains` compares whole elements.
  `array.index-of-flat`, `array.contains-rows`; compiled `index_of` on rows
  fixed.
- **E1 to E3, E5:** texts one pool of 128 counted per text; effects, icons
  and beams one shared 128, apart from texts; freed slots reusable in the
  same tick (a new id was not tested); a creation at the cap sets `Last Created Entity` to Null; an
  icon made for a bot that left no longer exists (`entity.exists-icon-left`).
- **F1a to F1e, F1h, F1i, F2, F4a, F4b, F4d, F4e, F4j:** True reads as 1
  and False as 0 as a Number argument, index, skip count, operand and
  match time; `String Split` on 0 and `==` on texts are case-sensitive.

**Still open:** vector plus or minus a number. F1j and F1k read `v + True`
as 1, `v - True` as -1 and `v += True` as 1 (a number, not a vector), and
`v * True` scales, but the control row `v + 1` sat under the title box
(low confidence). The simulator is not changed. **Request:** a clean paste
of F1j with the rows moved clear of the title, showing `v + 1`, `v - 1`,
`v + True`, `v * 2` and `v += 1` for `v = (1, 2, 3)`. Also open: F1f (the
bot never moved), F4c (line off screen), F4g/F4h (import refused, cause
unknown), F4i (score did not read back).
