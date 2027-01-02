//! Help texts: `overrust --help`, `overrust help <command>` and
//! `overrust <command> --help`.

pub const USAGE: &str = "\
overrust - a Rust-inspired language for the Overwatch Workshop

USAGE:
    overrust <COMMAND> [FILE] [OPTIONS]
    overrust help <COMMAND>

COMMANDS:
    compile   Compile to Workshop text (stdout, or -o FILE)
    check     Report diagnostics only
    stats     Print element counts, variable use and timings (Workshop text as written)
    simulate  Compile and run in the simulator
    cost      Profile elements, simulated work and server load (Workshop text as written)
    explain   Show what optimisation saved or spent on each source line
    test      Run the program's #[test] functions in the simulator
    analyze   Find infinite loops, leaks, races and other server hazards
    watch     Compile again each time the program's files change
    fmt       Format source files
    decompile Turn Workshop text (as copied from the game) into OverRust
    migrate   Translate an OverPy project into OverRust
    compare   Run two programs in the simulator and report the first
              difference in what they do
    debug     Debug a program in the simulator: breakpoints, stepping
              (forwards and back), variables, watchpoints
    trace     Record what a run does, line by line, and where the work goes
    lsp       Run the language server (editors start this)
    dap       Run the debug adapter (editors start this)
    mcp       Serve OverRust's tools to AI agents (Model Context Protocol)
    new       Create a package: a mode, or a library with --lib
    add       Add a dependency from Git or a folder
    remove    Remove a dependency
    update    Raise dependencies to their newest compatible version
    fetch     Resolve, lock and download every dependency
    tree      Show the dependencies and what each costs

FILE is OverRust (.ovr), Workshop text (.ow, .txt, .workshop) or OverPy
(.opy). `-` reads standard input (OverRust or Workshop text). Without
FILE, the package around the current folder (its overrust.toml) is used.

Run `overrust help <COMMAND>` for the options of a command.

GLOBAL OPTIONS:
    -h, --help            Show help
    -V, --version         Show the version
    --explain <CODE>      Explain a diagnostic code (`overrust --explain E0464`)
";

/// For the commands that look at a build; `compile` has words of its own.
const TEST_BUILD: &str = "    --test <NAME>         Look at the build of the test NAME, the one
                          `overrust compile --test` writes
";

const BUILD_OPTIONS: &str = "    --no-opt              Disable optimisations
    --no-opt=<LIST>       Turn off only these passes: fold, long-strings,
                          inline-locals, living-players, loop-builtins,
                          filter-split (speed), de-morgan (size),
                          dead-temp, copy-coalesce, tmp-forward, hoist,
                          short-numbers
                          (comma-separated; `--no-opt=help` lists them)
    --goal <GOAL>         What optimisations may trade elements for:
                          size (fewest elements: also outlines repeated
                          action sequences into subroutines; may add work,
                          with no bound), balanced
                          (default), speed (least work), or a number:
                          elements one simulated action per second is
                          worth (a rate only: the rewrites of size and
                          speed run under those names alone)
    --scenario <LIST>     Simulated games profile-guided decisions use:
                          duel, skirmish, full, brawl or all
                          (comma-separated; default skirmish,full,brawl),
                          or bots: the skirmish in which dummy bots join
                          as players (named only, not in all)
    --verbose-syntax      Emit function-call syntax instead of infix
    --workshop-language <L>
                          Write the Workshop text in a game text language:
                          en-US (default), de-DE, es-ES, es-MX, fr-FR,
                          it-IT, ja-JP, ko-KR, pl-PL, pt-BR, ru-RU, th-TH,
                          tr-TR, zh-CN, zh-TW, or a language table (.tsv)
    --translation <FILE>  Write `tr!` texts (and OverPy's translated
                          strings) with a gettext table (.po)
    --per-player-language
                          Show each player the `--translation` table of
                          their text language, chosen at run time (give
                          one or more tables); the text as written for
                          other languages. Pending an in-game check
    --portable            Output other Workshop tools also read (every
                          `End` written, no `^=`); a few more elements
    --allow-scripts       Run an OverPy program's `__script__` macros
                          (JavaScript, with Node.js 22.13 or later)
    --allow-hooks         Run an OverPy program's `#!postCompileHook`
                          over the output (JavaScript, with Node.js)
    --no-analysis         Skip the static analysis (W06xx findings)
    --experimental <LIST> Enable optimisations that rely on game behaviour
                          not yet verified in game (comma-separated, or
                          `all`; see `overrust --experimental help`)
    --locked              Fail instead of changing overrust.lock (for CI)
    --offline             Fail instead of fetching packages
    --color <WHEN>        auto | always | never (default: auto; NO_COLOR turns auto off)
    --message-format <F>  human (default) or json: one JSON object per
                          diagnostic and line on stderr
    --all-diagnostics     Print every diagnostic. By default only the first
                          3 of each code are printed, then a count of the
                          rest (JSON output and editors always list all)
    -q, --quiet           Suppress warnings
";

const COMPILE: &str = "\
overrust compile <FILE> [-o FILE] [--source-map FILE] [OPTIONS]

Compiles FILE to Workshop text, ready to paste in the game (Workshop >
Paste Rule Set). Writes to standard output unless `-o` names a file.

OPTIONS:
    -o, --output <FILE>   Write Workshop text to FILE (`-`: stdout)
    --copy                Copy the Workshop text to the clipboard, ready to
                          paste in the game, instead of printing it (`-o -`
                          prints it too). Uses the system's tool: PowerShell
                          or clip.exe, pbcopy, wl-copy, xclip or xsel; set
                          OVERRUST_CLIPBOARD to another program that reads
                          the text from standard input
    --test <NAME>         Build with the test NAME compiled in, as `test`
                          runs it (its asserts log to the Inspector)
    --source-map <FILE>   Write where each output line came from to FILE,
                          as JSON (see docs/source-maps.md)
    --fix, --fix-guesses  As for `check`: fix the source first, then
                          compile it
";

const TEST: &str = "\
overrust test <FILE> [--filter TEXT [--exact]] [--seconds N] [--seed N] [OPTIONS]

Runs each `#[test] fn name() { ... }` of the program: the test is compiled
with the whole program into one more rule, and the Workshop text is run in
the simulator's test world until the test ends. In that world nothing
happens unless an action makes it happen: `damage`, `heal` and `kill`
fire the damage, healing, death, final blow and elimination events;
`create_dummy_bot` and `destroy_dummy_bot` make players join and leave;
`start_holding_button` holds a button (`press_button` is not a hold). `assert(cond)`,
`assert(cond, \"message\")` and `assert_eq(a, b)` end a test that fails,
naming the source line and listing the last actions on the game. Exits
with status 1 if a test fails.

A test can set its own world: `#[test(players: 2, seed: 7, seconds: 30,
events: 20)]` (players present, random seed, time limit, random game
events per player per minute). `#[ignore]` skips a test unless it is
asked for by name or with `--ignored`.

OPTIONS:
    --filter <TEXT>       Run only the tests whose names contain TEXT
                          (an error if none does)
    --exact               With --filter: run only the test named exactly
                          TEXT, not every name that contains it
    --seconds <N>         Fail a test that has not ended after N seconds,
                          unless it sets its own `seconds:` (default 10)
    --seed <N>            Run every test with random seed N
    --ignored             Run the `#[ignore]` tests too
    --fidelity <MODE>     `strict` fails a test that passes only by relying
                          on what is not known of the game; `report` (the
                          default) says so
    --junit <FILE>        Also write a JUnit XML report to FILE
    --message-format json
                          One JSON object per test, then a summary
";

const EXPLAIN: &str = "\
overrust explain <FILE> [OPTIONS]

Compiles FILE without optimisation and with the options given, and lists
the elements each rule and each source line costs in both, largest change
first: what the optimiser saved or spent, line by line. It also compiles
FILE once with each pass that ran turned off (the default passes and any
`--experimental` ones), and lists what each pass changes and on which
lines. Code inlined from a function is listed once per call (`main.ovr:4
via main.ovr:13`). Elements of code no line wrote (hoisted values,
outlined subroutines) and of rule headers and conditions are listed apart.
FILE must be a file, not standard input.

OPTIONS:
";

const NEW: &str = "overrust new <NAME> [--lib]

Creates the folder NAME with an overrust.toml and a main.ovr (or, with
--lib, a lib.ovr) that has a test. NAME is lower case letters, digits
and _, at most 16 characters.

OPTIONS:
    --lib                 A library other packages use
";

const ADD: &str = "overrust add <URL | PATH> [--version R | --tag T | --rev C] [--name N]

Adds a dependency to overrust.toml, resolves it and writes overrust.lock.
URL is https://, ssh:// or git@host:path. Without --version, --tag or
--rev, the newest vX.Y.Z tag becomes the minimum version. PATH is a
folder with an overrust.toml, used as it is. The name defaults to the
repository's (ow-kit becomes ow_kit) or the package's own.

OPTIONS:
    --version <R>         A minimum version: 1.2 means 1.2.0 up to 2.0.0
    --tag <T>             Exactly this tag
    --rev <C>             Exactly this commit (7 to 40 hex digits)
    --name <N>            The name the program uses for it
    --offline             Fail instead of reaching the network
";

const REMOVE: &str = "overrust remove <NAME>

Removes a dependency from overrust.toml and updates overrust.lock.

OPTIONS:
";

const UPDATE: &str = "overrust update [NAME]

Raises each Git dependency's version requirement (or NAME's) to its
newest tag of the same major version, and updates overrust.lock. The only
way versions move: a new release changes nothing until you run this.

OPTIONS:
";

const FETCH: &str = "overrust fetch [--locked] [--offline]

Resolves the dependencies, writes overrust.lock and downloads every
package into the cache (~/.overrust/cache, or $OVERRUST_HOME/cache), so
later builds work offline.

OPTIONS:
    --locked              Fail instead of changing overrust.lock
    --offline             Fail instead of fetching
";

const TREE: &str = "overrust tree [--locked] [--offline]

Prints the dependency graph, and what each package costs the program in
the Workshop: elements, rules, and global and player variables. A
package's functions count in the rules that call them.

OPTIONS:
";

const CHECK: &str = "\
overrust check <FILE> [OPTIONS]

Compiles FILE and reports its diagnostics, writing nothing else. The exit
status is 1 when there is an error.

OPTIONS:
    --fix                 Write the fixes the diagnostics carry back to the
                          source (a missing `;`, `=` in a condition), then
                          report what is left
    --fix-guesses         As --fix, and also take the nearest known name
                          for a misspelt one
    --tick-budget <N>     Work units one tick may do before W0602 (default
                          2000; an action is 1, a value 0.25)
";

const WATCH: &str = "overrust watch [FILE] [-o FILE] [--copy] [--poll MS] [OPTIONS]

Compiles FILE (or the package around the current folder), prints the
diagnostics, and does it again each time a file of the program changes: the
file itself, its `mod` files and its packages. It runs until interrupted
(Ctrl-C). A change is found by looking at each file's modification time
and size, every 250 ms unless `--poll` says. With neither `-o` nor
`--copy` it only checks the program; with them, each round that compiles
without error writes the file or fills the clipboard. A round that fails
leaves the last good output in place.

OPTIONS:
    -o, --output <FILE>   Write the Workshop text to FILE after each good round
    --copy                Copy the Workshop text to the clipboard after each
                          good round (see `overrust help compile`)
    --poll <MS>           How often to look for changes, 10 to 60000 (default 250)
";

const ANALYZE: &str = "overrust analyze <FILE> [--all] [--simulate] [--deny LEVEL] [OPTIONS]

Compiles FILE and reports what the static analysis finds in the program
the game would run: loops that never wait (W0601), heavy ticks (W0602),
recursion (W0603), event feedback (W0604), entities never removed
(W0605), too many texts (W0606), arrays that only grow (W0607), values
another rule changes during a wait (W0608), rules that never run (W0609),
the `Start Rule` restart crash (W0612), ray casts in conditions (W0615),
texts and effects remade every few ticks (W0616) and more (see
docs/diagnostics.md). Each finding says how sure it is:

    proven     happens whenever that code runs
    simulated  happened in a simulated game (only with --simulate)
    possible   happens in some runs, depending on the game
    heuristic  a pattern that is often a problem (only with --all)

With --simulate it also plays the program in the simulator's scenarios
and reports what happened there: a tick that never ended (W0650), texts
past the game's limit or entities that kept growing (W0651), arrays past
1000 elements (W0652), calls nested too deep (W0653) and more than 20
heavy actions in one tick of one rule (W0654).

Then it lists the heaviest stretches of work between waits. `check` and
`compile` report the proven and possible findings too.
`#[allow(W06xx)]` on a rule or function silences a code inside it.

The exit status is 1 when there is an error, or a finding as sure as the
--deny level or surer.

OPTIONS:
    --all                 Report heuristic findings too
    --simulate            Also play the program in simulated games
    --seconds <N>         How long each simulated game runs (default 60)
    --deny <LEVEL>        Fail on findings this sure or surer: proven,
                          simulated, possible or heuristic
    --tick-budget <N>     Work units one tick may do before W0602 (default
                          2000; an action is 1, a value 0.25)
";

const STATS: &str = "\
overrust stats <FILE> [OPTIONS]

Prints the resources FILE consumes: its element counts (against the game's
limit), the rules, conditions and actions, the variables and subroutines
it declares and uses, its strings, the heaviest rules by elements, and
the largest by estimated size against the game's limit of 98 KB per rule
(the model W0503 uses: fitted to readings of the game, provisional, and
up to 15% low for rules made mostly of variable reads, comments or
subroutine calls; `--json` has every rule in `rule_sizes`). The first line,
`mode`, says what was measured:

    as written          Workshop text (.ow, .txt, .workshop, or text that
                        is Workshop text without an extension). It is
                        counted exactly as it is: nothing is optimised,
                        lowered again, renumbered or dropped, so redundant
                        code, unused variables and a trailing `End` count.
                        `--no-opt` changes nothing for it.
    after optimisation  Workshop text with --optimise: compiled through the
                        optimiser, and the output counted.
    compiled            OverRust (.ovr) and OverPy (.opy) source: compiled
                        (optimised unless --no-opt), and the output counted.

Workshop text is measured as written by default because that is the text
the game will count when it is pasted: the figures are those of the file
named, not of another text OverRust would write from it. `--optimise`
measures that other text, the one `overrust compile FILE` writes, so the
two can differ (redundant code folded or removed, a trailing `End`
dropped). Before rc.5 the default was the optimised count; the change is
explained in docs/qualification/errata-stats-as-written.md. `cost`
measures Workshop text the same way.

OPTIONS:
    --optimise            Measure Workshop text after the optimiser has been
                          at it (also --optimize); not with --no-opt
    --by-function         After the report, where the elements go: each
                          source function (std ones too) and rule with its
                          own elements (its statements, every inlined
                          copy), its total (with what it calls) and its
                          calls, then a row for the initial values of the
                          globals, a row for each subroutine the size goal
                          outlined (with its callers), and a glue row for
                          code with no source. The rows and the glue add up to the
                          program. A function whose body is one expression
                          is inlined into its caller's statement, so its
                          elements are the caller's: docs/std-costs.md
                          prices a call of each std function. OverRust
                          source only
    --variables           After the report, where the variables go, global
                          and player against the 128 limits: declared,
                          struct fields, pooled locals (shared by rules),
                          a rule's own locals, subroutine slots and the
                          optimiser's hoist temporaries. OverRust source
                          only
    --top <N>             Rows of --by-function (default 20; 0: all)
    --json                Write the report as one JSON object instead:
                          `schema` (1), `mode`, `elements`, `rules`, `conditions`,
                          `actions`, `variables` (by scope, with the
                          categories above), `subroutines`,
                          `heaviest_rules`, and for source `by_function`
                          (every row, `glue`, `attributed`, `program`).
                          Workshop text gives the figures its report has.
                          (`variables` has `limit` and `total` per scope,
                          and `subroutines` `declared`, `used` and
                          `limit`, in both; source adds the categories,
                          text its used, unused and undeclared.)
                          `-q` keeps its meaning
";

const SIMULATE: &str = "\
overrust simulate <FILE> [--seconds N] [--scenario NAME] [--json] [OPTIONS]

Compiles FILE and runs it in the simulator: prints every action on the
game (messages, HUDs, ...), the final variables and the work done per
tick. It runs one world of four players whose events fire every few
ticks (or, with --scenario, one named world); `cost` and `compare` run
several. The simulator models the Workshop, not the whole game.

A run stops at the first tick that passes one of the simulator's caps: 50,000
actions, the provisional work budget of 100,000 units (an action 1, a value
0.25), 10,000 nested calls, or its memory bounds. The text report then prints
a `WARNING: clipped` line, and `clipped` in the JSON names the cap and the
tick. The work totals of such a run cover only the ticks that ran, and it has
no per-tick rate (null in the JSON, `ticks_run` beside it): do not compare it
with another run's.

OPTIONS:
    --seconds <N>         How long to run (default 10)
    --scenario <NAME>     Run in one named world (skirmish, duel, full,
                          brawl, bots) instead of the default one
    --json                Write the result as JSON on standard output:
                          configuration, stop reason, every action, final
                          global and player variables at full precision,
                          the work, and `clipped` (schema 2:
                          docs/getting-started.md)
    --limit <N>           With --json: list at most N actions (the total
                          is still given)
";

const COST: &str = "\
overrust cost <FILE> [--seconds N] [--scenario LIST] [OPTIONS]

Profiles FILE (Workshop text as it is written, unless --optimise, as
`stats` does and for the same reason; the report says which in its
`mode`): its elements, the simulated work in each scenario and the
server load, kept apart; the costliest rules, conditions and actions; and
suggested changes.

Work is counted by class, per second and in the busiest tick: action,
value (in actions), condition_check, condition_value; and, counted again
inside those, custom_string, call_subroutine, start_rule, raycast (Ray
Cast Hit Position, Normal, Player), array_element (elements that Filtered,
Mapped and Sorted Array, Is True For Any/All, Array Contains, Index Of
Array Value and Remove From Array visit), nearest_walkable, entity_create
and entity_destroy (HUD and in-world texts, progress bars, effects, beams,
icons). reevaluation is work of its own: the values a living text, effect
or icon, or a chase, evaluates again on the ticks after the action that
made it (only the parts its option re-evaluates that can change); the
surcharges inside count in their classes too. The provisional tick
budget leaves it out until it is priced.

Rule conditions are counted under three models. on-change-strict (the
default): a check counts when a variable a condition reads changed, a
volatile value it reads (positions, time, random, raycasts, anything not
known to be event-driven) may have moved, or an event changed an input
(deaths, heroes, teams, players joining or leaving); the v0.9 load
sitting supports it (checks A18, A19). on-change also counts a write of
the same value; every-tick counts every check. The simulator itself
always checks every tick, so the model never changes what a program
does.

The server load is estimated only from prices measured in game: a prices
file, or the built-in fitted table `fitted-2026-12-13` (below).

OPTIONS:
    --optimise            Profile Workshop text after the optimiser (also
                          --optimize), as `overrust compile FILE` writes it;
                          by default it is profiled as written. Source is
                          always compiled
    --seconds <N>         How long each scenario runs (default 60: past a
                          warmup. A run that ends inside a wait begun at
                          the start, as a warmup's is, says so)
    --conditions <MODEL>  The condition model the rankings and suggestions
                          use: on-change-strict (default), on-change or
                          every-tick; the summary shows all three
    --prices <FILE>       Prices of the classes measured in game (written
                          by verify/load/decode.py): estimates the Server
                          Load added per scenario and per rule, with its
                          95% interval, and names the classes without a
                          price
    --prices fitted-2026-12-13
                          The fitted price table (opt-in, experimental and
                          NOT validated on independent data; the default,
                          `registered`, is today's work units and prints
                          no load): load in `Server Load Average` with an
                          interval (priced classes only: 3.18 s.d. of the
                          fit's covariance and a 12.4% session term; with a
                          whole sitting left out, such intervals held about
                          90% of its readings), and a second one with the
                          assumed-0 classes at their fit bounds. A rule with
                          a condition on `Distance Between` whose inputs do
                          not change is charged too little; the report counts
                          them. A condition that gives a player as a point
                          is charged every check here only: the registered
                          on-change counts miss that the player walks, and
                          stay so to keep figures comparable.
                          Work it cannot price (Nearest
                          Walkable Position, progress bars, player state
                          re-issues, array copies, bots present) is
                          counted and reported
                          as not priced, never as 0; actions, condition
                          checks, calls, Start Rule and reevaluation are
                          reported as assumed 0. The JSON gains
                          `load_estimate` only with this flag. The tick
                          budget stays in the registered units (no fit).
                          Entities are priced as create and destroy pairs,
                          by kind, at the rates measured; the report says
                          where a program's rate is extrapolated.
    --prices fitted-2026-12
                          The table it supersedes, kept to reproduce old
                          figures: an in-game validation falsified its
                          prices of effects, beams, destroys that find
                          nothing and Destroy All
    --json                The report as one JSON object: per scenario, the
                          work by class per second under each condition
                          model, the busiest tick and the load; per rule,
                          its work by class per second; each scenario has
                          `clipped` (below), and the report has `clipped`

CLIPPING: a scenario stops at the first tick that passes one of the
simulator's caps (sched.action-cap: 50,000 actions; sched.tick-budget: the
provisional 100,000 work units, an action 1 and a value 0.25; sim.call-depth,
sim.array-len, sim.effects: the simulator's own bounds). Its figures then
cover only the ticks that ran, whatever the program would do after, so two
builds that both clip can report the same work. The report says so: a
`WARNING: clipped in the NAME scenario` line (`clipping: none` when no
scenario clipped), a `clipped at tick` row, and in `--json` each scenario's
`clipped`: `clipped`, `ticks` (clipped), `by_cap`, `cap`, `limit`,
`first_tick`, `ticks_run` and `ticks_requested`. A clipped scenario has no
rate: its `per_second` and `load` are null (`rate_unavailable` says why), its
cells in the text are `-`, and it is left out of the rankings. The bench
scripts refuse or leave it out.
";

const FMT: &str = "\
overrust fmt [--check] <FILE>...

Formats OverRust source files in place. Comments are kept.

OPTIONS:
    --check               Only list the files that are not formatted
                          (exit status 1 if any)
    -                     As a FILE: format stdin to stdout
";

const DECOMPILE: &str = "\
overrust decompile <FILE> [-o FILE] [--workshop-language <L>]...

Turns Workshop text, as the game copies it, into OverRust source. `-`
reads standard input.

OPTIONS:
    -o, --output <FILE>   Write the source to FILE (default: stdout)
    --workshop-language <L>
                          Read only English and this game text language
                          (a code, as for compile, or a language table,
                          .tsv); repeat for several. Without it, every
                          built-in language is read. The language is told
                          from the text's keywords and names
";

const MIGRATE: &str = "\
overrust migrate <FILE.opy> [-o FILE]

Translates an OverPy project (its main file) into OverRust source. What
the program does is kept; OverPy macros are expanded. `compile file.opy`
builds an OverPy project directly, without migrating.

OPTIONS:
    -o, --output <FILE>   Write the source to FILE (default: stdout)
    --allow-scripts       Run the program's `__script__` macros (with
                          Node.js 22.13 or later) and write their results
";

const COMPARE: &str = "\
overrust compare <FILE> <FILE> [OPTIONS]

Runs two programs (in any of the input languages) in the simulator and
reports the first difference in what they do. Workshop text runs as it
is; source files are optimised unless `--no-opt`. At the end, the
variables of an OverRust source are compared only if it declares them:
a parameter or other compiler slot is not behaviour.

OPTIONS:
    --seconds <N>         How long each scenario runs (default 10)
    --scenario <LIST>     duel, skirmish, full, brawl or all (default all);
                          bots, the skirmish in which dummy bots join as
                          players, only when named
    --no-opt              Compile source files without optimising

A `clipping:` line says `none` or which worlds a simulator cap cut short
(see `overrust help cost`), then one line each names the world, the cap and
the tick, and how much was compared: only before the cut tick when both runs
were cut alike, else through the tick the first run stopped in.
";

const LSP: &str = "\
overrust lsp

Runs the language server on stdin and stdout. Editors start it; see
editors/vscode.
";

const DEBUG: &str = "\
overrust debug <FILE> [OPTIONS]

Debugs a program in the simulator, in source terms: breakpoints (with
conditions and logpoints), stepping into, over and out of functions
(inlined ones too), stepping back and reverse continue (by replaying the
run, which is deterministic), locals, globals and player variables,
watchpoints, and stops on a server crash, a too-deep call or a failed
assert. Commands come from the terminal, from a file (`--commands`), or
from standard input; `help` lists them.

    overrust debug game.ovr
    overrust debug game.ovr --test scores --commands session.txt

OPTIONS:
    --test <NAME>         Debug a #[test] function, in the test world
    --seconds <N>         How long the game runs (default 60)
    --seed <N>            The random seed
    --stop-on-entry       Stop before the first action
    --commands <FILE>     Read the commands from FILE (`-`: stdin)
    --no-opt              Debug the unoptimised build
    --goal <GOAL>         Debug the build of this goal, as `compile --goal`
    --experimental <LIST> Debug the build with these flags (as `compile`)
";

const TRACE: &str = "\
overrust trace <FILE> [OPTIONS]

Runs a program in the simulator and prints what it did: each action
with its source line and thread, each variable change, each thread
start and end. `--summary` prints where the work went instead: actions
per source line, per thread, and changes per variable.

OPTIONS:
    --test <NAME>         Trace a #[test] function, in the test world
    --seconds <N>         How long the game runs (default 60)
    --seed <N>            The random seed
    --rule <TEXT>         Only threads of rules whose name contains TEXT
    --line <FILE:LINE>    Only actions with a frame on this line
    --var <NAME>          Variable changes to show (`*`: all)
    --no-actions          Only variable changes and thread events
    --values              Show each action's argument values
    --from <SECONDS>      Start at this time
    --limit <N>           Keep at most N entries (default 100000)
    --summary             Print counts instead of the entries
    --top <N>             Rows of each summary table (default 20)
    --message-format <F>  human (default) or json
    --no-opt              Trace the unoptimised build
    --goal <GOAL>         Trace the build of this goal (size, balanced,
                          speed or a number), as `compile --goal`
    --experimental <LIST> Trace the build with these flags (as `compile`)
";

const DAP: &str = "\
overrust dap

Runs the debug adapter (the Debug Adapter Protocol) on stdin and stdout.
Editors start it: the VS Code extension's `overrust` debugger. Launch
arguments: program, test, seconds, seed, stopOnEntry, optimize,
goal.
";

const MCP: &str = "\
overrust mcp

Serves OverRust's compiler, analysis, tests, simulator, profiler,
tracer and debugger to AI agents, over the Model Context Protocol on
stdin and stdout. Add it to an agent's MCP servers as the command
`overrust mcp`. The tools work on files and on source text passed to
them.
";

/// The help for `cmd` (also accepting its aliases), or `None` for an
/// unknown command.
pub fn command(cmd: &str) -> Option<String> {
    let (text, build) = match cmd {
        "compile" | "c" => (COMPILE, true),
        "check" => (CHECK, true),
        "stats" => (STATS, true),
        "simulate" | "sim" => (SIMULATE, true),
        "cost" => (COST, true),
        "explain" => (EXPLAIN, true),
        "test" => (TEST, true),
        "analyze" | "analyse" => (ANALYZE, true),
        "watch" => (WATCH, true),
        "fmt" => (FMT, false),
        "decompile" => (DECOMPILE, false),
        "migrate" => (MIGRATE, false),
        "compare" => (COMPARE, false),
        "lsp" => (LSP, false),
        "debug" => (DEBUG, false),
        "trace" => (TRACE, false),
        "dap" => (DAP, false),
        "mcp" => (MCP, false),
        "new" => (NEW, false),
        "add" => (ADD, false),
        "remove" => (REMOVE, false),
        "update" => (UPDATE, false),
        "fetch" => (FETCH, false),
        "tree" => (TREE, false),
        _ => return None,
    };
    let mut s = String::from(text);
    if build {
        // What the command does not take, or says itself.
        let mut not: Vec<&str> = Vec::new();
        if text == ANALYZE {
            // `analyze` is the analysis.
            not.push("--no-analysis");
        }
        if text == SIMULATE {
            not.push("--scenario");
        }
        if text != COMPILE && text != WATCH {
            not.push("--workshop-language");
        }
        if [CHECK, STATS, SIMULATE, COST, EXPLAIN].contains(&text) {
            s.push_str(TEST_BUILD);
        }
        s.push_str(&without(BUILD_OPTIONS, &not));
    }
    s.push_str("    -h, --help            Show this help\n");
    Some(s)
}

/// `options` without the entries of the flags in `not`.
fn without(options: &str, not: &[&str]) -> String {
    let mut out = String::new();
    let mut skip = false;
    for line in options.lines() {
        // A flag starts an entry; deeper lines go on with it.
        if line.starts_with("    -") {
            let flag = line.split_whitespace().next().unwrap_or_default();
            skip = not.contains(&flag);
        }
        if !skip {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flags `help` lists for a command, each with the value written
    /// after it (`<N>`, or a literal one).
    fn listed(help: &str) -> Vec<(String, Option<String>)> {
        let mut out = Vec::new();
        for line in help.lines().filter(|l| l.starts_with("    -")) {
            // The entry itself ends at two spaces.
            let entry = line.trim_start().split("  ").next().unwrap();
            // `-o, --output <FILE>`: the value is written once.
            let last = entry.rsplit(", ").next().unwrap();
            let value = last.split_once(' ').map(|e| e.1);
            for part in entry.split(", ") {
                let flag = part.split(' ').next().unwrap().replace("<LIST>", "fold");
                if flag.len() > 1 {
                    out.push((flag, value.map(str::to_string)));
                }
            }
        }
        out
    }

    /// What `help <command>` lists, the command takes. (`--scenario` was
    /// refused by `compile` while its help listed it.)
    #[test]
    fn every_listed_flag_is_accepted() {
        let po = std::env::temp_dir().join(format!("overrust-help-{}.po", std::process::id()));
        let po_text = "msgid \"\"\nmsgstr \"Language: de\\n\"\n\nmsgid \"a\"\nmsgstr \"b\"\n";
        std::fs::write(&po, po_text).unwrap();
        let value = |cmd: &str, flag: &str| -> String {
            match flag {
                "--goal" => "size",
                "--scenario" => "duel",
                "--workshop-language" => "de-DE",
                "--translation" => return po.display().to_string(),
                "--experimental" => "all",
                "--color" => "never",
                "--message-format" => "json",
                "--seconds" | "--seed" | "--limit" | "--top" | "--tick-budget" | "--from" => "5",
                "--poll" => "100",
                "--deny" => "proven",
                "--conditions" => "on-change",
                "--prices" => "fitted-2026-12-13",
                "--fidelity" => "strict",
                "--line" => "a.ovr:3",
                "--version" if cmd == "add" => "1.2",
                "--rev" => "0123456789abcdef",
                _ => "name",
            }
            .to_string()
        };
        let mut n = 0;
        for (cmd, files) in [
            ("compile", 1),
            ("check", 1),
            ("stats", 1),
            ("simulate", 1),
            ("cost", 1),
            ("explain", 1),
            ("test", 1),
            ("analyze", 1),
            ("watch", 1),
            ("fmt", 1),
            ("decompile", 1),
            ("migrate", 1),
            ("compare", 2),
            ("debug", 1),
            ("trace", 1),
        ] {
            let flags = listed(&command(cmd).unwrap());
            assert!(!flags.is_empty(), "{cmd}");
            let mut names: Vec<&String> = flags.iter().map(|f| &f.0).collect();
            names.sort();
            let all = names.len();
            names.dedup();
            // Two forms of `--prices`, and what `test` writes as JSON.
            let twice = matches!(cmd, "cost" | "test");
            assert!(twice || names.len() == all, "{cmd} lists a flag twice");
            for (flag, takes) in flags {
                let mut argv = vec![cmd.to_string()];
                argv.extend((0..files).map(|_| "a.ovr".to_string()));
                argv.push(flag.clone());
                if let Some(v) = takes {
                    let literal = !v.contains('<');
                    argv.push(if literal { v } else { value(cmd, &flag) });
                }
                // Flags that only go with another one.
                match flag.as_str() {
                    "--exact" => argv.extend(["--filter".into(), "x".into()]),
                    "--per-player-language" => {
                        argv.extend(["--translation".into(), po.display().to_string()]);
                    }
                    _ => {}
                }
                let r = crate::args::parse_args(argv.clone());
                assert!(r.is_ok(), "{argv:?}: {:?}", r.err());
                n += 1;
            }
        }
        assert!(n > 150, "{n}");
        let _ = std::fs::remove_file(&po);
    }

    #[test]
    fn every_command_in_the_usage_has_help() {
        let cmds = USAGE
            .split("COMMANDS:")
            .nth(1)
            .and_then(|s| s.split("\n\n").next())
            .unwrap();
        let mut n = 0;
        for line in cmds.lines() {
            if let Some(name) = line.strip_prefix("    ").and_then(|l| l.split(' ').next()) {
                if name.is_empty() {
                    continue;
                }
                n += 1;
                let h = command(name).unwrap_or_else(|| panic!("no help for `{name}`"));
                assert!(h.starts_with(&format!("overrust {name}")), "{name}");
            }
        }
        assert_eq!(n, 24);
        assert!(command("nope").is_none());
    }
}
