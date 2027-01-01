# Status

_Last updated: 2027-01-01, for 1.0.0-rc.10 (released 2027-01-01): programs that were wrong in the
game, the simulator's order of rules, packages and library
parts ([qualification/v1.0.0-rc.10.md](qualification/v1.0.0-rc.10.md)).
1.0.0-rc.9 (2026-12-25) was the second Phase III release, with smaller output at every goal, the debugger, the
simulator and warnings
([qualification/v1.0.0-rc.9.md](qualification/v1.0.0-rc.9.md)).
1.0.0-rc.8 (2026-12-24) was a corrective
release for 1.0.0-rc.7, with one fix, of a value kept in a local and then
assigned to several players
([qualification/v1.0.0-rc.8.md](qualification/v1.0.0-rc.8.md)).
1.0.0-rc.7 (2026-12-22) was a corrective
release for 1.0.0-rc.6, with updates at an array index that may be -1,
writes and waits in a parameter's default, OverPy's
`#!disableOptimizations` and `analyze --deny`
([qualification/v1.0.0-rc.7.md](qualification/v1.0.0-rc.7.md)).
1.0.0-rc.6 (2026-12-18) was a corrective release for 1.0.0-rc.5, with three fixes of programs that were wrong in game, a
fourth found in their review, and W0114
([qualification/v1.0.0-rc.6.md](qualification/v1.0.0-rc.6.md)).
1.0.0-rc.5 (2026-12-17) released the first
Phase III work, on top of 1.0.0-rc.4 ([plan](design/phase3.md); how it was
checked: [qualification/v1.0.0-rc.5.md](qualification/v1.0.0-rc.5.md);
what it changes: the [CHANGELOG](../CHANGELOG.md)). 1.0.0-rc.4
(2026-12-12) released Phase II, on top of
1.0.0-rc.3. How Phase II was qualified, with every accepted limitation,
deferred feature and trade-off:
[qualification/phase2-final.md](qualification/phase2-final.md); the
release checks: [qualification/v1.0.0-rc.4.md](qualification/v1.0.0-rc.4.md).
1.0.0-rc.1 (2026-12-02) released versions 0.1.1 to 0.9.0 and the website
([qualification/v1.0.0-rc.1.md](qualification/v1.0.0-rc.1.md)); what
comes next is in [ROADMAP.md](ROADMAP.md); what each version added: the
reports in [qualification/](qualification/)._

1.0.0-rc.3 (2026-12-09) fixes a miscompile of rc.1 and rc.2: a
conditional value could run statements of the branch not taken
([qualification/v1.0.0-rc.3.md](qualification/v1.0.0-rc.3.md)).

1.0.0-rc.2 (2026-12-03) fixes one miscompile of rc.1: a `for`
counter live across a recursive call in the loop is now E0464
([qualification/v1.0.0-rc.2.md](qualification/v1.0.0-rc.2.md)).

## Working

* New in 1.0.0-rc.10: a list declared without a value starts empty; a method
  on a struct made at the call, and `score_row` with a longer key, read the
  right values; a constant typed `Any` no longer ends where the game refuses
  it (or is E0536); E0550 refuses an element of a row written on several
  players; `use kit::*` brings in `pub` items only; the simulator runs the
  player rules and then the global rules of a tick, in list order, and heals,
  compares and respawns as the game was read to; `overrust.lock` pins plain
  tags and is not moved by other commands; nested calls compile in little
  memory; `Clock`, `Stage`, `board_row`, `Spot`, `Group`, `Streak` and `Stack`
  in the library (unstable), and a tutorial.
* New in 1.0.0-rc.9 (Phase III, second release): every goal drops
  temporaries a program does not need and writes a 0 or 1 as `False` or
  `True` where the game was seen to read it as the number; `--goal size`
  also shares functions, writes subroutines called once in place and never
  gets larger from hoisting; the result of a function assigned to several
  players is one value for all; a `match` or an `if let` can give a struct
  or an enum; the debugger shows a local only while its variable is its
  own, follows recursion and shared code, and debugs the build of
  `overrust.goal`; the simulator assigns to several players as the game was
  seen to; E0506 and E0507 refuse what the game refuses at import; W0115
  names a subroutine that needs an event player and has none, and W0109
  covers locals.
* New in 1.0.0-rc.8 (corrective): `let v = (gs as Any).n + 5; gs.n = v;`,
  with `gs` several players, gives all of them the value of `v`; the
  compiler no longer writes a value into an assignment to several players
  that may change it.
* New in 1.0.0-rc.7 (corrective): `arr[i] = arr[i] + 5` is a Modify only
  where the index is known not to be negative; a write or a wait in a
  parameter's default counts as one in the function that is called; `.opy`
  follows `#!disableOptimizations` for updates at an array index;
  `analyze --deny` fails on its level and surer.
* New in 1.0.0-rc.6 (corrective): a function called in an argument the
  game keeps evaluating (HUD and in-world texts, effects, chases,
  `start_*` actions, `wait_until`) is inlined as one expression and
  follows the values it reads, and W0114 names an argument whose value
  is computed once; an array literal of structs reads each element
  before a later element's call runs; a branch not taken runs no loop; a
  random field of a struct read twice is drawn once.
* New in 1.0.0-rc.5 (Phase III, first release): programs that were wrong
  in game fixed (default arguments, `left` rules, subroutine arguments,
  `index_of` on nested arrays, folding at the number ceiling); tests no
  longer change the mode they test, and a test runs against the mode
  exactly as `compile` gives it; `--goal size` outlines repeated code
  into subroutines; the unstable libraries `std::entity` and `std::ui`
  (provisional APIs, explicit glue rules); W0503 for rules near the
  game's size limit.
* New in 1.0.0-rc.4 (Phase II; [design](design/phase2.md)):
  generic functions and structs, traits with default methods, and `impl`
  on built-in types ([F](qualification/phase2-F-generics.md)); `Option`
  with `if let`, `let .. else`, `match` and `?`, for `Option<Player>` only
  ([B2](qualification/phase2-B2.md)); enums with payloads and exhaustive
  `match` ([B3](qualification/phase2-B3-part2.md)); closure parameters on
  inlined functions ([B4](qualification/phase2-B4.md)); `#[each(...)]` on
  rules, variables, functions and constants ([B5](qualification/phase2-B5.md)).
* New in v0.7 (details in the [qualification report](qualification/v0.7.0.md)):
  * **Packages** ([packages.md](packages.md)): `overrust new`, `add`,
    `remove`, `update`, `fetch` and `tree`; Git (https and ssh) and folder
    dependencies; minimal version selection, one copy of each package;
    `overrust.lock` pins commits and SHA-256 content hashes, so a moved
    tag or a changed cache cannot change a locked build; `--locked` and
    `--offline`.
  * **Namespaces**: `use`, `pub`, `pkg::item`; a package may use only what
    its manifest lists (E0510-E0518).
  * **Budgets**: a dependency costs only what the mode reaches; its
    variables carry its prefix; libraries may not pin slots or set lobby
    settings; `overrust tree` shows each package's elements, rules and
    variables.
  * **`std`**: math, vec, players, timer, zone, round, stats and hud, built into
    the compiler with no variables or rules of its own, each with tests
    run in the simulator ([std.md](std.md)).
* New in v0.5 (details in the [qualification report](qualification/v0.5.0.md)):
  * **A source-level debugger** on the simulator (`overrust debug`, and
    the VS Code extension's `overrust` debugger through `overrust dap`):
    breakpoints with conditions, hit counts and logpoints; stepping over,
    into and out of functions, inlined ones included; step back and
    reverse continue by deterministic replay; locals, globals, player
    variables and expressions; watchpoints that name the line that
    changed the variable; stops on server crashes, too-deep calls and
    failed asserts ([debugging.md](debugging.md), the
    [design note](design/v0.5-debugger-and-mcp.md)).
  * **`overrust trace`**: what a run did, action by action, or where the
    work went (`--summary`).
  * **`overrust mcp`**: the compiler, analysis, tests, simulator,
    profiler, tracer and debugger as Model Context Protocol tools for AI
    agents.
  * What the debugger shows is the simulator's model of the game: it is
    as faithful as `simulate` and `test`, no more.
  * **Debugging changes nothing, and shows what the program computes**,
    checked against programs nobody wrote by hand:
    * random v0.3 programs compile to the same Workshop text and
      diagnostics with and without debug info, in every compile mode, and
      a run observed as the debugger observes it (every argument
      evaluated, every variable read, before every action) is identical
      to an unobserved one, on the corpus and random programs
      (`overrust-compiler/tests/debug_neutral.rs`);
    * stopped on each random program's checks, the debugger shows every
      global and local with the value an independent model of the
      language computes (`overrust-debug/tests/model_values.rs`);
    * a `continue` nested in a branch: breakpoints, stepping and values
      across the compiler's `if` rewrite, optimised and not
      (`overrust-debug/tests/split_if.rs`).
* New in v0.4 (details in the [qualification report](qualification/v0.4.0.md)):
  * **Static analysis of the program the game runs** (after
    optimisation): loops that can run forever without waiting, heavy
    stretches between waits, recursion without a wait, event feedback,
    texts and effects never destroyed, too many texts at the start,
    arrays that only grow, values another rule changes during a wait,
    rules that never run, and more (W0601 to W0614). Each finding says
    how sure it is: proven, possible or heuristic
    ([diagnostics.md](diagnostics.md#static-analysis), the
    [design note](design/v0.4-static-analysis.md)).
  * **`overrust analyze`**, with `--all`, `--deny LEVEL` for CI,
    `--simulate` (W0650 to W0653 from simulated games) and the heaviest
    stretches of work between waits. `compile`, `check` and the editor
    show the proven and possible findings; the editor shows heuristic
    ones as hints. `#[allow(W06xx)]` silences a code in a rule or
    function, and `#[allow(W0503)]` the rule-size warning of a rule.
  * `text_count()`, `entity_count()` and the modification counts follow
    what create and destroy actions do, in `simulate` and `test`.
  * The limits the analysis uses (128 texts, 1,000 array elements) are
    community figures until `verify/limits.ow` has run in game.
* New in v0.3 (details in the [qualification report](qualification/v0.3.0.md)):
  * **Subroutine parameters and results**, with recursion where it is
    correct without a call stack (E0464 otherwise). See
    [language.md](language.md#subroutines) and the
    [design note](design/v0.3-calling-convention-and-structs.md).
  * **Structs** with methods and arrays of structs, stored one variable
    per field ([language.md](language.md#structs)).
  * The calling convention's game behaviour is the simulator's
    prediction until `verify/calls.ow` has been run in game.
* New in v0.2 (details in the [qualification report](qualification/v0.2.0.md)):
  * **Source maps.** `compile --source-map` records where each output line
    came from, through optimisation and inlining
    ([source-maps.md](source-maps.md)). `simulate`, `cost`, `test`,
    `explain` and the editor name `file:line` throughout.
  * **`overrust test`.** It runs `#[test]` functions in a scripted test
    world, with per-test settings, seeds, failure reports and JSON and
    JUnit output ([testing.md](testing.md)). The world's event semantics
    are the simulator's predictions until `verify/events.ow` has been run
    in game.
  * **`overrust explain` and `--no-opt=PASS`.** They show elements by
    rule, by line and by optimisation pass.
  * **Editor.** Element hints are shown at the end of each line. *Run
    Tests* and *Explain Optimisation* have been tested headlessly, not
    yet in a VS Code window.
* Language server (`overrust lsp`, decision D24) and VS Code extension
  (`editors/vscode`): diagnostics from the compiler itself, quick fixes for
  "did you mean", hover with types, signatures, doc comments and Workshop
  names, go to definition, references, highlights, rename (declared names
  only, names inside format strings included; refused where it would
  change what a name means), completion (variables, locals, functions, catalog actions and
  values, `Enum::` variants, `.` methods, `on` events), signature help,
  formatting, document symbols. Programs spanning `mod` files work from
  any of their files. No dependencies; 25 to 30 ms per request on the
  16,500-line stress file. The extension adds *Compile and Copy Workshop
  Code*, *Simulate* and *Cost Profile* commands, a TextMate grammar
  (checked on 280,000 tokens of the repository's programs), snippets and
  format on save. Packaged with `vsce`. It was tested by hand in a VS Code
  window for v0.1.0; see the
  [qualification report](qualification/v0.1.0.md#requalification).
* [Getting started](getting-started.md) guide and three examples
  (`examples/`), kept compiling cleanly by a test.
* `overrust cost` shows where each rule comes from (`file:line`): compiled
  rules carry their source item through every optimisation.
* Full pipeline: parse → type check/lower → optimise → allocate → count →
  emit, plus the `overrust compile | check | stats | fmt` CLI.
* Source printer and formatter (`overrust fmt`, `--check`): comments,
  literal spellings, parentheses and single blank lines survive; a
  statement with a comment inside an expression is kept as written,
  re-indented. The formatter reparses its output and refuses to write
  anything whose tree or comments differ from the input. Tested on every
  `.ovr` file in the repository (same compiled output, idempotent), on
  generated trees (the printer adds exactly the parentheses a tree needs)
  and in the fuzzer. 46 ms for the 200 KB, 1,000-rule workload.
* Workshop text parser (`overrust-workshop/src/parse.rs`): reads pasted
  Workshop text, in infix and function form, into the compiler's IR.
  Names with spaces and punctuation are joined against the catalog,
  ignoring case. Missing arguments take the catalog defaults, and an
  unclosed block ends with its rule. Every program in the repository,
  compiled in five output modes, parses back to identical text with the
  same element count. Fuzzed programs also round-trip. Mutated Workshop
  text never crashes it. It reads every OverPy, WrightKit and OSTW
  benchmark output, and the element counts it gives them match
  `bench/wsstats.py` exactly on all 20 files. It parses the 1,000-rule
  outputs in 5 to 8 ms.
* Language: globals, player variables, `#[index]`, consts, enums, inlined
  functions, `#[subroutine]` with parameters and return values (0.3),
  structs with methods and arrays of structs (0.3), rules with events,
  filters and `when`,
  `if/while/loop/for/match/break/continue/return`, locals, compound
  assignment, array push/remove, closures over arrays, method sugar, named
  and default arguments, `format!`, string concatenation and auto-splitting,
  `settings {}`, `mod` files.
* Optimisations (default, safe): constant folding (only when 32- and 64-bit
  arithmetic agree), constant vector arithmetic, boolean simplification
  (never merging `random*` values), constant `if`/`while` elimination, dead
  code after `Abort`, per-rule local slot sharing, and, verified in game on
  2026-11-28: omitting the `End` of `If`/`Else` blocks that close a rule (A7; loops
  always keep theirs, since their `End` jumps back),
  dropping zero initialisers of globals (A2) and of player variables
  (P1), named vector constants (A3),
  `x[0]` → `First Of` (A4), folding division/modulo by zero (A5) and
  out-of-range indexing (A6), writing integer constants into format
  strings (A8), and folding negative modulo with truncation (I1).
* Cross-rule shared temporaries: locals not live across a wait share
  variables across rules (verified in game, check A1, 2026-11-28).
* Single-use locals are written where they are read
  (`src/substitute.rs`) when nothing between the two can change the
  value: only assignments to other variables in between, no wait, no
  randomness, not into a loop, a lambda or a re-evaluating action. Saves
  elements and work.
* Hoisting (`src/hoist.rs`): an expression evaluated by several statements,
  or by a loop on every iteration, is evaluated once into a temporary
  before them, when nothing in between can change it (no wait or call,
  no assignment to what it reads, no action on the world if it reads the
  world, not in lambdas or re-evaluating actions). Temporaries are shared
  by every rule (check A1). Each move is priced: elements saved, and
  simulated work saved or added per second, at the goal's rate; only
  moves that pay are made. With the substitution above, King of the Hill
  786 → 777 elements, verify mode 2,210 → 2,145, the 87,602-element
  stress program → 86,102.
  Reproducibility: for a program whose hoisting is profile-driven (a stake over 1% of its elements, or a hot loop), the default goal's output depends on the simulator's version, so any simulator change can change its compiled output (behaviour-preserving, as `compare` shows).
* Optimisation goals (`--goal size|balanced|speed|<rate>`, `src/goal.rs`):
  the exchange rate between elements and simulated work, in elements per
  action per second. `size` takes every element saving, `speed` no
  trade that adds work, `balanced` (default) 0.25. Outlining and hoisting
  are priced with it. A profile is taken only when a decision depends on
  it: always for `speed`, and for `balanced` only when a move out of a
  loop costs elements, so most programs compile without one.
* Scenarios (`src/sim/scenario.rs` in the Workshop crate, `--scenario`):
  `duel` (1 v 1, quiet), `skirmish` (2 v 2, the default world, dense in
  events), `full` (6 v 6) and `brawl` (6 v 6 in heavy combat), with
  common events (damage, healing) and rare ones (deaths, eliminations)
  at separate rates. Profile-guided decisions take the envelope of the
  profiles in `skirmish`, `full` and `brawl` (or the scenarios named):
  each cost is charged at the most any scenario shows and each saving
  credited at the least, so a decision must pay in every scenario. The
  scenarios are profiled in parallel threads.
* Profiling records, besides how often each action runs, the values each
  action evaluates and, per rule condition, its checks, values and how
  often it is false. While profiling every condition is evaluated at every
  check (those after a false one quietly: not counted, random state
  restored), so the statistics do not depend on the current order; and
  which combination of results came up, so the cost of any order follows
  exactly, correlations included.
* `overrust cost FILE` is a profiler. It reports elements, and simulated
  work per second in each scenario (actions, values in actions, rule
  condition checks, values in conditions, busiest tick); server load is
  not estimated until the runtime calibration has run. Since v0.9 it
  counts work by class (custom strings, subroutine calls, raycasts, array
  elements visited, entities created and destroyed, ...), counts rule
  conditions under a second, unverified "on change" model beside every
  tick (`--conditions` picks the one the rankings use), estimates the
  Server Load with its interval from a prices file measured in game
  (`--prices`; none ships), and writes JSON (`--json`). It ranks the
  busiest rules, the costliest rule conditions and the costliest actions,
  each in its heaviest scenario, and suggests changes with their predicted
  saving: a better condition order; an each-player rule whose conditions
  do not depend on the event player (checked once per player); a loop that
  waits every tick.
* `long-strings` (check A15, `verify/strings-numbers.ow`), a default
  pass since Phase II ([promotion](qualification/phase2-long-strings.md);
  `--no-opt=long-strings` turns it off):
  custom strings are filled to the documented 128 characters instead of
  125, by merging a nested string back into its parent where the result
  keeps to 128 characters and 3 fields, as OverPy writes them. The
  behaviour is the same on every corpus program; the OverPy corpus loses
  3,310 elements in all (989,964 → 986,654), and the bots example
  8,291 → 7,151 (OverPy's own build: 7,158). A15 passed in game
  (2026-12-01): the game keeps 128 characters. It was made a default in
  Phase II, the period after the v1.0 feature freeze.
* Experimental `f32-fold` (check A16, same file): number arithmetic on
  literals is folded when the result is exact in 32-bit precision, the
  precision check I2 measured, instead of only when 32- and 64-bit agree
  (`0.5 / 0.7` → `0.71428573`, which the game reads as its own 32-bit
  result). The OverPy corpus loses 2,144 elements; with `long-strings` as
  well, 5,454 (989,127 → 983,673), and OverRust's build is smaller than
  OverPy's on 62 of 100 programs instead of 54. The behaviour is the same
  on every corpus program. A16 failed in game (2026-12-01): `1 + 0.00001
  == 1` is True, so the game's `==` has a tolerance and the fold's premise
  (comparisons are exact) does not hold. It stays experimental.
* Experimental `condition-order` (runtime check S12): rule conditions are
  reordered when the profiles show another order is cheaper in total and
  no more expensive in any scenario (exhaustive up to 6 conditions,
  cheapest-per-falsehood beyond). The behaviour is the same; the saving
  assumes the game stops at the first false condition. Measured (values in
  rule conditions per second, skirmish / full): King of the Hill 8,292 →
  7,789 / 17,829 → 17,324; the 1,000-rule workload 454,982 → 446,482 /
  1,168,521 → 1,160,021. Most hand-written rules already put a cheap
  condition first; the gain is small but free. Since Phase II S3 its
  profiles count only the checks the game makes (the strict on-change
  model, check A19s), which changes its decision for 127 of about 3,650
  reordered rules ([qualification](qualification/phase2-condition-order-strict.md)).
  These counts, too, are to be measured again
  ([erratum](qualification/errata-rule-order-work.md)).
* Promoted to defaults on 2026-11-29, after checks A9 and A12 passed in
  game: `!is_alive(p)` → `Is Dead(p)` (and back), and `len(all_players(t))`
  with its living, dead and hero forms → `Number Of Players(t)` and the
  other `Number Of` values (one element instead of two).
* Promoted to defaults in v0.9, after the promotion audit of 2026-12-01
  and the user's approval: `living-players` (O9: the filters of `All
  Players` on being alive, dead, on or off the objective or on a hero
  become the built-in lists and `Number Of` values) and `loop-builtins`
  (O6) in a conservative form that does not assume the first rule runs
  first in the first tick. `--no-opt` turns both off;
  `--no-opt=living-players` or `--no-opt=loop-builtins` one alone. Their
  saving is measured on synthetic workloads only (O6 -3.8 / -4.3, O9
  -17.4 / -18.2 load units); in real modes it is not measured.
* Experimental optimisations (`--experimental`):
  * v0.9's server-load passes, each alone with `--experimental NAME`:
    `operand-order` (O2), `event-filter` (O3), `no-churn` (O7, never `Start Accelerating` or
    `Set Status`), `reevaluation` (O8) and `inspector-off` (O10);
    `packed-structs` (Phase II A5) keeps each struct variable in one
    array variable, as `#[packed]` does for one struct; `const-tables`
    (Phase II B6) sets each constant array written more than once in one
    global at the start (the in-game load check did not show it neutral);
    `loop-builtins` adds the first-rule case to the default O6. What
    each rewrites, what it assumes and which check decides it:
    [optimisation.md](optimisation.md). The simulator finds every one
    behaviour-neutral (rewrite and near-miss tests, the differential
    tests, 2000 generated server-load programs, the corpus); what any of
    them saves on the game's own load reading is not yet known.
  * `outline` (check A10): action sequences that repeat move into generated
    subroutines when that saves elements (`src/outline/`). Each run of an
    outlined sequence adds a `Call Subroutine`, so the compiler profiles
    the program in the simulator (5 simulated seconds, about 11 ms for
    1,000 rules) and charges each candidate 0.25 elements per call per
    second; sequences that run every tick stay in place. Measured in the
    simulator (`examples/outline_cost.rs`), 1,000-rule benchmark: 24,638 →
    14,768 elements with +33% actions per second, where outlining by
    elements alone gives 14,609 with +62%; 100 rules: 1,876 elements and
    +24% against 1,867 and +44%. King of the Hill 786 → 785. A property
    test outlines random programs, inlines the calls back and requires the
    original program.
    Since P1b step 1 `--goal size` runs it (rate 0, no profile): 3.00% fewer
    elements on the corpus than the default goal; since steps 2 to 4 it
    also writes 0 and 1 in the Number slots read in game as `False`/`True`, a one-action `If`
    as `Skip If`: 3.74% on the 48 corpus programs (string tables stay as
    written under `--goal size` until Q-P1 is read). Since M3-a it also
    writes a subroutine called once in place of its call and compiles a
    function called twice or more as a subroutine where that is smaller:
    3.92%. The size goal puts elements first and keeps no bound on the work
    it adds. Against the default goal in 1.0.0-rc.9 (2026-12-25): corpus,
    summed, +0.40% at 60 s and +0.27% at 300 s, one program +3.53% and
    +1.33%; in-repo test programs, summed, +3.0% at 60 s, 71 of 139 more, at
    most +88.4% (`tests/behaviour/fields_v03.ovr`, 300 s). On 2026-12-19,
    before later changes: +0.28% at 300 s, one program +3.80% at 60 s,
    in-repo at most +31.2% (`tests/behaviour/checks.ovr`), probes written for
    it +20.3%. See [optimisation.md](optimisation.md). These work figures are
    from the simulator's rule order before 2027-01-01
    ([erratum](qualification/errata-rule-order-work.md)). In the corrected
    simulator, 1.0.0-rc.10 over 60 s: corpus +0.048% summed, 30 of 42 programs
    more, the worst +0.66%; in-repo 79 of 152 more.
* `--portable`: output WrightKit also reads (every `End`, no `^=`);
  `bench/wright_check.py` checks every test program in that mode.
* `continue` never emits the Workshop `Continue`, which hangs inside an
  `If` (found in game, 2026-11-28): the statements after an `if` that
  continues move into the branches that fall through.
* `x = x op y` (also `a[i] = a[i] + y`, and `y op x` for commutative
  operators) is emitted as one Modify action. Not when the index is random,
  nor when it may be negative: at index -1 a read gives 0 and a Modify reads
  the first element.
* A function may end in an `if … { a } else { b }` value; such functions
  are pure and usable in conditions.
* A player is accepted wherever a vector is expected (its position), as in
  the Workshop.
* Locals read by actions the game keeps re-evaluating (HUDs, in-world
  text, effects, `chase_*`, `start_*`) are pinned to their own slot.
* `element_count!()` evaluates to the program's final element count.
* In-game verification mode in `verify/` (see its README).
* OverPy projects compile as they are (`overrust compile main.opy`), and
  `overrust migrate` translates them to OverRust. The front end is
  written from OverPy's documentation and observed output, not from its
  source; see [overpy.md](overpy.md) for what is supported. On a corpus of
  100 public OverPy programs, OverRust's build behaves as OverPy's own on
  89, the migrated source on 89, and OverRust's build is smaller on 54
  (the table in overpy.md).
  The language server and the VS Code extension check `.opy` files too.
* `overrust decompile` turns Workshop text (from OverRust, OverPy, OSTW,
  WrightKit or by hand) into formatted OverRust: operators, `+=`,
  `.push`, `if/else if`, `while`, counting loops, `format!`, enum paths,
  trailing defaults dropped. Where the Workshop mixes types (OSTW writes
  `Empty Array` for 0) it adds `as Any`. Decompiling and recompiling
  every benchmark output never adds elements; OSTW's outputs shrink
  (rules100: 2,724 to 2,606).
* `overrust simulate` runs a program in a simulator of the Workshop: rules,
  conditions, waits and their behaviours, subroutines, variables and the
  pure values, in a world of four players whose events fire on a fixed
  schedule. It prints every action on the game and the work done (actions
  and values evaluated, per tick and in the busiest tick).
* The simulator has a world: health, maximum health, position and life
  of each player, changed by `Damage`, `Heal`, `Kill`, `Resurrect`,
  `Respawn`, `Teleport` and `Set Max Health`, and read by `Health`,
  `Max Health`, `Normalized Health`, `Position Of`, `Is Alive` and the
  player lists. Before it, an optimisation that moved a `Health` read
  across a `Damage` passed every test; now it fails (planted and caught).
* From the sitting of 2026-12-09 and the batch of 2026-12-10, the
  simulator gives each hero its measured health, armour and shields
  (55 heroes); keeps at most 128 effects, beams and icons (taken to be shared);
  removes a bot's own entities when it leaves; and resumes the waits that
  end in a tick before it checks the global and then the player rules'
  conditions (schedule.ow Q2). How armour reduces damage, the movement
  actions (ignored), and the server-load prices stay out of Phase II;
  `docs/fidelity.md` lists what each rests on.
* Numbers are 32-bit in the simulator, and text shows non-integers with
  two decimals, as measured in game (checks I2, I4).
* The simulator is checked against the game: `verify/observed.txt` holds
  what the game showed for every row of the verification mode, and
  `tests/conformance.rs` runs the mode in the simulator and requires the
  same results (26 rows). This reference comes from the game alone, so a
  belief the compiler and the simulator share cannot pass it.
* Differential tests: every repository program, compiled with each
  optimisation setting (each experimental flag alone and all together,
  portable), behaves exactly like its unoptimised build in the simulator,
  and so does its decompiled-and-recompiled form. The fuzzer checks the
  same for every mutated program it compiles.
* The constant folder is checked against the simulator on random
  expressions; a self-checking program (`tests/behaviour/checks.ovr`, 61
  hand-computed checks) judges lowering, which every mode shares.
* Against Rust's semantics: `tests/differential.rs` generates random
  two-rule programs (assignments whose index and value call functions,
  arrays copied and changed, `for` over arrays the body changes,
  functions that change globals, waits between rules, `break` and
  `continue` in nested branches, `loop`, subroutine calls, `match`
  expressions, 2D arrays, closures, `*`/`min`/`max`/`abs`, and player
  rules on player variables) and runs each the way Rust would in a model
  interpreter; the simulator must show the same values in every
  optimisation mode and with every local in a variable of its own.
  40,000 programs pass; the build before the first fixes failed about
  one program in seven, and the build before the nested `continue` fix
  fails 8 of 2,000. A failing program is reduced automatically to a
  small one that fails the same way. Each program is also compiled with
  every combination of the default passes (`--no-opt`) and each
  experimental flag alone.
* Rule conditions: `tests/conditions.rs` generates programs whose `when`
  conditions (comparisons, `&&`/`||`/`!`, `min`/`max`/`abs`, inlined
  functions, array closures; global and player rules; `AbortWhenFalse`
  and `RestartWhenTrue` waits) watch globals a driver rule changes over
  time. When a rule fires depends on the game's scheduling, so the oracle
  is the reference build (unoptimised, every local in its own variable):
  every mode must report the same firings and values. 20,000 programs
  pass; a planted fault in `&&` splitting is caught and reduced to a
  24-line program.
* v0.3's language: `tests/structs_differential.rs` generates programs
  with nested structs (a struct of structs of structs), `&self`, `&mut
  self` and `self` methods, struct literals with fields in any order,
  struct update syntax, arrays of structs, subroutines with parameters
  and results (in arguments and operands, waiting, calling each other,
  tail-recursive, player subroutines), inline functions that change
  globals, and loops with `break` and `continue`. An independent model
  of Rust's semantics (`tests/v03/model.rs`) writes the expected value of
  every global, field, array element and top-level local into the
  program as checks, so a bug every compile mode shares still fails.
  Every mode, and every local in a variable of its own, must pass every
  check: 20,000 programs pass in every mode (500 run by default). It found the E0475 fix above and the order of
  struct `==` (wrong in every mode alike); turning off
  the settling of struct literal fields fails 109 of 300 programs, and the
  first is reduced to a one-line assignment. `STRUCTS_SEED=n` reruns one
  program; failures are reduced automatically.
* Slot sharing is checked against `Options::isolate_locals` (every local
  in a variable of its own): the corpus must behave the same in every
  mode. A colouring that shares a live slot fails 139 of 200 random
  programs and `checks.ovr`.
* Arguments the game keeps evaluating (HUDs, effects, `chase_*`,
  `wait_until`) are checked to stay live reads
  (`tests/behaviour/live.ovr`), and nested `continue` and `break`
  against hand-computed values (`tests/behaviour/control.ovr`).
* `for global i in a..b` and `for p.i in a..b` count in a declared
  variable; `e as T` casts; `r#loop()` names keyword-named actions.
* Tests: unit tests, golden tests (programs, experimental output, pinning,
  diagnostic cases, verification mode up to date) and a mutation fuzzer.

## Performance regression baseline

`tests/perf_baseline.rs` compiles six reference programs under each goal
and records their elements and simulated work (actions, values, values in
conditions per second, in `skirmish` and `full`) in
`tests/perf/baseline.txt`. A figure that gets worse fails the test; one
that gets better asks for the baseline to be re-blessed, so each gain is
recorded in the history.

## Measured

Release build, Windows, one run each (not yet a rigorous benchmark):

| Input | Lines | Time | Notes |
|---|---|---|---|
| `features.ovr` | 50 | ~1 ms | 143 elements |
| `bench/gen/big.ovr` (generated) | 16,500 | ~18 ms | 1,502 rules, 87,605 elements; 2 pooled slots for 1,500 locals |

Binary size: about 4.2 MB on Windows for v0.7.0 (`x86_64-pc-windows-msvc`, `lto = "fat"`, `strip`).

## Needs in-game verification (human)

New in 0.9: the load harness v2 (`verify/load/`, one paste per
experiment, about 4 minutes each) and the behaviour checks
`verify/v09.ow` (A22, A24, A26, A27). Both ran on 2026-12-01; see
`docs/qualification/v0.9.0.md`, "In game". The harness first had to be
fixed: the game closes a server on work inside single ticks (a burst of
`Nearest Walkable Position`, O7's re-issues every tick), not on the
average readout. Results: O6 (`loop-builtins`), O7 (`no-churn`, measured
every 4 ticks) and O9 (`living-players`) save load in two sessions; O2,
O3, O8 and O10 show no saving; O4 shows that a global rule is cheaper,
but `global-rules` proves no case safe. The derived prices do not fit
the cost model (some come out negative), so `overrust cost --prices`
has no usable prices file yet. Still to do in game: prices that fit,
O7 at every tick, and an A/B of a real mode for the two defaults.

The promotion audit of O6, O7 and O9 (`verify/promo-*.ow`, 2026-12-01)
checked every transformation in game. O9 held in Control, Escort,
Deathmatch and Skirmish, including players on the objective. O6 held
in game and in 2000 generated typed programs. O7 lost `Start
Accelerating`, which the game stacks, and `Set Status`, which did not
reproduce. The user approved `living-players` and `loop-builtins` as
defaults; they are (O6 conservatively, see above). `no-churn` stays
experimental.

New in 0.4: the limit verification mode, `verify/limits.ow`
(instructions in `verify/README.md`). L1 measures how many HUD texts
exist after creating 200 (the analysis uses the community figure of
128), L4 how many elements an array keeps of 1,100 (1,000). L2 and L3
check what `Text Count` and `Entity Count` count, L5 that a leaving
bot's looping rule stops, L6 that a text only it saw stays. Results go in
`verify/limits-observed.txt`.

New in 0.3: the call verification mode, `verify/calls.ow` (instructions
in `verify/README.md`). It checks what the subroutine calling convention
assumes beyond checks E6, A10 and Q3: a waiting subroutine holds up its
caller (C1), `Abort` in a nested subroutine returns one level (C2), a
subroutine can call itself 10 and 50 levels deep (C3, C4), and a call
during a wait overwrites a parameter (C5, the W0109 hazard). C6 shows how
deep the game lets calls nest. The simulator passes all of them. Results
go in `verify/calls-observed.txt`, which `conformance.rs` then holds the
simulator to. Structs need no new check: they use only actions earlier
modes already ran in game.

New: the event verification mode, `verify/events.ow` (instructions in
`verify/README.md`). It checks the event semantics of `overrust test`'s
world (rows T1 to T17: event values, death credit, joining and leaving,
buttons, heroes, scores, event timing and dropped events). Each row
states the simulator's prediction, and the simulator passes all of them;
until the game has run it, those behaviours are marked *awaits the game*
in `docs/testing.md`. Results go in `verify/events-observed.txt`, which
`conformance.rs` then holds the simulator to.

New: the server-load calibration mode, `verify/runtime/runtime.ow`
(instructions in `verify/README.md`). It measures the real cost of eleven
constructs through the game's `Server Load`, and answers two questions
the simulator currently assumes: whether the game checks every rule's
conditions every tick (S13/S14), and whether it stops at the first false
condition (S12). Until it has run, simulated work is counted, not priced,
and the goal rates (0.25 elements per action per second, a value worth
0.25 actions) are first estimates.

All open assumptions are now checked by one custom game: `verify/verify.ow`
(instructions in `verify/README.md`). It reports PASS/FAIL per assumption,
a report code, and measurements (negative modulo, precision, element count).
Until a check passes, the matching optimisation stays behind
`--experimental`.

Measured in game on 2026-11-28 (verification run, 20 of 20 checks
passed): `-7 % 3` is -1 (truncated), `16777216 + 1` is 16777216 (32-bit
numbers), `sqrt(-4)` is 0, `0.1 * 3` displays as 0.30. `Damage` and
`Heal` with no source change health but fire no event; with a player as
the source they fire, after the rule waits (A1 passed, 22 of 22 checks).
WrightKit's cost model agrees with ours on the calibration files but
counts 9 fewer on King of the Hill.

Every golden output (`tests/cases/*.ow`, 15 files) imported without
errors on 2026-11-29, and the editor's element count matched OverRust's on
all 15 once two corrections were made: disabled rules, conditions and
actions count in full, and a game `String(..)` costs one more element.
The alpha checks (`verify/alpha.ow`) showed that `Abort` in a called
subroutine returns to the caller and that Null shows as `0` in text; the
simulator now does both, and `conformance.rs` checks it against the
game's rows.

In-game run of 2026-11-29 (`verify.ow`, 25 of 27 passed; recorded in
`verify/observed.txt`, which the conformance test holds the simulator
to):
* Passed: A9, A10, A12 (the `is-dead` and `player-counts` rewrites are
  now defaults); I6 (`False * 1` shows `0`); I8 (`Custom Color(255, 255,
  255, 255)` is the same white as `Color(White)`).
* A13 failed against the simulator's guess: `String Slice` rounds its
  start and length (1.5 → 2, row I9 of the second run) and ends at start
  + length before clamping, so `(-1, 2)` is one character; `Char In
  String` rounds its index too. The simulator now does this.
* A11 failed: arithmetic with `True`, `False` and `Null` and `+= True`
  act as 1, 0 and 0, but a number compared with a boolean compares as a
  boolean (the second run: `7 == True` and `2 == True`). The simulator
  now does this; the optimiser never compared the two.
* I7: a literal `Null` as HUD text shows nothing, like `""`; a variable
  holding `Null` shows `0`.
* A14 (`verify/lone-else.ow`) passed: a lone `Else If` or `Else` jumps to
  its `End`, as W0705 assumes. The game keeps it as written.
* I5: OverRust predicted 2681 elements, the editor showed 2682 (one off;
  2623 / not read on the first run). Recounted with the corrected model
  (disabled items, game strings) the pasted version is still 2681; the
  cause of the last element is not found. The six calibration pastes and
  the 15 golden outputs match exactly.
* A1 Kill: on the second run the death event never fired, so the check
  now reports that as inconclusive instead of failing.
* The simulator modelled two values wrongly, and the game's run caught
  it: `Victim`, `Attacker`, `Healer` and `Healee` are the event player in
  their events (A10), and `Number of Heroes` counts the players on the
  hero (A12).
* Calibration: all six files count exactly what the cost model predicts
  (2, 2214, 770, 2124, 2313, 5), so the twelve constructs it covers are
  priced right. A first `cal2` was refused: `Event Player` in an
  `Ongoing - Global` rule. OverRust compiled such rules without complaint;
  it now refuses them (E0504), and `cal2` uses `Host Player`.
* Server load (`runtime.ow`, first run): the load moves by about ±4
  between stages, more than most constructs cost at 100 repetitions a
  tick. Only `Custom String` (+13.9 over the empty loop, about 2.2 load per
  1,000 a second) and 200 extra rule instances (four Ana bots, +33) stand
  out. Whether conditions stop at the first false one (S12, +5.9) and the
  cost of a subroutine call are not yet readable, so `condition-order` and
  `outline` stay experimental and the outlining price stays 0.25 elements
  per call per second. The next run needs heavier or longer workloads.

Sitting of 2026-12-01 (Overwatch 2.25.1.0.155284):
* verify.ow 26/26 again; audit.ow X1 to X8 pass (X8: halves round away
  from zero, as the simulator does).
* I5 settled: the game counts one more element for every second hero
  constant in an action (`hero-count.ow` 53, as OverPy counts; OverRust
  said 43). With that in the counter, the pasted `verify.ow` counts
  2,701, as the editor showed.
* The game's `==` has a tolerance: `1 + 0.00001 == 1` is True (A16). The
  optimiser folds a comparison of two different constants only when they
  are at least 1 (or 1 %) apart; the size of the tolerance is X9 in
  `audit.ow`: the 2026-12-09 sitting bounds it to [1.0e-5, 1e-4),
  absolute. The simulator holds numbers within 1/65536 equal, and `<`,
  `<=`, `>` and `>=` take numbers within it as equal (N8).
* Every power of a negative base is 0 (A17, even `(-2) ** 2`), `Skip`
  counts disabled actions (P1), a `For` with step 0 loops forever (F1),
  and an array keeps 1,000 elements (L4). The simulator now does all
  four; the compiler folds powers only of a non-negative base.
* `Is In Spawn Room` is false in hero select and inside a Skirmish spawn
  room, so `verify.ow` starts when the host presses Interact.

Not in a paste yet: `\r` in Workshop text is a carriage
return, and the game reads names regardless of case. `string("...")`
accepts any literal, so a string the game does not have is caught only
when pasting.

Assumed by the Workshop parser, not yet checked in game: the game reads
names regardless of case (OSTW writes `Visible To And String`), and its
own exports nest mixed infix operators with the usual precedence
(`||` < `&&` < comparisons < `+ -` < `* / %` < `^`). Our emitter
parenthesises every nested operator, so our own output does not depend
on either.

## Known limitations

* 1.0.0-rc.5's known issues (none gives wrong output; the CHANGELOG has
  each with its workaround): a struct named like a type parameter hides
  it (E0440); an unused package's trait method for a type it does not
  declare is refused if it reads the package's globals (E0410); two
  traits giving one type methods of the same name are refused (E0303);
  an unused dependency's method can change how a `let` is written, not
  what it does; and with `--goal size` a mode near the 128-subroutine
  limit can leave a test too few subroutines (E0476, where rc.4 ran it).
  `--goal size` compiles 2.2 times slower than in rc.4. They remain in
  1.0.0-rc.10. (The one 1.0.0-rc.6 added, an enum-valued `match` refused in
  an argument the game keeps evaluating, is gone: it is accepted.)
* Limits of 1.0.0-rc.9 and 1.0.0-rc.10: `--goal size` takes about 1.5 times as long to compile as
  in 1.0.0-rc.8, summed over the 48 OverPy programs of the corpus that
  compile, since it builds a program in more than one way and keeps the
  smallest. A group of players is taken for one player wherever the source
  calls it `Player` (a cast, a declared type, an array whose first element
  is one), so there a function's result can still come out different for
  each of them.
* The static analysis is a model of the program, not of the game. A
  loop's exit that depends on game state is "possible", not proven; a
  heavy stretch (W0602) is measured in simulated work units, which are
  not priced as server load until the heavier calibration runs. The
  128-text and 1,000-element limits were measured on 2026-12-01 (L1, L4;
  for arrays of arrays the 1,000 is not measured: `array.nested-cap`).
  Event values read after a wait (W0610) are checked in the rule's own
  actions, not in subroutines it calls.
* The static analysis measured 1.8% and 4.3% of a compile in two noisy
  runs (Phase II E4), against the 3% the design aimed for; the target is
  not settled. `--no-analysis` skips it. Code inlined from a function into
  several rules gives one finding that names the rules it was found in
  (Phase II E3). Conditional recursion is found only in simulated games
  (W0653).
* `overrust load` from the roadmap was not built: `overrust cost` already
  reports the work per scenario, and pricing it as server load waits for
  the calibration.
* Subroutine parameters are variables of the subroutine, not of each
  call. Recursion that needs a value after its own call saves it on a
  stack (Phase II A3); an array needed after the call
  is still an error (E0464). Two rules running a subroutine that waits
  share its parameters and locals (W0109), and its stack if it recurses (W0110).
  The stack holds 1,000 values; only simulated games check the depth
  (W0652). The game nests at least 1,001 calls (check C6, 2026-12-01),
  and the patch notes of 2020-02-25 give a limit of 1,024. The simulator
  stops a program only at 10,000 (W0653), so a depth between the two
  passes in the simulator but not in the game.
* Fixed: 1.0.0-rc.1 miscompiled a `for` loop whose counter is live
  across a recursive call in its body (rc.2 refused it, E0464); since
  Phase II A3 the counter is saved.
* Structs are one Workshop variable per field, so their fields count
  towards the 128-variable limits. Arrays of structs support `push`,
  `remove_at`, `len`, indexing, `for`, and the array methods `filter`,
  `sort_by`, `shuffled`, `slice`, `first`, `last`, `random`, `any`,
  `all`, `contains`, `index_of`, `find`, `min_by`, `max_by`, `sum`,
  `sum_by` and `map` to a value (Phase II A4; the
  in-game check of `sum` is pending). `#[packed]` puts a struct's fields
  in one array (Phase II A5, opt-in); arrays of structs are not packed.
* The recursion stack is cautious in two places. Inside a loop, a read
  anywhere in the loop counts as after a call in it, even in an arm that
  cannot run in the same iteration. And a local assigned again after the
  call, before it is read, still counts as live. Both save a value that
  is not needed (for an array, E0464 rejects a correct program); move
  the work out of the loop, or into a new `let`. (A `return`
  in every arm of a later `if` with an `else`, or of a `match` with a
  `_` arm, counts as a `return`.)
* The decompiler renames a subroutine whose name is also a catalog name
  (`add` becomes `add_`), so the round trip changes its rule name.
* `assigned_later` (whether a `let` can be a pure constant) scans by name
  across the function and is conservative.
* Expression functions duplicate an expensive argument when inlined,
  unless the hoisting pass takes a temporary for it. Under `--goal speed`
  a temporary is taken only when every copy runs once per entry; with a
  copy in a branch of an `If-Then-Else`, the move is priced as before
  (Phase II E3).
* Localisation: `compile --workshop-language` writes the 15 text
  languages, and `decompile` reads them all (Phase II C2, C3). Not covered:
  the playground (English only), hero and map list names in a settings
  block (they need presets of their own), and the per-viewer choice of
  `--per-player-language`, which stays opt-in (C4).
* Phase II limits (each in
  [qualification/phase2-final.md](qualification/phase2-final.md)):
  * `Option` holds only `Player`, and an option cannot go in an array (B2).
  * A `match` or `if let` that produces an enum value cannot stand in a
    condition or a closure, nor end a function without `return`; `let`
    patterns (`let State::X(a) = s;`) are not supported (B3).
  * `#[each]` is not taken by methods, structs or enums, and `{param}` is
    not replaced inside a string (B5).
  * Generics use static dispatch: no associated types, const generics,
    generic enums, `where` or `dyn` (E0545, E0546).
  * A language whose measured names clash cannot be written (E0520, 6
    programs); `Hero::Hudson` has no name yet in the 14 other languages.
  * `Texture` names, OverPy's game strings and string entities are
    deferred: `Texture.NAME` stays E0949 (D1).
  * Lowercase letters in `createCasedProgressBarIwt` are refused (E0977).
  * The game refuses a rule of 98 KB or more as it measures it ("CUSTOM
    GAME SETTINGS TOO LARGE" on import). The compiler estimates the figure
    (about 30 bytes per number literal, 37 per global variable read, 31 per player variable read, 34 per bare variable name, 16 per value call, 23 per enum literal, 10 per action and 1 per character of a string, fitted to 22 in-game readings within 2%) and warns with
    W0503 when the estimate, 5% over, reaches 98 KB. The model is
    provisional: no reading isolates a bare variable name, global
    reads rest on large rules and refused probes, and a rule made mostly
    of such a kind can be up to 15% over the estimate (`rule_size`,
    `verify/rulesize/`).
  * Compile time is 4-22% and memory 3-8% above 1.0.0-rc.1, accepted as
    the new baseline ([bench/results/2026-12-11-phase2.md](../bench/results/2026-12-11-phase2.md)).
  * Not yet read in game, so resting on the simulator and tests: `sum` on
    arrays of structs (its rows came after the 2026-12-10 paste) and two
    clients in different languages (`translations.ow`). Read since: the
    recursion stack (`recursion-spill.ow`, 0 failures, 2026-12-09) and the
    Null readings (`nulls.ow`, 2026-12-09 and 2026-12-10,
    `verify/nulls-observed.txt`). Both pastes are byte for byte as read
    (checked 2026-12-12).
* `E0500` (out of variables) names the bodies and the locals that hold
  the variables (Phase II A2). Folding the hoisting pool into the shared
  pool, and refining liveness, are deferred: the first could save at most
  60 temporaries over 1,068 programs.
* The Workshop parser drops disabled conditions (with a warning): the IR
  has no place for them, so the optimiser and the simulator do not see
  them. The game counts them; `stats` and `cost` of Workshop text as
  written do too, `compile` does not.
  Workshop text in the 15 languages is read back (Phase II C3).
* `overrust stats` and `overrust cost` on Workshop text report the text as
  written (since Phase III, `phase3/stats-as-written`): read and counted,
  with the disabled conditions, stray `End`s and trailing `End`s the IR
  keeps no place for counted from what the reader noted of them
  ([`Reading`](../crates/overrust-workshop/src/ir.rs)), and `--optimise`
  measures the optimiser's output instead. Before, they recompiled the
  text through the optimiser (and with `--no-opt` through the lowering
  again, which dropped a trailing `End` the paste had and counted no
  player variables). A legacy bare constant (`White` without `Color(...)`)
  is counted as the bare word (1 element), as the text has it, though the
  reader makes `Color(White)` of it (2); whether the game charges the
  wrapped value after a paste is not measured (see
  `docs/design/phase3-work-packages.md`, the in-game list).
  See `docs/qualification/errata-stats-as-written.md`.
* The simulator is a model, not the game. Choices it makes where the game
  is unmeasured: `==` holds two numbers within 1/65536 (absolute) equal,
  inside the bounds A16 and X9 set ([1.0e-5, 1e-4)), and the ordered
  comparisons take numbers within it as equal (N8); a wait lasts at least one tick; `For` re-evaluates its
  stop and step every iteration; appending 5 to a variable
  holding 0, or never set, gives [0, 5], as in game (E34, 2026-12-31); `And`/`Or` evaluate both operands. A rule's
  conditions stop at the first false one (S12, measured); their work is
  counted only when what they read changes (A18, A19), and a rule that
  the game may see change late is recorded (`cond.sampled`,
  `cond.volatile`), as is one started by drawing a random value again
  (`cond.random`, contradicted: beside a global nothing writes, the game
  started such a rule 0 times). The string functions are computed on known texts
  (edge cases: checks A13, I9). Values the world does not model (facing,
  ultimate charge, ...) are deterministic stand-ins that hold by the
  value's nature (per tick, slow, per player, the match, static);
  each hero has its measured health, armour and shields
  (`world.hero-health`), but damage takes them as one total
  (`world.health-pools`); dummy bots join only in the bot world
  (`--scenario bots`) and in `overrust test`, and the standard worlds
  ignore them; texts, effects and icons made with a re-evaluating option
  re-evaluate once a tick (`entity.reevaluation`, assumed). Each such
  choice is a ledger entry, listed in [fidelity.md](fidelity.md), and a
  run reports the ones it rested on.
* Hoisting rescans only what a move changes (Phase II E4). On a rule of
  32,000 statements, hoisting alone takes about 30 ms, from about 100 ms.
  The earlier figure for the 87,602-element stress program (11 ms) is not
  re-measured.
* Profiling in three scenarios costs time when a decision needs it (the
  `speed` goal, the `outline` and `condition-order` flags): the 1,000-rule
  workload (24,638 elements) compiles in about 72 ms with `--goal speed`
  against 8 ms, the 87,602-element stress program in about 350 ms. The
  default goal profiles only when a move out of a loop costs elements.
  The simulator runs at about 8 ns per value; caching condition results
  between writes to what they read would cut the cost of profiling.
* The scenarios are stand-ins, not recordings of real games: event rates
  are uniform per player, there is no movement, and `skirmish` is
  deliberately dense in events (an event per player every 0.75 s, a
  death every 10 s) to
  exercise event rules in the differential tests.
* Language server: a compile that has begun is not interrupted;
  cancellation applies to work not yet started. A panic fails one request,
  not the server (Phase II E1). Signature help does not skip parentheses
  inside strings.
  Renaming checks for clashes with items and with the locals of the same
  item, not with every scope a use sits in.
* OSTW's 1,000-rule benchmark output declares global variables in slots
  128 to 171, beyond the Workshop's 128. The parser reports them.

## Roadmap (in priority order)

The initial development roadmap is concluded with 1.0.0-rc.1; see
[ROADMAP.md](ROADMAP.md) for the priorities until 1.0. Phase III's plan
is [design/phase3.md](design/phase3.md).

The plan after v0.1.0 (testing, optimisation reports, subroutine
parameters, structs, static analysis, server stability, debugging, MCP)
is in [ROADMAP.md](ROADMAP.md). The list below is the history of the
alpha's own roadmap.

Order chosen by dependency: each step builds on the one before it.

1. In game: ~~calibration pack, checks A9 to A14, I5 element count~~
   (done 2026-11-29). Left: a heavier server-load run that can read the
   cost of a call and whether conditions stop at the first false one, then
   promote `condition-order` and replace the outlining price (0.25 elements
   per call per second) with the measured cost.
2. ~~Source printer~~ and ~~formatter~~: done (2026-11-28).
3. ~~Workshop text parser~~ and ~~decompiler~~: done (2026-11-28).
4. ~~Simulator~~ with differential tests: done (2026-11-28). Next: model
   re-evaluating actions (HUD text, effects) so that changes to what they
   read are visible, and more of the world (positions, damage).
5. More optimisations, each judged by the simulator and the calibrated
   cost model: ~~common subexpressions and loop-invariant code motion~~
   and ~~single-use local substitution~~ (done 2026-11-28); condition
   ordering by cost and by how often each is false, from the profile, if
   the runtime calibration shows the game stops at the first false
   condition; `True`/`False` for 1/0 where only numbers are read (check
   A11); a faster outline search (37 ms of the 49 ms outlining takes on
   1,000 rules).
5b. Profiler: group rules into gameplay systems (by name prefix or
   module), map ~~rules~~ (done) and actions back to source lines, show
   costs in the editor, and recommend hoists the
   current goal declined with their price; record a profile from a real
   game (an instrumented build that counts rule runs into variables and
   shows them on screen) to replace the stand-in scenarios.
5a. Simulator: dummy bots and other world changes, event values from
   modelled actions (`Event Damage`, `Attacker`), re-evaluating HUD text;
   then a server-load estimate from simulated work once the runtime
   calibration has run.
6. ~~Language server~~ and ~~VS Code extension~~: done (2026-11-28).
   Semantic tokens, inlay hints for argument names and types, workspace
   symbols, folding, call hierarchy, a Run test lens, an index cache and
   a panic-proof request loop followed in Phase II
   ([qualification](qualification/phase2-E1-E2.md)).
7. ~~OverPy import~~: compiling and migrating `.opy` done (2026-11-29).
   Lobby settings and extensions in the output: done (2026-11-30), each
   settings block the one OverPy writes on the corpus.
   Next (v0.6, by how many corpus programs each blocks): done in Phase II
   are translations (`#!translations`, `_("...")`, C4), OverPy's debugging
   helpers (`debug()`, D2), `__script__` and post-compile hooks (D3, behind
   `--allow-scripts` and `--allow-hooks`), `compressed` (D4, passed in game) and `migrate` writing OverPy's `switch` as a `match` (D5).
   `Texture` is deferred (D1). Left: the remaining differences on the
   corpus (see overpy.md), the full list of the game's own strings
   (`string("...")` accepts any literal for now), and `x = x op c` as one
   Modify where OverPy's types allow it.
8. Large original game mode as a stress test, feeding missing features
   and optimisation opportunities back into the compiler.
