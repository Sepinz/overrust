# Changelog

All notable changes to OverRust. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/); before 1.0, a minor
version may change the language.

## [Unreleased]

## [0.1.1] - not yet released

A correctness release: programs that ran differently from Rust now run
as Rust does. Programs without the constructs below compile exactly as
with 0.1.0. See [docs/qualification/v0.1.1.md](docs/qualification/v0.1.1.md).

### Fixed

* **What the game showed on 2026-12-01** (in-game sitting):
  * The element count matches the editor again: the game counts one more
    element for every second hero constant in an action (twenty
    `Hero(Ana)` in one array are 53 elements, not 43), so the
    `verify/verify.ow` that was pasted counts 2,701, as the editor showed.
  * A comparison of two different constants is folded only when they are
    far apart (at least 1, or 1 %): the game's `==` has a tolerance
    (`1 + 0.00001 == 1` is True in game), so `0.1 < 0.2` and
    `1 == 1.00001` are left for the game to decide.
  * The simulator (`overrust test`, `overrust run`) now follows the game:
    every power of a negative base is 0, and `0 ** -1` is 0; a `For` with
    step 0 loops forever (W0107 was right); `Skip` counts disabled
    actions; an array keeps at most 1,000 elements.
  * `verify/verify.ow` starts when the host presses Interact outside the
    spawn room: Is In Spawn Room is already false in hero select and is
    false inside a Skirmish spawn room. `verify/audit.ow` adds X9, an
    information row on how near two numbers must be for `==`.

* **Pathological input no longer crashes or runs away** (pre-1.0 audit).
  The tool runs on a 512 MiB stack, so deep input (a 400 KB string, a
  20,000-operand condition) gets a diagnostic instead of a stack
  overflow. Strings over 65,536 characters, array literals over 10,000
  elements, calls over 10,000 arguments and names over 1,024 bytes are
  E0118 (a 10 MB string took minutes, a million-element array never
  finished, `format!` with 100,000 arguments used over 4 GB). OverPy
  expressions nest at most 256 deep (E0104; 500,000 parentheses
  overflowed the stack). At most 1,000 errors and 1,000 warnings are
  reported (E0119, W0119), and a diagnostic on a very long line shows a
  window of it: five megabytes of garbage on one line printed 265 MB.
  A closed output pipe (`overrust fmt - | head`) ends quietly with code 2.
  The language server keeps at most 4 KB of a header line, so a line
  without end costs no memory, and a header that is not UTF-8 is ignored
  instead of ending the session.

* **`push` of an array onto an array of arrays** appended its elements one
  by one (`grid.push(row)` on `[[1, 2]]` gave length 3, not 2), because
  `Append To Array` flattens an array argument. The pushed array is now
  one element, as `Vec::push` adds one; `remove` on an array of arrays
  likewise removes the row, and `with` and `without` likewise add and
  remove one row.
* **`a..=b` counting down** (`for i in 10..=0 step -1`) stopped one short:
  the stop was always `b + 1`. It is `b - 1` when the step is negative,
  chosen when the program runs if the step is a variable (a few elements
  for such a loop).
* **Literal `{0}`, `{1}` or `{2}` in a string** became a Custom String
  placeholder: `"a{0}b"` showed `a0b` in the game. The brace is now text.
* **An argument shown twice in `format!`** (`"{0}|{0}"`) was evaluated at
  each use, so a random value was drawn twice; it is evaluated once.
* **A user variable named like an optimiser temporary** (`_hoist9`) shared
  its name with the temporary, so the game read the two as one variable.
  The temporary now takes a free name.
* **`push` and `remove` did not check the element type.**
  `nums.push("ten")` or `nums.push([1, 2])` on an `Array<Number>`
  compiled silently; it is now E0313, as the same assignment is.
* **Functions that call each other many times over** made the compiler
  run for minutes or hours (25 functions that each call the next twice:
  checks walked the call tree once per path). Each check now visits a
  function once, and inlining over 100,000 calls stops with E0501, as
  such a program could not fit the element limit.
* **`for x in arr` over a global or player array whose body waits** read
  the array live, so another rule that changed it during the wait changed
  which elements the loop visited. The loop now runs over a copy.
* **Classic Mac line ends (a lone CR).** A `//` comment ran on to the
  next line feed and swallowed the code after it, in `.ovr` and Workshop text;
  diagnostics and editor positions treated the file as one line.
* **`+=` with a string on a number or vector.** `score += "ten"` on a
  `Number` stored a Custom String in it without an error; it is now
  E0479, as `-=` was and as `score = score + "ten"` (E0313) is. `+=`
  still appends to a `String` or an untyped place.
* **Evaluation order of inlined functions with statements.** Such a call
  ran its statements before the whole expression it was in, so
  `g + bump()`, where `bump` changes `g`, used the new `g` on the left,
  and `cond && f()`, `if c { f() } else { x }` and `match` arms ran `f`
  even when not taken. Expressions are now evaluated as in Rust (see
  "Evaluation order" in the language guide). Arguments the game keeps
  evaluating (HUDs, effects, `chase_*`, `wait_until`) are left as live
  reads, as before. Programs without such calls compile exactly as
  before.
* **An expression function reading a random argument twice** drew it
  twice (`fn zero(x) -> Number { x - x }` on `random_real(0, 10)` was
  not 0). It is drawn once; in conditions and closures it is E0460.
* **The `inline-locals` optimisation could make two locals share a
  variable while both were live.** Moving a value to its single read did
  not keep the locals it reads alive until there, so a local starting in
  between could take the same variable. Programs with functions that
  compute in locals could get wrong results with optimisation on.
* **Assignments evaluated the place before the value.** `a[i] = f()`
  read `i` before `f` ran, so an `f` that changed `i` wrote the wrong
  element; compound assignment did the same. The value is now evaluated
  first, as in Rust.
* **`grid[i][j] = v` evaluated `i` twice**, once to copy the row and once
  to store it back, so an index with a side effect ran twice, and a value
  that wrote `grid` was lost when the copied row was stored back. Each
  index is evaluated once, after the value.
* **`grid[i].push(v)` read `i` after `v`.** The array and its index are
  evaluated first, then the argument.
* **An expression function read its arguments after its body's calls.**
  In `fn f(a: Number) -> Number { bump() + a }`, `f(g)` saw the `g` that
  `bump` had already changed. Arguments are kept from the call.
* **`for x in arr` saw changes the body made to `arr`**, so pushing in
  the body never ended the loop. It runs over the array as it was.
* **A closure's element passed to an expression function with a closure
  of its own** read the inner closure's element. This is now E0406.
* **`continue` in an `if` inside another branch ran the rest of the loop
  body anyway.** In `match k { 0 => {} _ => { if c { continue; } } }
  rest`, and likewise for an `if` nested in an `if` or `else`, `rest` ran
  after the `continue`.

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

[0.1.1]: https://github.com/Sepinz/overrust/releases/tag/v0.1.1
[0.1.0]: https://github.com/Sepinz/overrust/releases/tag/v0.1.0
