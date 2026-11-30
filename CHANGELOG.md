# Changelog

All notable changes to OverRust. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/); before 1.0, a minor
version may change the language.

## [Unreleased]

### Fixed

* **Evaluation order of inlined functions with statements.** Such a call
  ran its statements before the whole expression it was in, so
  `g + bump()`, where `bump` changes `g`, used the new `g` on the left,
  and `cond && f()`, `if c { f() } else { x }` and `match` arms ran `f`
  even when not taken. Expressions are now evaluated as in Rust (see
  "Evaluation order" in the language guide). Programs without such calls
  compile exactly as before.
* **An expression function reading a random argument twice** drew it
  twice (`fn zero(x) -> Number { x - x }` on `random_real(0, 10)` was
  not 0). It is drawn once; in conditions and closures it is E0460.
* **The `inline-locals` optimisation could make two locals share a
  variable while both were live.** Moving a value to its single read did
  not keep the locals it reads alive until there, so a local starting in
  between could take the same variable. Programs with functions that
  compute in locals could get wrong results with optimisation on.

## [0.1.0] - 2026-11-29

The first public alpha. Requires Rust 1.88 to build from source.

### Language

* Global and player variables, `#[index(n)]`, constants, enums, inlined
  functions with early `return`, `#[subroutine]` functions, rules with
  events, filters and `when` conditions, `mod` files.
* `if`, `while`, `loop`, `for` over ranges and arrays, `match` statements
  and expressions, `break`, `continue`, compound assignment, 2D arrays,
  closures over arrays (`filter`, `map`, `sorted`, `all`, `any`, ...),
  method syntax, named and default arguments, `format!`, Unicode
  escapes, statement comments and `#[disabled]`.
* Static types for numbers, vectors, players, arrays, enums and the
  Workshop's constant types.

### Compiler

* Workshop text in the game's own infix form, or `--verbose-syntax` and
  `--portable` for other tools.
* Default optimisations whose game behaviour passed the in-game
  verification mode: constant folding, dead code and branch removal,
  pooled local variables, dropped `End`s and zero initialisers, and more.
  Unverified ones stay behind `--experimental` (`overrust --experimental
  help`).
* An element count that matched the game's editor on every calibration
  paste, and errors for the Workshop's limits.
* Checks on what reaches the game: event values in the wrong event,
  `settings` names, Workshop extensions, unused variables.
* A game string used as a value (`LocalizedString::Victory` outside
  `string(...)`) is that string, `String("Victory")`.
* `=` in a `when`, `if` or `while` condition is reported at each `=`,
  read as `==`, and parsing goes on.
* The element count matches the game's editor on every golden output:
  disabled rules, conditions and actions now count, and a game
  `String(..)` costs one element more.

### Simulator

* `Abort` in a called subroutine (and so `return` in a `#[subroutine]`)
  returns to the caller, as in the game.
* Null substituted into text shows as `0`, as in the game.

### Tools

* `check`, `stats`, `simulate` (headless runs), `cost` (profiler),
  `compare` (first difference in behaviour between two programs), `fmt`.
* `decompile`: Workshop text copied from the game to OverRust. OverPy
  projects compile directly (`compile main.opy`) or translate
  (`migrate`).
* `overrust help <command>`, `-` for standard input,
  `--message-format json`.
* Language server (`overrust lsp`) and a VS Code extension that bundles
  the binary (and makes it executable again on Linux and macOS if an
  unpacker dropped the bit). Rename reaches names inside format strings
  and changes only the name; it is refused where a use is spelt with an
  escape or where the new name would make a use mean something else.
* Workshop text is read with action, value and event names in any case,
  as the game reads it.
* A reference of every action, value, constant and event, generated from
  the catalog (`docs/reference/`).

[0.1.0]: https://github.com/Sepinz/overrust/releases/tag/v0.1.0
