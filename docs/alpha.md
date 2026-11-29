# Road to v0.1.0 Alpha

> **History.** This is the plan written on 2026-11-29 to get from a
> working compiler to the v0.1.0 release. Every blocker below was fixed
> before the release; [qualification/v0.1.0.md](qualification/v0.1.0.md)
> records how v0.1.0 was checked, and [ROADMAP.md](ROADMAP.md) has what
> comes next.

## Where OverRust stands

Measured, not assumed:

* **Core is sound.** Eight realistic game modes and about 30 deliberate
  mistakes produced no crash or panic. Every mode decompiled, recompiled
  and behaved the same in the simulator. Every command runs in under a
  second on 5,600 lines.
* **The cost model is exact.** All six calibration pastes matched the
  editor's element count; the verification mode passed every check whose
  assumption we rely on (A1 to A14).
* **The catalog is current.** All 54 heroes (Sierra included), every
  action and value on the workshop.codes wiki, and every element in OSTW's
  element list are present.
* **Where it stood against the other tools:** see
  [research/competitors.md](research/competitors.md) and the feature
  comparison in the qualification report.

## What blocks a good public alpha

Found by three reviews: competitor features, a newcomer building eight
modes, and real-world Workshop exports.

### 1. Importing real Workshop code (blocker)

8 of 9 real pasted modes fail to import.

* The game writes stray `End;` lines into its own exports. Each one is
  rejected (E0700). This is the main cause.
* Older pastes use bare constants (`White`, `Interact`), which are
  rejected.
* `Communicate` lacks the four `Spray` choices.
* Decompiling drops action comments, disabled actions and disabled
  conditions.
* A disabled rule that shares a subroutine name with another rule is
  lost.

### 2. Correctness

* `simulate` fires `on joined` again and again for the same player, and
  invents event values that event does not have.
* Event values in an event that lacks them (`event_damage()` in
  `on each_player`) pass without a warning. Only `Ongoing - Global` is
  checked (E0504), and E0504 points at the rule rather than the value.
* ~~A local that is set but never read is still stored, with no warning.~~
  Done: W0108, and the store is dropped.
* Globals initialised to `null`, `""` or `false` still get an initialiser
  rule. A zero initialiser is already skipped (in-game check A2). Skipping
  the others would assume that a variable's starting 0 behaves like those
  values everywhere it is used. That is not checked, so it waits for the
  in-game qualification (package G).

### 3. Language gaps that stop competitor users

* Done:
  * early `return` in inlined functions. This fixed a bug: a `return`
    nested in an `if` aborted the calling rule.
  * `match` as an expression;
  * `grid[i][j] = v` and `grid[i][j].push(x)`;
  * unknown attributes are errors (E0114);
  * `\u{...}` escapes.
* Deferred past the alpha, documented as limitations:
  * subroutine parameters and return values. Inlined `fn`s already take
    parameters and return values; subroutines exist for code size.
  * structs.

### 4. Checking what reaches the game

* Done:
  * `settings {}` section, mode, map, hero and extension names are checked
    (W0510). Every settings block in the repository and in the nine real
    modes passes (`tests/settings_names.rs`).
  * extension-only variants without the extension enabled (W0511).
* Waiting for package G:
  * setting keys and values are not checked: no list exists outside the
    game.
  * `String("...")` accepts any text: the list of game strings will be
    read from the game's String dropdown.
  * Hudson (due 2026-12-08) goes into the catalog once the game
    shows his name.

### 5. Developer experience and documentation

* Done:
  * [docs/reference/](reference/) lists every action, value, constant and
    event, generated from the catalog and kept current by
    `tests/reference.rs`.
  * The language guide covers how rules run, arguments that keep
    evaluating, modules, the Workshop's limits and existing Workshop code.
  * Diagnostics: "did you mean" for event short names and swapped letters
    (`Rigth`); `=` in a condition reported with the fix, once per
    condition, and parsing goes on; format arguments counted from 1 and
    reported once; a small enum's variants listed; `m::x` for a module
    item explained; no second error on an argument that already failed.
    Cascades were checked on the common mistakes: none other found.
  * CLI: `overrust help <command>` and `<command> --help`; `-` reads
    stdin (Workshop text is recognised); options a command does not take
    are errors; `--message-format json`.
  * README refreshed with measured figures; `cost` wording.
  * A bug found on the way: two calls of an early-returning function in
    one expression (`f(0) + f(1)`) shared one result variable, so both
    read the last result. Fixed for every value computed ahead of the
    statement that uses it, and covered by the behaviour checks.

### 6. Distribution

* Done:
  * `LICENSE-MIT` and `LICENSE-APACHE`; `CHANGELOG.md`.
  * CI (`.github/workflows/ci.yml`): format, clippy, the tests and the
    performance baseline on Windows, Linux and macOS, a build with Rust
    1.88, and the extension's grammar and server tests.
  * Releases (`release.yml`): a tag `v*` builds the binary for Windows,
    Linux and both Macs, packages a `.vsix` per platform with the binary
    inside, and drafts a GitHub release with checksums.
  * The extension uses its bundled binary when `overrust.path` is left at
    its default. Packaging was checked here: the `.vsix` holds
    `bin/overrust.exe` and the license.
  * Install instructions in the getting-started guide and the
    extension's README.
  * The repository is github.com/Sepinz/overrust (private until
    publication). CI passes on Windows, Linux and macOS and with Rust
    1.88, the minimum (let chains and `slice::as_chunks` need it).
  * A fresh clone builds and passes every test with no generated files:
    the performance baseline builds its 1,500-rule program itself.

## Deliberately after the alpha

Documented as limitations, not hidden:

* Output in other game languages and `#!translations`.
* Reading exports from non-English clients.
* Typed per-hero lobby settings: the alpha checks names and structure.
* Closures as values, recursion with a stack, packages.
* The heavier server-load run that would promote `condition-order` and
  price `outline`. Both stay experimental (`--experimental help` says
  why).
* Hudson, due on 2026-12-08, to be added once the game shows the
  Workshop name.

## Packages, in order

| # | Package | Done when |
|---|---|---|
| A | Import compatibility | Done: the nine real-world modes and the OverPy corpus import; comments and disabled code survive a decompile; fixtures in the test suite |
| B | Correctness | Done: simulator joins once; event-value warnings with precise spans; dead stores dropped. Only zero initialisers are dropped (check Q4) |
| C | Language | Done: early `return`, `match` expressions, 2D assignment, attribute and escape fixes. Subroutine parameters and structs deferred |
| D | Checked output | Done: settings names and extensions checked. Game strings and setting keys wait for G |
| E | Developer experience | Done: generated API reference, fuller language guide, diagnostic and CLI fixes, JSON diagnostics, README refreshed |
| F | Distribution | Done: LICENSE, CHANGELOG, CI green on Windows, Linux and macOS, release builds, a `.vsix` that bundles the binary, install docs |
| G | Qualification | Done: every golden output pasted in game, the real-world corpus green, a new user's walkthrough clean, then tag v0.1.0 |
