<div align="center">

<img src="assets/readme/mark.svg" width="88" height="88" alt="OverRust logo: an orange tile with a dark ring">

# OverRust

**A typed, Rust-inspired language for the Overwatch Workshop,<br>with a compiler, simulator, debugger and test runner in one native binary.**

[![CI](https://github.com/Sepinz/overrust/actions/workflows/ci.yml/badge.svg)](https://github.com/Sepinz/overrust/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Sepinz/overrust?include_prereleases&label=release&color=d9600f)](https://github.com/Sepinz/overrust/releases)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-555)](#build-from-source)
[![License: MIT or Apache-2.0](https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-555)](#license)

[**Playground**](https://sepinz.github.io/overrust/play/) ·
[**Install**](#install) ·
[**Getting started**](docs/getting-started.md) ·
[**Language guide**](docs/language.md) ·
[**VS Code**](editors/vscode/README.md)

</div>

---

Write your game mode as ordinary source code, with types, functions and
tests. OverRust turns it into Workshop text that you paste into the game.

```rust
player kills: Number = 0;

rule "Announce kill streaks" on final_blow(team: All, player: All) {
    kills += 1;
    small_message(event_player(), format!("{} kills", kills));
    if kills >= 5 {
        big_message(all_players(), format!("{} is on a streak!", event_player()));
    }
}
```

<details>
<summary><b>What <code>overrust compile</code> writes for the game</b></summary>

```text
variables
{
	player:
		0: kills
}

rule("Announce kill streaks")
{
	event
	{
		Player Dealt Final Blow;
		All;
		All;
	}

	actions
	{
		Event Player.kills += 1;
		Small Message(Event Player, Custom String("{0} kills", Event Player.kills));
		If(Event Player.kills >= 5);
			Big Message(All Players(All Teams), Custom String("{0} is on a streak!", Event Player));
	}
}
```

The game's own infix form, ready to paste: 24 elements and 1 player variable.

</details>

> [!NOTE]
> **[1.0.0-rc.10](https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.10)
> is a release candidate (2027-01-01).** Programs that were wrong in the game, most without
> a warning, are fixed or refused, the simulator follows the game's order of rules,
> packages keep their locked versions, and the library has clocks, stages and
> scoreboards. 1.0.0-rc.9 (2026-12-25) brought
> smaller output at every goal, a debugger that shows the right values, a
> simulator closer to the game and more warnings. 1.0.0-rc.8 (2026-12-24)
> was a corrective release for 1.0.0-rc.7: a value
> kept in a local and then assigned to several players is one value for all
> of them again. 1.0.0-rc.7 (2026-12-22) corrected 1.0.0-rc.6: an update
> at an array index that may be -1 and a write or wait in a parameter's
> default now do what the source says, `.opy` follows OverPy's
> `#!disableOptimizations` there, and `analyze --deny` fails on surer
> findings too. 1.0.0-rc.6 (2026-12-18) corrected 1.0.0-rc.5:
> a function called in a HUD text, an effect or a chase now follows the
> values it reads, an array literal of structs and a branch not taken run
> in the right order, and W0114 says where an argument cannot update.
> 1.0.0-rc.5 (2026-12-17) was the first Phase III release:
> fixes of programs that were wrong in game, tests that no longer change
> the mode they test, `--goal size` outlining, and two unstable libraries,
> `std::entity` and `std::ui`. It builds on 1.0.0-rc.4's Phase II
> (generics and traits, enums with payloads, `Option<Player>`, arrays of
> structs, the 15 Workshop text languages). The compiler builds real game
> modes; see the
> [known limitations](#status-and-limitations). Please
> [report anything that does not work](https://github.com/Sepinz/overrust/issues).

## Why OverRust

**Mistakes show up before you paste.** Numbers, vectors, players, arrays,
structs, enums and the Workshop's own constant types are all checked.
Errors look like `rustc`'s: they point at the code, suggest fixes and have
stable codes. The Workshop's limits (128 variables, the element budget)
are compile errors, not surprises in the game.

```text
error[E0451]: mismatched types for argument `move_speed_percent` of `set_move_speed`: expected `Number`, found `String`
 --> main.ovr:6:36
  |
6 |     set_move_speed(event_player(), "fast");
  |                                    ^^^^^^
```

**You can run your mode without the game.** A built-in simulator runs
your mode headless, so you get unit tests, a step debugger and a
profiler for code that otherwise only runs on a server you cannot
inspect.

**It is fast, and it is one file.** A native binary, a download
of about 5 MB and 13 MB unpacked on Windows, with no Node, .NET or Python
runtime. On a generated 1,000-rule program,
measured on 2026-12-02 with 1.0.0-rc.1:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/bench-dark.svg">
  <img src="assets/readme/bench-light.svg" width="760" alt="Compiling a 1,000-rule program, median of one command-line run: OverRust 30.5 ms, WrightKit 140.8 ms, OverPy 369.1 ms, OSTW 992.2 ms. Peak memory: OverRust 17.0 MB, WrightKit 65.9 MB, OverPy 172.1 MB, OSTW 161.2 MB.">
</picture>

The output is about the same size as OverPy's. Across 92 published
OverPy projects compiled by both tools, OverRust took 5.33 s against
28.1 s and produced 1.2% fewer elements. Full tables, method and caveats
are in [bench/results/2026-12-02.md](bench/results/2026-12-02.md) and
[docs/overpy.md](docs/overpy.md#speed-memory-size-and-work). Everything
was run on one desktop machine, so treat small differences as noise.
Phase II (1.0.0-rc.4) compiles this program in 32.4 ms with 18.7 MB, 2%
and 6% above rc.1 ([baseline](bench/results/2026-12-11-phase2.md)).

## What's included

All of this is in the one `overrust` binary, and it all works from the
command line and in VS Code.

| | |
|---|---|
| **Compiler** | Constant folding, inlining, dead-code removal, and locals that share a few pooled variable slots. Element counts match the in-game editor. Optimisations not yet confirmed in game stay behind `--experimental`. [Optimisation notes](docs/optimisation.md) |
| **Type system** | Static types (locals are inferred), structs, enums with payloads, generics and traits (static dispatch), `Option<Player>`, and the Workshop's handle and constant types. Every action and value is typed from a generated catalog. [Language guide](docs/language.md) · [Error codes](docs/diagnostics.md) |
| **Simulator** | `simulate` runs a mode headless in scripted scenarios and shows what it does to the game, tick by tick. |
| **Debugger** | Breakpoints (conditional, hit counts, logpoints), stepping into inlined functions, stepping *back*, and variables shown by source name. Available in VS Code or as `overrust debug`. [Debugging](docs/debugging.md) |
| **Testing** | `#[test]` functions run in the simulator with `overrust test`, and failures name the line of the failed assert. [Testing](docs/testing.md) |
| **Static analysis** | `analyze` finds loops that may never wait, leaks, races between rules and heavy stretches between waits, before they cost server load. `cost` and `explain` show where elements and work go, line by line. |
| **Packages** | `overrust new`, `add`, `update` and `tree`, with Git and folder dependencies, a lockfile and version checks. [Packages](docs/packages.md) |
| **OverPy compatibility** | Compiles `.opy` projects as they are, and `migrate` translates them to OverRust. 144 conformance snippets were checked against OverPy 9.7.21. [Coming from OverPy](docs/overpy.md) · [Compatibility matrix](docs/overpy-matrix.md) |
| **Workshop import** | `decompile` turns text copied from the game into OverRust. |
| **Editor support** | A language server (diagnostics as you type, quick fixes, completion, hover, rename, go to definition, formatting) and a debug adapter. The VS Code extension bundles both. Other editors can run `overrust lsp`. [VS Code extension](editors/vscode/README.md) |

## Install

**Try it without installing.** The [playground](https://sepinz.github.io/overrust/play/)
runs this compiler in your browser (built for WebAssembly), with
diagnostics, optimisation reports, tests and the simulator.

**Linux and macOS**

```sh
curl -fsSL https://sepinz.github.io/overrust/install.sh | sh
```

**Windows (PowerShell)**

```powershell
irm https://sepinz.github.io/overrust/install.ps1 | iex
```

The installers download the newest release, check it against the
release's `SHA256SUMS.txt` and put `overrust` on your `PATH`. Read them
first if you like:
[install.sh](site/static/install.sh) · [install.ps1](site/static/install.ps1).

<details>
<summary><b>Manual download, VS Code extension, other platforms</b></summary>

Every [release](https://github.com/Sepinz/overrust/releases) has:

* an archive for Windows x64, Linux x64, macOS Apple silicon and macOS
  Intel, each with the `overrust` binary;
* the VS Code extension for each of those platforms (`.vsix`, with the
  binary inside). Install it with **Extensions → … → Install from VSIX**;
* `SHA256SUMS.txt`, to check what you downloaded.

Unpack the archive and put `overrust` (`overrust.exe` on Windows) on
your `PATH`.

</details>

<details id="build-from-source">
<summary><b>Build from source</b></summary>

Requires Rust 1.88 or newer (edition 2024).

```sh
cargo build --release      # target/release/overrust(.exe)
cargo test --workspace
```

</details>

## Quick start

```sh
overrust new koth          # a mode with a rule and a test
cd koth
overrust test              # run its tests in the simulator
overrust compile -o koth.txt
```

`overrust new` writes a working mode, test included:

```rust
global eliminations: Number = 0;

rule "Count eliminations" on elimination {
    eliminations += 1;
}

#[test(players: 2)]
fn an_elimination_is_counted() {
    kill(players_in_slot(0, Team::Team2), players_in_slot(0, Team::Team1));
    wait(0.1);
    assert_eq(eliminations, 1);
}
```

Copy `koth.txt`, open a custom game's **Workshop** and choose **Paste
Rule Set**. In VS Code, **OverRust: Compile and Copy Workshop Code**
(`Ctrl+Shift+B`) does both steps.
[docs/getting-started.md](docs/getting-started.md) takes you from
installing to a mode running in game, [docs/tutorial.md](docs/tutorial.md)
builds a small team mode in five steps, and [examples/](examples) has
complete modes to start from.

<details>
<summary><b>All commands</b></summary>

```text
overrust compile main.ovr -o main.ow   # Workshop text (stdout without -o)
overrust check main.ovr                # diagnostics only
overrust stats main.ovr                # elements, variables, heaviest rules, timings
overrust test                          # run the #[test] functions in the simulator
overrust simulate main.ovr             # run it headless: what it does to the game, work per tick
overrust debug main.ovr                # breakpoints, stepping (forwards and back), watchpoints
overrust trace main.ovr                # what a run did, line by line
overrust analyze main.ovr              # infinite loops, leaks, races, server hazards
overrust cost main.ovr                 # profiler: costliest rules, conditions, actions
overrust explain main.ovr              # what optimisation did, by source line
overrust compare a.ovr b.ovr           # the first difference in behaviour between two programs
overrust decompile game.ow -o game.ovr # Workshop text to OverRust
overrust migrate main.opy -o main.ovr  # an OverPy project to OverRust
overrust fmt                           # format (--check: list unformatted files)
overrust new | add | remove | update | fetch | tree   # packages
overrust lsp | dap | mcp               # language server, debug adapter, tools for AI agents
overrust help <command>                # the options of a command
```

Without a file, commands use the package around the current folder.
`-` reads standard input, and `--message-format json` prints diagnostics
for editors and CI.

</details>

## How it compares

| | OverRust | OverPy | OSTW |
|---|---|---|---|
| Language | Rust-like | Python-like | C#-like |
| Type checking | static; opting out (`Any`, `as`) is explicit | dynamic | static, with untyped `define` and `Any` |
| Runs on | a native binary | Node.js | .NET |
| 1,000-rule compile (above) | 30.5 ms | 369.1 ms | 992.2 ms |
| Workshop output languages | 15 (`--workshop-language`), and any client's text is read | every in-game language | not checked |

What OverRust adds is a typed language with its tooling built in: tests,
a debugger that steps backwards, static analysis and a profiler, all on
one simulator. It also builds OverPy projects as they are, so you can try
it on an existing mode without rewriting it.

Something else may suit you better if:

* **you need output in a language OverRust does not write.** OverRust
  writes the game's 15 Workshop text languages (`--workshop-language`),
  but the playground writes English only; OverPy compiles to every
  in-game language;
* **your team already knows OverPy or OSTW.** Their communities, examples
  and years of use are worth a lot, and OverRust's community is only
  starting;
* **your mode is small.** The in-game editor needs nothing installed.

## Status and limitations

The assumptions the default optimisations rely on were checked in game
through the [verification mode](verify/README.md), apart from the Phase II
rows listed below. The element counter matched the editor on every
calibration paste and golden output. The simulator has been checked
against what the game showed. How Phase II was qualified, with every
accepted limitation and trade-off, is in
[its report](docs/qualification/phase2-final.md); how 1.0.0-rc.5 was
checked, in game included, is in
[its qualification report](docs/qualification/v1.0.0-rc.5.md), and
the corrections since in [1.0.0-rc.6's](docs/qualification/v1.0.0-rc.6.md),
[1.0.0-rc.7's](docs/qualification/v1.0.0-rc.7.md) and
[1.0.0-rc.8's](docs/qualification/v1.0.0-rc.8.md), and
[1.0.0-rc.9's](docs/qualification/v1.0.0-rc.9.md). What this version adds
is in [1.0.0-rc.10's](docs/qualification/v1.0.0-rc.10.md).

Things to know before you rely on it:

* **The simulator is a model, not the game.** It runs your logic
  faithfully, but its "work" counts are not server load, and some game
  details (armour, the `==` tolerance, unmodelled values) are
  approximated.
* **Server-load passes** were measured in game on synthetic workloads,
  not yet on real modes.
* **Structs** use one Workshop variable per field (`#[packed]` puts them in
  one array, opt-in). Arrays of structs support the array methods, `find`
  and `sum_by` included; the in-game check of the `sum` rows is pending.
* **Output is English unless `--workshop-language` is given**, and
  `decompile` reads any of the 15 text languages. The playground writes
  English only.
* **Recursion** saves scalar values on a stack across a recursive call.
  An array live across such a call is still refused (E0464).
* **Not yet read in game:** the recursion stack (on by default), `sum`
  on arrays of structs, `Option` and two clients in different languages
  rest on the simulator and tests.
* **`Option`** holds only `Player`, and an option cannot go in an array.
* **Generics** use static dispatch: no `dyn`, associated types, `where`,
  generic enums or const generics.
* **`--per-player-language`** stays opt-in.
* **Rule size:** the game refuses a rule of 98 KB or more as it measures
  it ("CUSTOM GAME SETTINGS TOO LARGE" on import). Its figure is not the
  rule's text but about 30 bytes per number literal, 37 per global variable read, 31 per player variable read, 34 per bare variable name, 16 per value call, 23 per enum literal, 10 per action and 1 per character of a string. The compiler estimates this, fitted to 22
  in-game readings within 2%, and warns (W0503) when a rule is near or over
  the limit; the model is provisional, and a rule made mostly of a kind with
  few readings (global or player variable reads, comments, subroutine
  calls) can be up to 15% over the estimate, so the warning can miss it.
* **Compile time** is 4-22% and memory 3-8% above 1.0.0-rc.1, an accepted
  trade-off for the Phase II features. In 1.0.0-rc.5 the default goal
  compiles 32.5% faster than rc.4 on the corpus, and `--goal size`, which
  now outlines repeated code, 2.2 times slower.
* **`--goal size` may add work:** it puts elements first and keeps no
  bound on the work it adds. Against the default goal, on the corpus, summed:
  +0.05% over 60 s, 30 of 42 programs more, the worst +0.66% (1.0.0-rc.10,
  2027-01-01, in the corrected simulator). Small in-repo test programs can do
  far more: 79 of 152 do more, and with the
  [old order of rules](docs/qualification/errata-rule-order-work.md) the worst
  had +88.4% (`tests/behaviour/fields_v03.ovr`, 300 s, 1.0.0-rc.9).
  Measure a size build with `overrust cost --seconds 300` before shipping it
  ([docs/optimisation.md](docs/optimisation.md)).
* **`--goal size` and tests:** in a mode near the 128-subroutine limit,
  outlining can leave a test too few subroutines; the test then fails
  before it runs (E0476). Run it at the default goal.

The full list is in [docs/STATUS.md](docs/STATUS.md#known-limitations).

**What's next.** Phase II, the work after 1.0.0-rc.1, was released in
1.0.0-rc.4 on 2026-12-12 ([design](docs/design/phase2.md),
[qualification](docs/qualification/phase2-final.md)), and the first
Phase III work in 1.0.0-rc.5 on 2026-12-17
([plan](docs/design/phase3.md)), corrected in 1.0.0-rc.6,
1.0.0-rc.7 and 1.0.0-rc.8, and continued in 1.0.0-rc.9 and 1.0.0-rc.10. The focus now is
on people using OverRust on real modes, and on reaching a stable 1.0
from what they find ([roadmap](docs/ROADMAP.md)). If you try it, an
[issue](https://github.com/Sepinz/overrust/issues) describing what
worked and what didn't helps the most.

## Documentation

| Learn | Reference | Project |
|---|---|---|
| [Getting started](docs/getting-started.md) | [Actions, values, events](docs/reference/) | [Changelog](CHANGELOG.md) |
| [Tutorial: a mode in five steps](docs/tutorial.md) | [Standard library](docs/std.md) | [Status and limitations](docs/STATUS.md) |
| [Language guide](docs/language.md) | [Error and warning codes](docs/diagnostics.md) | [Roadmap](docs/ROADMAP.md) |
| [Testing](docs/testing.md) | [Packages](docs/packages.md) | [Architecture](docs/ARCHITECTURE.md) |
| [Debugging](docs/debugging.md) | [OverPy compatibility matrix](docs/overpy-matrix.md) | [Benchmarks](bench/README.md) |
| [Coming from OverPy](docs/overpy.md) | | |
| [Examples](examples) | [Source maps](docs/source-maps.md) | [Releasing](docs/releasing.md) |
| | [Optimisations](docs/optimisation.md) | [In-game verification](verify/README.md) |

<details>
<summary><b>Qualification reports</b></summary>

| | |
|---|---|
| [1.0.0-rc.10](docs/qualification/v1.0.0-rc.10.md) | Silent faults in compiled modes, the simulator's order of rules, packages, library parts |
| [1.0.0-rc.9](docs/qualification/v1.0.0-rc.9.md) | Phase III's second release: smaller output at every goal, the debugger, the simulator, warnings |
| [1.0.0-rc.8](docs/qualification/v1.0.0-rc.8.md) | A corrective release: a value kept in a local and then assigned to several players |
| [1.0.0-rc.7](docs/qualification/v1.0.0-rc.7.md) | A corrective release: updates at an array index that may be -1, writes and waits in a parameter's default, OverPy's `#!disableOptimizations`, `analyze --deny` |
| [1.0.0-rc.6](docs/qualification/v1.0.0-rc.6.md) | A corrective release: helpers in arguments the game keeps evaluating, array literals of structs, branches not taken, W0114 |
| [1.0.0-rc.5](docs/qualification/v1.0.0-rc.5.md) | Phase III's first release: the release checks, in game, the debugger in an editor and compiler mutation |
| [1.0.0-rc.4](docs/qualification/v1.0.0-rc.4.md) | Phase II: the release checks ([Phase II qualification](docs/qualification/phase2-final.md)) |
| [1.0.0-rc.3](docs/qualification/v1.0.0-rc.3.md) | A fix release: a conditional value ran the statements of the branch not taken |
| [1.0.0-rc.2](docs/qualification/v1.0.0-rc.2.md) | A fix release: a `for` counter lost across a recursive call |
| [1.0.0-rc.1](docs/qualification/v1.0.0-rc.1.md) | Integration of 0.1.1–0.9.0 and the website; the release checks |
| [1.0 audit](docs/qualification/v1.0-audit.md) | The production-readiness audit: what was found and fixed |
| [0.9.0](docs/qualification/v0.9.0.md) | With the in-game load measurements |
| [0.7.0](docs/qualification/v0.7.0.md) · [0.6.0](docs/qualification/v0.6.0.md) · [0.5.0](docs/qualification/v0.5.0.md) · [0.4.0](docs/qualification/v0.4.0.md) | |
| [0.3.0](docs/qualification/v0.3.0.md) · [0.2.0](docs/qualification/v0.2.0.md) · [0.1.1](docs/qualification/v0.1.1.md) · [0.1.0](docs/qualification/v0.1.0.md) | |
| [Website design](docs/design/website.md) · [Alpha plan](docs/alpha.md) | History |

</details>

## License

OverRust is dual-licensed under [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE), at your option.
