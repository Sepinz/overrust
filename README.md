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

## Why OverRust

* **Fast.** A single ~1.5 MB native binary (compiler, simulator,
  profiler, decompiler, formatter and language server) with no runtime and
  no dependencies. A 16,500-line, 1,500-rule program compiles in about 18 ms
  (see [docs/STATUS.md](docs/STATUS.md) for how that is measured; competitor
  benchmarks are still to come).
* **Small output.** Constant folding, inlined functions, and dead-branch
  removal. A local-variable allocator exploits the Workshop's
  atomic-between-waits execution, so short-lived locals of every rule share
  a few pooled slots instead of using up the 128-variable limit.
* **Real diagnostics.** rustc-style errors with source snippets,
  "did you mean" suggestions, signatures and stable error codes
  ([docs/diagnostics.md](docs/diagnostics.md)).
* **Typed.** Numbers, vectors, players, arrays, enums and Workshop literal
  types are checked, so mistakes surface at compile time, not in game.

## Usage

```text
overrust compile main.ovr -o main.ow   # Workshop text (stdout without -o)
overrust check main.ovr                # diagnostics only
overrust stats main.ovr                # elements, variables, heaviest rules, timings
overrust cost main.ovr                 # profiler: costliest rules, conditions, actions; suggestions
overrust simulate main.ovr             # run it headless: actions on the game, work per tick
overrust decompile game.ow -o game.ovr   # Workshop text to OverRust
overrust fmt src/*.ovr                 # format in place (--check: list unformatted files)
overrust lsp                           # language server (editors start it)
```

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

Options: `--no-opt`, `--verbose-syntax` (function-call form instead of
infix), `--experimental <list>` (optimisations that rely on game behaviour
not yet verified in game; `--experimental help` lists them),
`--portable` (output other Workshop tools such as WrightKit also read:
every `End` written, no `^=`; costs a few elements),
`--goal size|balanced|speed|<rate>` (how many elements one simulated
action per second is worth when the two trade off; default `balanced`),
`--scenario duel,skirmish,full,brawl|all` (the simulated games
profile-guided decisions must pay in, and `cost` reports),
`--color auto|always|never`, `-q`.

## Building

```text
cargo build --release      # target/release/overrust(.exe)
cargo test --workspace
```

Requires Rust 1.85+ (edition 2024).

## Documentation

| | |
|---|---|
| [docs/getting-started.md](docs/getting-started.md) | Install, first program, the everyday commands |
| [docs/language.md](docs/language.md) | Language guide |
| [docs/diagnostics.md](docs/diagnostics.md) | Error and warning codes |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Compiler design and decisions |
| [docs/STATUS.md](docs/STATUS.md) | Progress, known limitations, roadmap |
| [docs/research/](docs/research/) | Workshop semantics and competitor research |
| [verify/README.md](verify/README.md) | In-game verification mode (PASS/FAIL report) |

## Status

Early but working: the full pipeline (parse → check → optimise → allocate
→ emit) is implemented and tested. The generated code has **not yet been
verified in game**. The [verification mode](verify/README.md) checks every
assumption in one custom game; until a check passes, the optimisation that
relies on it stays opt-in. See [docs/STATUS.md](docs/STATUS.md).
