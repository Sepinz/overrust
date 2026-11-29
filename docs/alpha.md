# Road to v0.1.0 Alpha

_Assessment of 2026-11-29. Updated as packages close._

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
* **Ahead of the competitors:** static types, Workshop-limit errors
  (variables, elements), rustc-style diagnostics, pooled local slots, the
  simulator, profiler and `compare`, direct compilation and migration of
  OverPy projects, one native binary with a language server.

## What blocks a good public alpha

Found by three independent reviews (competitor features, a newcomer
building eight modes, real-world Workshop exports) and by me.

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
  * Hudson (released 2026-12-08) goes into the catalog once the game
    shows his name.

### 5. Developer experience and documentation

* There is no reference for action, value and enum names (they live only
  in `catalog/*.def`), and the language guide is 128 lines.
* Diagnostics:
  * cascading errors after the first;
  * missing "did you mean" for events and filters;
  * `=` in `when`;
  * format-argument wording;
  * no list of valid enum variants.
* CLI:
  * `compile --help` shows the global help;
  * `overrust help` is unknown;
  * `compile -` does not read stdin;
  * options that do not apply are accepted silently;
  * there is no JSON output for editors and CI.
* The README is out of date: it still says "not verified in game" and
  gives the wrong binary size.
* `cost` output uses internal jargon.

### 6. Distribution (blocker)

* No install path without Rust: no prebuilt binaries, no release
  workflow, and the VS Code extension needs the binary on `PATH`.
* No LICENSE files, though the manifests declare MIT OR Apache-2.0.
  This makes `vsce` stop.
* No CI.
* No CHANGELOG.
* No public repository yet: the URL in the docs is a placeholder.

## Deliberately after the alpha

Documented as limitations, not hidden:

* Output in other game languages and `#!translations`.
* Reading exports from non-English clients.
* Typed per-hero lobby settings: the alpha checks names and structure.
* Closures as values, recursion with a stack, packages.
* The heavier server-load run that would promote `condition-order` and
  price `outline`. Both stay experimental (`--experimental help` says
  why).
* Hudson, released on 2026-12-08, to be added once the game shows the
  Workshop name.

## Packages, in order

| # | Package | Done when |
|---|---|---|
| A | Import compatibility | The nine real-world modes and the OverPy corpus import; comments and disabled code survive a decompile; fixtures in the test suite |
| B | Correctness | Simulator joins once; event-value warnings with precise spans; dead stores dropped (done; null/"" initialisers wait for G) |
| C | Language | Done: early `return`, `match` expressions, 2D assignment, attribute and escape fixes. Subroutine parameters and structs deferred |
| D | Checked output | Done: settings names and extensions checked. Game strings and setting keys wait for G |
| E | Developer experience | Generated API reference, full language guide, diagnostic and CLI fixes, JSON diagnostics, README refreshed |
| F | Distribution | LICENSE, CHANGELOG, CI on Windows, Linux and macOS, release builds, a `.vsix` that bundles the binary, install docs |
| G | Qualification | Every golden output pasted in game, the real-world corpus green, a new user's walkthrough clean, then tag v0.1.0 |
