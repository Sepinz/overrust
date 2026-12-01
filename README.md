# OverRust

A Rust-inspired programming language and native compiler for the
**Overwatch Workshop**.

```rust
global round: Number = 1;
player kills: Number = 0;

rule "Announce kills" on final_blow(team: All, player: All) {
    kills += 1;
    small_message(event_player(), format!("{} kills this round", kills));
    if kills >= 5 {
        big_message(all_players(), format!("{} is on a streak!", event_player()));
    }
}
```

`overrust compile main.ovr` turns that into Workshop text you paste into the
game, in the same infix form the game itself exports.

> **Release candidate (1.0.0-rc.1).** The language, compiler and tools
> build real game modes, and the output is checked in game (see
> [Status](#status)). Report anything that does not work.

## Why OverRust

* **Fast and light.** One native binary of about 4 MB (compiler,
  simulator, profiler, decompiler, formatter and language server), no
  runtime. A 1,000-rule program builds in 24 ms from the command line,
  against 142 ms for WrightKit, 388 ms for OverPy and 1,072 ms for OSTW,
  using 16 MB of memory against 72 to 167 MB
  ([bench/results](bench/results/2026-11-29.md), with the method in
  [bench/README.md](bench/README.md)).
* **Typed, with real diagnostics.** Numbers, vectors, players, arrays,
  enums and the Workshop's constant types are checked, so mistakes show
  before the game sees them (OverPy is untyped; OSTW's types have an `Any`
  escape hatch). Errors are rustc-style, with source
  snippets, "did you mean" suggestions and stable codes
  ([docs/diagnostics.md](docs/diagnostics.md)). The Workshop's limits
  (128 variables, elements) are errors, not surprises at paste time.
* **Small, checked output.** Constant folding, inlined functions,
  dead-branch removal, and local variables that share a few pooled slots
  instead of using up the variable limit. The element count matches the
  game's editor on every calibration paste and every golden test output.
* **Tools in the same binary.** `simulate` runs a mode headless and
  prints what it does; `cost` shows which rules, conditions and actions
  cost the most; `explain` shows what optimisation saved or spent on each
  source line; `test` runs a mode's `#[test]` functions in the simulator
  and names the line of each failed assert; `compare` reports the first difference in behaviour
  between two programs, in any of the input languages. Every report
  names the source line of each action, through inlined functions, and
  `compile --source-map` writes the same map for other tools.
* **Bring your code.** `decompile` turns Workshop text copied from the
  game into OverRust; `compile main.opy` builds an OverPy project
  directly, and `migrate` translates it.

## Install

Try it first in the browser: the
[playground](https://sepinz.github.io/overrust/play/) runs this compiler,
built for WebAssembly, with diagnostics, optimisation reports, tests and
the simulator, and nothing to install.

```sh
curl -fsSL https://sepinz.github.io/overrust/install.sh | sh   # Linux, macOS
irm https://sepinz.github.io/overrust/install.ps1 | iex        # Windows PowerShell
```

The installers take the newest release, check it against its
`SHA256SUMS.txt` and put `overrust` on your `PATH`. Or download the archive for your platform from the
[releases page](https://github.com/Sepinz/overrust/releases), unpack it,
and put `overrust` (`overrust.exe` on Windows) on your `PATH`. Each
release also has the VS Code extension for each platform (`.vsix`, with
the binary inside) and `SHA256SUMS.txt`. To build from source instead, see
[Building](#building). [docs/getting-started.md](docs/getting-started.md)
has the details.

## Usage

```text
overrust compile main.ovr -o main.ow   # Workshop text (stdout without -o)
overrust check main.ovr                # diagnostics only
overrust stats main.ovr                # elements, variables, heaviest rules, timings
overrust cost main.ovr                 # profiler: costliest rules, conditions, actions
overrust explain main.ovr              # what optimisation and each pass did, by rule and source line
overrust simulate main.ovr             # run it headless: actions on the game, work per tick
overrust test main.ovr                 # run the #[test] functions in the simulator
overrust decompile game.ow -o game.ovr # Workshop text to OverRust
overrust migrate main.opy -o main.ovr  # an OverPy project to OverRust
overrust fmt src/*.ovr                 # format in place (--check: list unformatted files)
overrust lsp                           # language server (editors start it)
overrust help <command>                # the options of a command
```

`-` reads standard input. `--message-format json` prints diagnostics as
JSON lines for editors and CI.

New to OverRust? [docs/getting-started.md](docs/getting-started.md) goes
from installing to a program running in game, and [examples/](examples)
has programs to start from.

## Editor

The [VS Code extension](editors/vscode/README.md) gives errors as you type,
quick fixes, hover, completion, signature help, go to definition, rename,
formatting and an outline, all answered by the compiler itself
(`overrust lsp`), plus a command that compiles and copies the result for
the game. Other editors can run `overrust lsp` as a standard language
server.

## Building

```text
cargo build --release      # target/release/overrust(.exe)
cargo test --workspace
```

Requires Rust 1.88+ (edition 2024).

## Documentation

| | |
|---|---|
| [docs/getting-started.md](docs/getting-started.md) | Install, first program, the everyday commands |
| [docs/language.md](docs/language.md) | Language guide |
| [docs/reference/](docs/reference/) | Every action, value, constant and event, generated from the catalog |
| [docs/diagnostics.md](docs/diagnostics.md) | Error and warning codes |
| [docs/packages.md](docs/packages.md) | Packages: manifests, lockfiles, Git and folder dependencies |
| [docs/std.md](docs/std.md) | The standard library |
| [docs/releasing.md](docs/releasing.md) | How the stacked releases reach `main`, and how a fix reaches each |
| [docs/overpy-matrix.md](docs/overpy-matrix.md) | OverPy compatibility matrix: every documented feature and its status |
| [docs/debugging.md](docs/debugging.md) | Debugging and tracing a mode in the simulator |
| [docs/source-maps.md](docs/source-maps.md) | Source maps: from Workshop text back to the source line |
| [docs/testing.md](docs/testing.md) | Testing a mode with `overrust test` in the simulator |
| [docs/overpy.md](docs/overpy.md) | Coming from OverPy |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Compiler design and decisions |
| [docs/design/website.md](docs/design/website.md) | The website, the WebAssembly playground and the installers |
| [docs/STATUS.md](docs/STATUS.md) | Progress, known limitations |
| [docs/ROADMAP.md](docs/ROADMAP.md) | What was planned, and what comes after 1.0 |
| [docs/qualification/v0.1.1.md](docs/qualification/v0.1.1.md) | What v0.1.1 fixes and how it was checked |
| [docs/qualification/v0.1.0.md](docs/qualification/v0.1.0.md) | How v0.1.0 was qualified: checks, benchmarks, limitations |
| [docs/qualification/v0.2.0.md](docs/qualification/v0.2.0.md) | How v0.2.0 was qualified, and what still needs the game |
| [docs/qualification/v0.3.0.md](docs/qualification/v0.3.0.md) | How v0.3.0 was qualified |
| [docs/qualification/v0.4.0.md](docs/qualification/v0.4.0.md) | How v0.4.0 was qualified |
| [docs/qualification/v0.5.0.md](docs/qualification/v0.5.0.md) | How v0.5.0 was qualified |
| [docs/qualification/v0.6.0.md](docs/qualification/v0.6.0.md) | How v0.6.0 was qualified, with OverPy benchmarks |
| [docs/qualification/v0.7.0.md](docs/qualification/v0.7.0.md) | How v0.7.0 was qualified |
| [docs/qualification/v0.9.0.md](docs/qualification/v0.9.0.md) | How v0.9.0 was qualified, with the in-game load measurements |
| [docs/qualification/v1.0-audit.md](docs/qualification/v1.0-audit.md) | The production-readiness audit before v1.0: what was found and fixed |
| [docs/qualification/v1.0.0-rc.1.md](docs/qualification/v1.0.0-rc.1.md) | How the release candidate was integrated and qualified |
| [docs/optimisation.md](docs/optimisation.md) | Every optimisation, what it assumes and how it was checked |
| [docs/releasing.md](docs/releasing.md) | How a release is built and published |
| [CHANGELOG.md](CHANGELOG.md) | Release notes |
| [docs/alpha.md](docs/alpha.md) | How the alpha was planned (history) |
| [verify/README.md](verify/README.md) | In-game verification mode (PASS/FAIL report) |

## Status

Every assumption the default optimisations rely on has passed in game
through the [verification mode](verify/README.md). The cost model matched
the editor's element count on all six calibration pastes and all 15
golden outputs, and the simulator is checked against the results the game
showed. Optimisations whose game behaviour is not yet confirmed stay
behind `--experimental` (`overrust --experimental help` lists them and
why). This is a release candidate: known limitations are in
[docs/STATUS.md](docs/STATUS.md), and what comes next is in
[docs/ROADMAP.md](docs/ROADMAP.md).

## License

MIT or Apache-2.0, at your option.
