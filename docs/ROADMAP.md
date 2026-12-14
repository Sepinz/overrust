# Roadmap after v0.1.0

_Written 2026-11-29, when v0.1.0 was qualified. Ordered by what helps the
most people soonest, and by what each step needs from the one before._

## Status: concluded (2026-12-02)

This roadmap is done. Versions 0.2 to 0.9 below were built, qualified
and released together as **1.0.0-rc.1** on 2026-12-02
([qualification](qualification/v1.0.0-rc.1.md)). What is marked
deferred, experimental or carried over below stays so; none of it is
scheduled.

Phase II, the work after 1.0.0-rc.1, was closed on 2026-12-11 and
released in 1.0.0-rc.4 on 2026-12-12 ([design](design/phase2.md),
[final qualification](qualification/phase2-final.md)). Until 1.0 the priorities are:

1. **Community adoption**: help mode authors try OverRust on real modes,
   through the [playground](https://sepinz.github.io/overrust/play/),
   the installers and OverPy compatibility.
2. **External testing**: reports from people other than its authors,
   on real modes and in game, through
   [issues](https://github.com/Sepinz/overrust/issues).
3. **A stable 1.0**, based on that feedback: fixes to what users find,
   and the release checks still open
   ([qualification](qualification/v1.0.0-rc.1.md#before-10)). Further
   release candidates follow if fixes need them.

What comes after 1.0 is decided from that feedback, not from this list.

Phase III, the work from 2026-12-12, has its own plan:
[design/phase3.md](design/phase3.md).

OverRust already compiles, checks, simulates and profiles Workshop modes.
The next releases turn that into a toolchain that tells a mode author,
before a match, **whether the mode works, why it costs what it costs, and
where it will break the server**, checked against measurements from the
game itself.

## Principles

* **Build on the simulator and the measured cost model.** They are what
  OverRust has that the others do not, and every feature below reuses them.
* **Source maps first.** Testing, debugging, profiling and optimisation
  reports all need to point at the line that caused something. That
  mapping is built once, in v0.2, and used everywhere after.
* **Measured, not assumed.** Each feature that relies on game behaviour
  gets a check in the verification mode first, as the optimisations did.
* **Language features after tools.** Structs and subroutine parameters
  are wanted, but a mode that can be tested and explained helps more
  people than one that is shorter to write.

## v0.2: know what your mode does

| | Feature | What it gives |
|---|---|---|
| 1 | **Source maps** | Every emitted condition and action carries the source span it came from. `compile --source-map` writes them next to the output. Every report (simulator traces, test failures, `explain`, the language server) points at `file:line` for each action, not only each rule, as `cost` does today. |
| 2 | **Automated gamemode tests** (`overrust test`) | `#[test]` functions script a match in the simulator: players join, pick heroes, press buttons, take damage, die; time advances; `assert(...)` checks variables, HUD text, messages and positions. Deterministic seeds, readable failure traces mapped to source lines, `--message-format json` for CI. A mode can be tested on every commit without opening the game. |
| 3 | **Optimisation transparency** (`overrust explain`) | For each rule: every transformation applied (folded, hoisted, pooled, dropped, outlined), the source span it touched, and its effect in elements and simulated work. `--no-opt=<name>` turns one pass off to compare. The editor shows the same as hints. |

Why first: tests are the largest gap in every Workshop tool, and the
simulator already runs whole modes headless. Source maps make test
failures and the profiler point at lines, and `explain` makes the
optimiser's choices checkable instead of trusted.

Progress (2026-11-30, unreleased): source maps are done and used by
`cost`, `simulate`, `explain`, `test` and the language server (element
hints per line).
`test` runs `#[test]` functions in a world where only the program's
actions cause events: damage, healing, deaths with their credit, bots
joining and leaving, buttons, heroes and scores, with per-test players,
seeds and time limits, failure traces mapped to source lines, and JSON
and JUnit reports. Tests check variables and the values the world models
(health, positions, scores); HUD text and messages are checked through
the variables behind them. `verify/events.ow` checks the event semantics
in game and awaits a run. `explain` compares the optimised and
unoptimised builds by pass, by rule and by source line, and
`--no-opt=<name>` turns one pass off.

## v0.3: the language people asked for

| | Feature | What it gives |
|---|---|---|
| 4 | **Subroutine parameters and return values** | `#[subroutine] fn spawn(p: Player, at: Vector) -> Number`. Arguments pass through slots of the subroutine's own; unused and constant parameters cost nothing; recursion is allowed where static slots are correct and an error (E0464) where they are not; a parameter two rules could share across a `wait` is a warning (W0109), since the Workshop has no per-call storage. **Done in 0.3.0**; in-game checks C1 to C6 await the game. |
| 5 | **Structs** | `struct Zone { centre: Vector, radius: Number, owner: Team }` as plain values. A struct variable becomes one Workshop variable per field; an array of structs becomes one array per field, so the 128-variable limit and element counts stay visible in `stats`. Methods are inlined functions. **Done in 0.3.0.** A packed representation for structs that are mostly copied is built as an opt-in in Phase II (`#[packed]`, A5). |

Both are lowering work on top of the existing allocator and type checker,
and both come with simulator differential tests and golden outputs before
they ship.

## v0.4: find problems before players do

| | Feature | What it gives |
|---|---|---|
| 6 | **Static analysis** | Checks that need the whole program: a loop with no `wait` on a path through it (the server stops the mode); HUDs, effects and in-world texts created in loops or events without a matching destroy, against the game's entity limits; a variable written by two rules that can interleave across a `wait`; rules whose conditions can never hold; event values read after a `wait` where the event player may have left. Each is a warning code with a fix where one exists. |
| 7 | **Server stability analysis** | `overrust load`: the simulated server work per tick under each scenario, priced with the in-game calibration, with the worst ticks, the rules behind them and a margin against the load at which the game ends the mode. Needs the heavier server-load calibration run in game first (see below). |

## v0.5: debugging and integration

| | Feature | What it gives |
|---|---|---|
| 8 | **Source-level debugging** | A Debug Adapter Protocol server over the simulator: breakpoints on source lines, stepping through rules, watches on variables, the event that triggered each rule. In game, a `--debug` build adds an inspector HUD (current rule, chosen variables) keyed by the same source map, so a paste can be traced without editing the program. |
| 9 | **MCP server** (`overrust mcp`) | The compiler's commands (`check`, `compile`, `simulate`, `test`, `cost`, `explain`) and the catalog reference as Model Context Protocol tools and resources, with the same JSON diagnostics. Built last because it exposes the features above rather than adding new ones. |

## v0.7: packages and a standard library

| | Feature | What it gives |
|---|---|---|
| 10 | **Packages** | `overrust.toml` and `overrust.lock`; Git and folder dependencies; minimal version selection; content-hashed, read-only cache; namespaces with `use` and `pub`; a dependency costs only what the mode reaches ([packages.md](packages.md)). Done. |
| 11 | **Standard library** | `std` built into the compiler: math, vectors, players, timers, zones, rounds and HUDs, with no variables or rules of its own ([std.md](std.md)). Done. |
| 12 | **Packages in the playground** | Several files and `std` in the browser. `std` works there already; several files in the browser are not in 1.0. |

## v0.9: server load

| | Feature | What it gives |
|---|---|---|
| 13 | **Load harness v2** | In-game A/B measurement on the game's own `Server Load Average`: paired ABBA blocks, baselines, 95% intervals, a prices file for the cost model ([verify/README.md](../verify/README.md#server-load-sitting)). Built, and run in game twice (2026-12-01); the O6 and O9 promotions rest on it ([qualification/v0.9.0.md](qualification/v0.9.0.md)). |
| 14 | **Server-load passes** | Eight passes (O2 to O10, [optimisation.md](optimisation.md)). `living-players` (O9) and a conservative `loop-builtins` (O6) are on by default after their in-game checks; their saving was measured on synthetic workloads only. The other six stay `--experimental`, each waiting on its behaviour check and a measured saving. |
| 15 | **Stability lints** | W0612 (rated), W0615, W0616, W0654. Done. |
| 16 | **Sample and spread attributes** (O5, O12) | `#[sample]`: one rule computes a value several conditions share (a tick older); `#[spread]`: a heavy loop waits every N iterations. Both change when things happen, so the author opts in. Deferred until measured prices show which are worth it. |

## Carried over from the alpha

These do not wait for a release; they land when their input arrives.

* **Hudson** is in the catalog (English; sitting 2026-12-09). His name in
  the 14 other languages waits for a copy that shows it (`NOT_YET_NAMED`).
* **Game strings**: the list of strings `string(...)` accepts, read from
  the game's String dropdown, so a misspelt game string is an error before
  pasting.
* **Setting keys and values** for the `settings` block, read from the
  game's lobby menus.
* **Heavier server-load calibration**: built as the v0.9 load harness
  (13); its first sitting decides `condition-order`, prices outlining
  and feeds the stability analysis (7).
* **Localisation**: done in Phase II for the 15 Workshop text languages
  (`compile --workshop-language`, and `decompile` reads any of them). The
  playground still writes English.

## Not planned

* A central package registry. Packages are Git repositories and folders;
  a registry would add a service to run and trust for little gain.
* Closures as runtime values. The Workshop has no cheap way to do it;
  inlining covers the common cases, and closure parameters on inlined
  functions (Phase II B4) cover more. Recursion with a stack is built for
  scalar values (Phase II A3); arrays are still refused.
